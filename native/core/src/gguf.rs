//! Bounded structural inspection of a caller-authorized, seekable GGUF file.
//! No path discovery, weight decoding, inference, identity verification or execution.
use crate::runtime::KvPrecision;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Seek, SeekFrom};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

const MAX_HEADER: u64 = 128 * 1024 * 1024;
const MAX_ENTRIES: u64 = 200_000;
const MAX_STRING: u64 = 16 * 1024 * 1024;
const MAX_ARRAY: u64 = 2_000_000;
const MAX_LABEL_BYTES: usize = 1024;
const MAX_RETAINED_NAMES: usize = 16 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InspectError {
    Io,
    Deadline,
    Cancelled,
    UnsupportedFormat,
    UnsupportedValue,
    UnsupportedTensor,
    Limit,
    InvalidStructure,
    Truncated,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FileLayout {
    pub version: u32,
    pub file_bytes: u64,
    pub tensor_count: u64,
    /// Sum of tensor elements in this file, not active/unique model parameters.
    pub tensor_elements: u64,
    /// Declared tensor spans, excluding padding. Not a runtime memory budget.
    pub tensor_bytes: u64,
    pub tensor_type_counts: BTreeMap<u32, u64>,
    /// Later parts with split metadata alone use the first part's declaration.
    pub architecture_reported: String,
    pub context_length_reported: Option<u64>,
    pub block_count_reported: Option<u64>,
    pub shard_index_reported: Option<u64>,
    pub shard_count_reported: Option<u64>,
}

pub(crate) struct InspectedFile {
    pub(crate) layout: FileLayout,
    pub(crate) tensor_names: BTreeSet<String>,
    pub(crate) total_tensor_count_reported: Option<u64>,
    pub(crate) reference_cache: Option<ReferenceCache>,
    pub(crate) split_metadata_only: bool,
}

pub(crate) struct ReferenceCache {
    pub(crate) bytes: u64,
    pub(crate) heads: u64,
    /// Needed besides the cache, without a margin.
    pub(crate) extra: u64,
    /// Part of the file that is read on demand and need not stay in memory.
    pub(crate) on_demand: u64,
    /// Part of the file that never goes to the graphics card.
    pub(crate) off_card: u64,
}

/// Precision, batch, microbatch and context of the run to estimate.
pub(crate) type ReferencePlan = (KvPrecision, u32, u32, u32);

const DIMENSIONS: [&str; 5] = ["attention.head_count", "attention.head_count_kv", "embedding_length",
    "attention.key_length", "attention.value_length"];

// Only scalar dimensions of an architecture whose layers are all dense. Never
// infer dimensions from file size; an attention field without a review refuses.
fn reference_kv(arch: &str, keys: &BTreeSet<String>, values: &BTreeMap<String, u64>,
                precision: KvPrecision, context: u32) -> Option<ReferenceCache> {
    use crate::hardware::allocation::{generic_kv_geometry, LayerGeometry, DENSE_ARCHITECTURES, MAX_LAYERS};
    const HARMLESS: [&str; 4] = ["attention.layer_norm_rms_epsilon", "attention.sliding_window",
        "attention.sliding_window_pattern", "attention.temperature_scale"];
    let value = |name: &str| values.get(&format!("{arch}.{name}")).copied();
    if !DENSE_ARCHITECTURES.contains(&arch) || !crate::runtime::declares_context(value("context_length"), context)
        || keys.iter().filter_map(|key| key.strip_prefix(arch)?.strip_prefix('.')).any(|name| {
            name.starts_with("ssm.") || matches!(name, "full_attention_interval" | "nextn_predict_layers")
                || (name.starts_with("attention.") && !DIMENSIONS.contains(&name) && !HARMLESS.contains(&name))
                || (DIMENSIONS.contains(&name) && value(name).is_none())
        })
    {
        return None;
    }
    let count = usize::try_from(value("block_count")?).ok()?;
    let heads = value("attention.head_count")?;
    let kv_heads = value("attention.head_count_kv").unwrap_or(heads);
    let embedding = value("embedding_length")?;
    if !(1..=MAX_LAYERS).contains(&count) || kv_heads == 0 || heads == 0 || heads % kv_heads != 0
        || embedding == 0 || embedding % heads != 0
    {
        return None;
    }
    let width = embedding / heads;
    let layer = LayerGeometry::Dense {
        kv_heads,
        key_width: value("attention.key_length").unwrap_or(width),
        value_width: value("attention.value_length").unwrap_or(width),
    };
    let geometry = generic_kv_geometry(arch, u64::from(context), &vec![layer; count],
                                       precision).ok()?;
    Some(ReferenceCache { bytes: geometry.regular_kv_bytes, heads, extra: 0, on_demand: 0, off_card: 0 })
}

const QWEN4EXP: &str = "qwen4exp.";
const PLE_TABLE: &str = "per_layer_token_embd.weight";
/// With the plan's `--lazy-mode auto`, mmap and no repacking, the runtime reads
/// the rows of a larger lookup table on demand.
const ON_DEMAND_FROM: u64 = 4 * 1024 * 1024 * 1024;

fn page_bytes() -> u64 {
    #[cfg(target_os = "linux")]
    { rustix::param::page_size() as u64 }
    // The largest usual size; a smaller one needs less.
    #[cfg(not(target_os = "linux"))]
    { 64 * 1024 }
}

/// Every table page with a row that a run reads stays charged to it, so the
/// rows count for all its tokens and not only for two batches as in
/// catalog.py. Halved, because the page span is counted for two batches.
/// The supervised run uses `MIN_REPETITIONS`. Pages that the system reads
/// ahead are not counted.
fn table_batch(batch: u32) -> Option<u64> {
    use autoference_contracts::qualification::v6_repetition::{Plan, MIN_REPETITIONS};
    Some(u64::from(batch) + Plan::new(MIN_REPETITIONS, "q8_0")?.evaluated_tokens().div_ceil(2))
}

/// `gguf.qwen4exp_memory_estimate` and `catalog.qwen4exp_candidate` for a processor run.
/// `table` holds the row width, row bytes and bytes of the per-layer lookup table.
fn reference_qwen4exp(
    keys: &BTreeSet<String>, values: &BTreeMap<String, u64>, lists: &BTreeMap<String, Vec<u64>>,
    names: &BTreeSet<String>, table: Option<(u64, u64, u64)>, file_bytes: u64,
    (precision, batch, ubatch, context): ReferencePlan,
) -> Option<ReferenceCache> {
    use crate::hardware::{qwen4exp_geometry as geometry, qwen4exp_workspace as workspace};
    use crate::runtime::REVIEWED_REVISION;
    const REVIEWED: [&str; 27] = ["attention.head_count", "attention.head_count_kv", "attention.key_length",
        "attention.value_length", "attention.layer_norm_rms_epsilon", "attention.recurrent_layers",
        "attention.compress_ratios", "attention.indexer.head_count", "attention.indexer.key_length",
        "attention.indexer.top_k", "ssm.conv_kernel", "ssm.state_size", "ssm.group_count", "ssm.time_step_rank",
        "ssm.inner_size", "hyper_connection.count", "hyper_connection.low_rank", "ple.layers", "ple.ngram_size",
        "ple.heads_per_ngram", "ple.conv_kernel", "ple.eos_token_id", "ple.image_token_id",
        "ple.layer_multipliers", "ple.head_offsets", "ple.head_vocab_sizes", "nextn_predict_layers"];
    let value = |name: &str| values.get(&format!("{QWEN4EXP}{name}")).copied();
    let list = |name: &str| lists.get(&format!("{QWEN4EXP}{name}"));
    if precision != KvPrecision::Q8_0 || !crate::runtime::declares_context(value("context_length"), context)
        // Without its own output tensor the runtime loads the embedding twice.
        || !names.contains("output.weight")
        || keys.iter().filter_map(|key| key.strip_prefix(QWEN4EXP)).any(|name| {
            ["attention.", "ssm.", "hyper_connection.", "ple.", "nextn"].iter().any(|part| name.starts_with(part))
                && !REVIEWED.contains(&name)
        })
    {
        return None;
    }
    let count = usize::try_from(value("block_count")?).ok()?;
    let recurrent = list("attention.recurrent_layers")?;
    let ratios = list("attention.compress_ratios")?;
    if recurrent.len() != count || ratios.len() != count || recurrent.iter().any(|&n| n > 1) {
        return None;
    }
    let tail_layers = match keys.contains("qwen4exp.nextn_predict_layers") {
        true => usize::try_from(value("nextn_predict_layers")?).ok()?,
        false => 0,
    };
    let heads = value("attention.head_count")?;
    let kv_heads = value("attention.head_count_kv")?;
    let layers: Vec<_> = recurrent.iter().zip(ratios).map(|(&recurrent, &compression_ratio)| geometry::Layer {
        attention_heads: heads, kv_heads, recurrent: recurrent == 1, compression_ratio,
    }).collect();
    let ple = match (list("ple.layers").map(Vec::as_slice), table) {
        (None | Some([]), None) if !keys.contains("qwen4exp.ple.layers") || list("ple.layers").is_some() => None,
        (Some(&[layer]), Some((table_width, row_bytes, table_bytes))) => Some(geometry::PleTable {
            layer_index: usize::try_from(layer).ok()?,
            ngram: value("ple.ngram_size")?,
            heads_per_ngram: value("ple.heads_per_ngram")?,
            convolution_kernel: value("ple.conv_kernel")?,
            input_width: value("embedding_length_per_layer_input")?,
            table_width, row_bytes, table_bytes,
        }),
        _ => return None,
    };
    let indexer_heads = value("attention.indexer.head_count")?;
    let indexer_width = value("attention.indexer.key_length")?;
    let indexer_top_k = value("attention.indexer.top_k")?;
    let cache = geometry::geometry(geometry::Input {
        revision: REVIEWED_REVISION, context_capacity: u64::from(context), precision,
        layers: &layers, tail_layers,
        key_width: value("attention.key_length")?, value_width: value("attention.value_length")?,
        indexer_key_width: indexer_width, indexer_query_heads: indexer_heads, indexer_top_k,
        // Any key that declares one of these was refused above.
        sliding_window: false, sliding_window_pattern: false, key_mla: false, value_mla: false,
        shared_kv: false, kv_source_layers: None,
        draft_k_supports_selected: true, draft_v_supports_selected: true,
        recurrent: geometry::RecurrentDimensions {
            convolution_kernel: value("ssm.conv_kernel")?, inner: value("ssm.inner_size")?,
            state: value("ssm.state_size")?, rank: value("ssm.time_step_rank")?, groups: value("ssm.group_count")?,
            hyper_connections: value("hyper_connection.count")?,
            hyper_connection_low_rank: value("hyper_connection.low_rank")?,
            embedding: value("embedding_length")?,
        },
        ple, model_bytes: file_bytes, page_size: page_bytes(),
    }).ok()?;
    let graph = workspace::qsa_workspace(workspace::QsaInput {
        revision: REVIEWED_REVISION,
        qsa_layer_count: layers[..count - tail_layers].iter().filter(|layer| layer.compression_ratio > 0).count(),
        padded_context: cache.padded_context, indexer_head_size: indexer_width, indexer_query_heads: indexer_heads,
        pool_ratio: cache.indexer_pool_ratio, indexer_top_k, ubatch: u64::from(ubatch),
    }).ok()?;
    let on_demand = if cache.ple_table_bytes > ON_DEMAND_FROM {
        cache.ple_table_bytes - workspace::ple_active_page_span(REVIEWED_REVISION, cache.ple_table_bytes,
            cache.ple_row_bytes, cache.page_size, cache.ple_lookup_heads, table_batch(batch)?).ok()?
    } else { 0 };
    let total = cache.target_totals;
    Some(ReferenceCache {
        bytes: total.key.checked_add(total.value)?.checked_add(total.indexer_key)?.checked_add(cache.recurrent_total)?,
        heads,
        // The reference rounds two parts up, `reference_host_bytes` their sum down.
        extra: cache.target_bookkeeping_bound.checked_add(graph.total_bytes)?.checked_add(2)?,
        on_demand,
        off_card: cache.ple_table_bytes,
    })
}

type Result<T> = std::result::Result<T, InspectError>;

struct Reader<'a, R> {
    input: &'a mut R,
    file_len: u64,
    position: u64,
    deadline: Instant,
    cancel: Option<&'a AtomicBool>,
}
impl<R: Read + Seek> Reader<'_, R> {
    fn check(&self, n: u64) -> Result<u64> {
        if self.cancel.is_some_and(|c| c.load(Ordering::Acquire)) { return Err(InspectError::Cancelled); }
        if Instant::now() >= self.deadline { return Err(InspectError::Deadline); }
        let end = self.position.checked_add(n).ok_or(InspectError::Limit)?;
        if end > MAX_HEADER { return Err(InspectError::Limit); }
        if end > self.file_len { return Err(InspectError::Truncated); }
        Ok(end)
    }
    fn read(&mut self, out: &mut [u8]) -> Result<()> {
        let end = self.check(out.len() as u64)?;
        self.input.read_exact(out).map_err(|e| if e.kind() == std::io::ErrorKind::UnexpectedEof {
            InspectError::Truncated
        } else { InspectError::Io })?;
        self.position = end;
        Ok(())
    }
    fn skip(&mut self, n: u64) -> Result<()> {
        let end = self.check(n)?;
        if self.input.seek(SeekFrom::Start(end)).map_err(|_| InspectError::Io)? != end {
            return Err(InspectError::Io);
        }
        self.position = end;
        Ok(())
    }
    fn u8(&mut self) -> Result<u8> { let mut b=[0;1]; self.read(&mut b)?; Ok(b[0]) }
    fn u16(&mut self) -> Result<u16> { let mut b=[0;2]; self.read(&mut b)?; Ok(u16::from_le_bytes(b)) }
    fn u32(&mut self) -> Result<u32> { let mut b=[0;4]; self.read(&mut b)?; Ok(u32::from_le_bytes(b)) }
    fn u64(&mut self) -> Result<u64> { let mut b=[0;8]; self.read(&mut b)?; Ok(u64::from_le_bytes(b)) }
    fn string_len(&mut self) -> Result<u64> {
        let n=self.u64()?;
        if n>MAX_STRING { return Err(InspectError::Limit); }
        self.check(n)?;
        Ok(n)
    }
    fn label(&mut self, max: usize) -> Result<String> {
        let n=self.string_len()?;
        if n==0 || n>max as u64 { return Err(InspectError::Limit); }
        let mut bytes=vec![0;n as usize];
        self.read(&mut bytes)?;
        let value=String::from_utf8(bytes).map_err(|_| InspectError::InvalidStructure)?;
        if value.chars().any(char::is_control) { return Err(InspectError::InvalidStructure); }
        Ok(value)
    }
    fn skip_string(&mut self) -> Result<()> {
        let n=self.string_len()?;
        self.skip(n)
    }
    fn nonnegative_integer(&mut self, kind: u32) -> Result<u64> {
        match kind {
            0 => Ok(self.u8()? as u64),
            2 => Ok(self.u16()? as u64),
            4 => Ok(self.u32()? as u64),
            10 => self.u64(),
            1 => u64::try_from(self.u8()? as i8).map_err(|_| InspectError::InvalidStructure),
            3 => u64::try_from(self.u16()? as i16).map_err(|_| InspectError::InvalidStructure),
            5 => u64::try_from(self.u32()? as i32).map_err(|_| InspectError::InvalidStructure),
            11 => u64::try_from(self.u64()? as i64).map_err(|_| InspectError::InvalidStructure),
            _ => Err(InspectError::InvalidStructure),
        }
    }
    // Unused metadata is skipped structurally, never interpreted or retained.
    // Nested arrays deliberately unsupported (a conservative subset of GGUF).
    fn skip_value(&mut self, kind: u32) -> Result<()> {
        if let Some(width)=fixed_width(kind) { return self.skip(width); }
        match kind {
            8 => self.skip_string(),
            9 => {
                let element=self.u32()?;
                let count=self.u64()?;
                self.skip_array(element,count)
            }
            _ => Err(InspectError::UnsupportedValue),
        }
    }
    fn skip_array(&mut self, element: u32, count: u64) -> Result<()> {
        if count>MAX_ARRAY { return Err(InspectError::Limit); }
        if let Some(width)=fixed_width(element) {
            return self.skip(count.checked_mul(width).ok_or(InspectError::Limit)?);
        }
        if element!=8 { return Err(InspectError::UnsupportedValue); }
        for _ in 0..count { self.skip_string()?; }
        Ok(())
    }
}
fn fixed_width(kind: u32) -> Option<u64> {
    match kind { 0|1|7=>Some(1),2|3=>Some(2),4|5|6=>Some(4),10|11|12=>Some(8),_=>None }
}
/// Reviewed common on-disk GGML types, (elements per block, bytes per block).
/// Unknown/new representations must remain unsupported until reviewed.
fn block_geometry(kind: u32) -> Option<(u64,u64)> {
    match kind {
        0=>Some((1,4)), 1|30=>Some((1,2)), 2=>Some((32,18)), 3=>Some((32,20)),
        6=>Some((32,22)), 7=>Some((32,24)), 8=>Some((32,34)),
        10=>Some((256,84)), 11=>Some((256,110)), 12=>Some((256,144)),
        13=>Some((256,176)), 14=>Some((256,210)),
        16=>Some((256,66)), 17=>Some((256,74)), 18=>Some((256,98)), 19=>Some((256,50)),
        20=>Some((32,18)), 21=>Some((256,110)), 22=>Some((256,82)), 23=>Some((256,136)),
        29=>Some((256,56)), 39=>Some((32,17)),
        _=>None,
    }
}
fn remember(names: &mut BTreeSet<String>, bytes: &mut usize, name: String) -> Result<()> {
    *bytes=bytes.checked_add(name.len()).ok_or(InspectError::Limit)?;
    if *bytes>MAX_RETAINED_NAMES { return Err(InspectError::Limit); }
    if !names.insert(name) { return Err(InspectError::InvalidStructure); }
    Ok(())
}

/// Inspect the declared structure of one GGUF v2/v3 little-endian file.
/// The caller is responsible for a regular local file, approval, I/O scheduling,
/// and checking file stability. The deadline is cooperative; a blocking OS read
/// cannot be interrupted by this function. Do not equate this with a digest,
/// complete model validation, shard assembly, trusted metadata or admission.
pub fn inspect<R: Read + Seek>(input: &mut R, deadline: Instant) -> Result<FileLayout> {
    Ok(inspect_details(input, deadline, None, None, None)?.layout)
}

pub(crate) fn inspect_details<R: Read + Seek>(
    input: &mut R, deadline: Instant, cancel: Option<&AtomicBool>, first_architecture: Option<&str>,
    reference: Option<ReferencePlan>,
) -> Result<InspectedFile> {
    if cancel.is_some_and(|c| c.load(Ordering::Acquire)) { return Err(InspectError::Cancelled); }
    if Instant::now()>=deadline { return Err(InspectError::Deadline); }
    let file_len=input.seek(SeekFrom::End(0)).map_err(|_| InspectError::Io)?;
    if input.seek(SeekFrom::Start(0)).map_err(|_| InspectError::Io)?!=0 { return Err(InspectError::Io); }
    let mut r=Reader{input,file_len,position:0,deadline,cancel};
    let mut magic=[0;4]; r.read(&mut magic)?;
    if &magic!=b"GGUF" { return Err(InspectError::UnsupportedFormat); }
    let version=r.u32()?;
    if !matches!(version,2|3) { return Err(InspectError::UnsupportedFormat); }
    let tensor_count=r.u64()?;
    let metadata_count=r.u64()?;
    if tensor_count==0 { return Err(InspectError::InvalidStructure); }
    if tensor_count>MAX_ENTRIES || metadata_count>MAX_ENTRIES { return Err(InspectError::Limit); }

    let mut keys=BTreeSet::new();
    let mut retained=0usize;
    let mut architecture=None;
    let mut alignment=32u64;
    let mut numeric=BTreeMap::new();
    let mut lists=BTreeMap::new();
    for _ in 0..metadata_count {
        let key=r.label(MAX_LABEL_BYTES)?;
        if !key.is_ascii() { return Err(InspectError::InvalidStructure); }
        let kind=r.u32()?;
        if key=="general.architecture" {
            if kind!=8 { return Err(InspectError::InvalidStructure); }
            let arch=r.label(128)?;
            if !arch.bytes().all(|b| b.is_ascii_lowercase()||b.is_ascii_digit()||b==b'-') {
                return Err(InspectError::InvalidStructure);
            }
            architecture=Some(arch);
        } else if key=="general.alignment" {
            if kind!=4 { return Err(InspectError::InvalidStructure); }
            alignment=r.u32()? as u64;
            if alignment==0 || alignment>4096 || !alignment.is_power_of_two() || alignment<8 {
                return Err(InspectError::InvalidStructure);
            }
        } else if key=="split.no" || key=="split.count" || key=="split.tensors.count" ||
            key.ends_with(".context_length") || key.ends_with(".block_count") ||
            (kind == 4 && key.split_once('.').is_some_and(|(_, name)| DIMENSIONS.contains(&name))) {
            numeric.insert(key.clone(),r.nonnegative_integer(kind)?);
        } else if kind == 4 && key.starts_with(QWEN4EXP) {
            numeric.insert(key.clone(),u64::from(r.u32()?));
        } else if kind == 9 && ["qwen4exp.attention.recurrent_layers", "qwen4exp.attention.compress_ratios",
            "qwen4exp.ple.layers"].contains(&key.as_str()) {
            let element=r.u32()?;
            let count=r.u64()?;
            let flags=element==7 && key.ends_with(".recurrent_layers");
            if count<=crate::hardware::allocation::MAX_LAYERS as u64 && (flags || matches!(element,4|5)) {
                let list=(0..count).map(|_| if flags { r.u8().map(u64::from) } else { r.u32().map(u64::from) })
                    .collect::<Result<Vec<_>>>()?;
                // A negative number has no meaning here, so it leaves no list.
                if element!=5 || list.iter().all(|&n| n<=i32::MAX as u64) { lists.insert(key.clone(),list); }
            } else {
                r.skip_array(element,count)?;
            }
        } else {
            r.skip_value(kind)?;
        }
        remember(&mut keys,&mut retained,key)?;
    }
    // The pinned gguf-split writer copies model metadata only to part zero.
    let split_metadata_only = architecture.is_none();
    let architecture = match architecture {
        Some(value) => value,
        None if metadata_count == 3 && numeric.get("split.no").is_some_and(|&n| n > 0)
            && numeric.contains_key("split.count") && numeric.contains_key("split.tensors.count") =>
            first_architecture.ok_or(InspectError::InvalidStructure)?.to_owned(),
        None => return Err(InspectError::InvalidStructure),
    };
    let context_length_reported=numeric.get(&format!("{architecture}.context_length")).copied().filter(|n| *n>0);
    let block_count_reported=numeric.get(&format!("{architecture}.block_count")).copied().filter(|n| *n>0);
    let shard_index_reported=numeric.get("split.no").copied();
    let shard_count_reported=numeric.get("split.count").copied();
    let total_tensor_count_reported=numeric.get("split.tensors.count").copied();
    if total_tensor_count_reported.is_some_and(|n| n<tensor_count) { return Err(InspectError::InvalidStructure); }
    match (shard_index_reported,shard_count_reported) {
        (None,None)=>{},
        (Some(index),Some(count)) if count>0 && count<=128 && index<count=>{},
        _=>return Err(InspectError::InvalidStructure),
    }
    let mut table=None;
    let mut names=BTreeSet::new();
    let mut retained=0usize;
    let mut spans=Vec::new();
    let mut tensor_elements=0u64;
    let mut tensor_bytes=0u64;
    let mut tensor_type_counts=BTreeMap::new();
    for _ in 0..tensor_count {
        let name=r.label(64)?;
        let is_table=name==PLE_TABLE;
        remember(&mut names,&mut retained,name)?;
        let rank=r.u32()?;
        if !(1..=4).contains(&rank) { return Err(InspectError::InvalidStructure); }
        let mut elements=1u64;
        let mut first=0u64;
        for i in 0..rank {
            let dim=r.u64()?;
            if dim==0 || dim>u32::MAX as u64 { return Err(InspectError::InvalidStructure); }
            if i==0 { first=dim; }
            elements=elements.checked_mul(dim).ok_or(InspectError::Limit)?;
        }
        let kind=r.u32()?;
        let (block,bytes)=block_geometry(kind).ok_or(InspectError::UnsupportedTensor)?;
        if first%block!=0 { return Err(InspectError::InvalidStructure); }
        let size=(elements/block).checked_mul(bytes).ok_or(InspectError::Limit)?;
        if is_table && rank==2 { table=Some((first,(first/block).checked_mul(bytes).ok_or(InspectError::Limit)?,size)); }
        let offset=r.u64()?;
        if offset%alignment!=0 { return Err(InspectError::InvalidStructure); }
        let end=offset.checked_add(size).ok_or(InspectError::Limit)?;
        spans.push((offset,end));
        tensor_elements=tensor_elements.checked_add(elements).ok_or(InspectError::Limit)?;
        tensor_bytes=tensor_bytes.checked_add(size).ok_or(InspectError::Limit)?;
        *tensor_type_counts.entry(kind).or_insert(0)+=1;
    }
    let data_start=r.position.checked_add(alignment-1).ok_or(InspectError::Limit)? & !(alignment-1);
    if data_start>file_len { return Err(InspectError::Truncated); }
    spans.sort_unstable();
    let mut previous_end=0;
    for (offset,end) in spans {
        r.check(0)?;
        if offset<previous_end { return Err(InspectError::InvalidStructure); }
        if data_start.checked_add(end).ok_or(InspectError::Limit)?>file_len {
            return Err(InspectError::Truncated);
        }
        previous_end=end;
    }
    r.check(0)?;
    let reference_cache = reference.and_then(|plan| if architecture == "qwen4exp" {
        reference_qwen4exp(&keys, &numeric, &lists, &names, table, file_len, plan)
    } else {
        reference_kv(&architecture, &keys, &numeric, plan.0, plan.3)
    });
    Ok(InspectedFile { layout: FileLayout{version,file_bytes:file_len,tensor_count,tensor_elements,tensor_bytes,tensor_type_counts,
        architecture_reported:architecture,context_length_reported,block_count_reported,
        shard_index_reported,shard_count_reported}, tensor_names: names, total_tensor_count_reported,
        reference_cache, split_metadata_only })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use std::time::Duration;
    fn u32b(v:&mut Vec<u8>,n:u32){v.extend(n.to_le_bytes());}
    fn u64b(v:&mut Vec<u8>,n:u64){v.extend(n.to_le_bytes());}
    fn string(v:&mut Vec<u8>,s:&str){u64b(v,s.len() as u64);v.extend(s.as_bytes());}
    fn meta_text(v:&mut Vec<u8>,k:&str,s:&str){string(v,k);u32b(v,8);string(v,s);}
    fn meta_u32(v:&mut Vec<u8>,k:&str,n:u32){string(v,k);u32b(v,4);u32b(v,n);}
    fn fixture(extra: Option<(&str,u32)>, tensors:&[(&str,u64,u32,u64)], payload:usize)->Vec<u8>{
        let mut v=b"GGUF".to_vec();u32b(&mut v,3);u64b(&mut v,tensors.len() as u64);
        u64b(&mut v,3+u64::from(extra.is_some()));
        // Context appears before architecture deliberately.
        meta_u32(&mut v,"llama.context_length",4096);
        meta_text(&mut v,"general.architecture","llama");
        string(&mut v,"tokenizer.ggml.tokens");u32b(&mut v,9);u32b(&mut v,8);u64b(&mut v,2);
        string(&mut v,"one");string(&mut v,"two");
        if let Some((k,n))=extra {meta_u32(&mut v,k,n);}
        for (name,dim,kind,offset) in tensors {
            string(&mut v,name);u32b(&mut v,1);u64b(&mut v,*dim);u32b(&mut v,*kind);u64b(&mut v,*offset);
        }
        v.resize((v.len()+31)&!31,0);
        v.resize(v.len()+payload,0);v
    }
    fn parse(v:Vec<u8>)->Result<FileLayout>{
        inspect(&mut Cursor::new(v),Instant::now()+Duration::from_secs(2))
    }
    const QWEN4EXP_VALUES:[(&str,u32);24]=[("block_count",40),("context_length",1_048_576),("embedding_length",2048),
        ("attention.head_count",16),("attention.head_count_kv",2),("attention.key_length",256),
        ("attention.value_length",256),("expert_count",256),("ssm.conv_kernel",4),("ssm.state_size",128),
        ("ssm.group_count",16),("ssm.time_step_rank",32),("ssm.inner_size",4096),("full_attention_interval",4),
        ("hyper_connection.count",4),("hyper_connection.low_rank",256),("attention.indexer.head_count",4),
        ("attention.indexer.key_length",128),("attention.indexer.top_k",2048),("ple.ngram_size",3),
        ("ple.heads_per_ngram",8),("ple.conv_kernel",4),("ple.eos_token_id",0),("embedding_length_per_layer_input",128)];
    fn qwen4exp_file(extra:&[(&str,u32)],tensors:&[(&str,[u64;2],u32)])->Vec<u8>{
        let mut v=b"GGUF".to_vec();u32b(&mut v,3);u64b(&mut v,tensors.len() as u64);
        u64b(&mut v,(4+QWEN4EXP_VALUES.len()+extra.len()) as u64);
        meta_text(&mut v,"general.architecture","qwen4exp");
        for (k,n) in QWEN4EXP_VALUES.iter().chain(extra) {meta_u32(&mut v,&format!("qwen4exp.{k}"),*n);}
        string(&mut v,"qwen4exp.attention.recurrent_layers");u32b(&mut v,9);u32b(&mut v,7);u64b(&mut v,40);
        v.extend((0..40).map(|i|u8::from(i%4!=3)));
        string(&mut v,"qwen4exp.attention.compress_ratios");u32b(&mut v,9);u32b(&mut v,4);u64b(&mut v,40);
        for i in 0..40u32 {u32b(&mut v,if i%4==3 {4} else {0});}
        string(&mut v,"qwen4exp.ple.layers");u32b(&mut v,9);u32b(&mut v,5);u64b(&mut v,1);u32b(&mut v,1);
        let mut offset=0;
        for (name,[width,rows],kind) in tensors {
            string(&mut v,name);u32b(&mut v,2);u64b(&mut v,*width);u64b(&mut v,*rows);u32b(&mut v,*kind);u64b(&mut v,offset);
            let (block,bytes)=block_geometry(*kind).unwrap();
            offset+=(width*rows/block*bytes+31)&!31;
        }
        v.resize(((v.len()+31)&!31)+offset as usize,0);v
    }
    fn qwen4exp_estimate(v:Vec<u8>,precision:KvPrecision,context:u32)->Option<(u64,u64,u64)>{
        inspect_details(&mut Cursor::new(v),Instant::now()+Duration::from_secs(2),None,None,Some((precision,256,64,context)))
            .unwrap().reference_cache.map(|c|(c.bytes,c.extra,c.on_demand))
    }
    #[test]
    fn qwen4exp_estimate_matches_python_and_refuses_what_was_not_reviewed(){
        let output=("output.weight",[32,1],0);let table=(PLE_TABLE,[128,2],6);
        let estimate=|extra:&[(&str,u32)],tensors:&[(&str,[u64;2],u32)]|
            qwen4exp_estimate(qwen4exp_file(extra,tensors),KvPrecision::Q8_0,4096);
        // gguf.qwen4exp_memory_estimate and catalog.qwen4exp_candidate, batch 256 and microbatch 64.
        for (context,bytes,extra) in [(4096,121_864_192,25_908_226),(8192,177_569_792,40_289_282),(131_072,1_848_737_792,471_720_962),
            (524_288,7_196_475_392,1_852_302_338)] {
            assert_eq!(qwen4exp_estimate(qwen4exp_file(&[],&[output,table]),KvPrecision::Q8_0,context),Some((bytes,extra,0)));
        }
        assert_eq!(qwen4exp_estimate(qwen4exp_file(&[],&[output,table]),KvPrecision::F16,4096),None);
        assert_eq!(estimate(&[],&[table]),None);
        assert_eq!(estimate(&[],&[output]),None);
        for key in ["attention.sliding_window","attention.shared_kv_layers","attention.key_length_mla","ssm.other"] {
            assert_eq!(estimate(&[(key,1)],&[output,table]),None,"{key}");
        }
        // Layer flags of another type leave the file readable, without an estimate.
        let mut file=qwen4exp_file(&[],&[output,table]);
        let name=b"qwen4exp.attention.compress_ratios";
        let at=file.windows(name.len()).position(|part|part==name).unwrap()+name.len()+4;
        file[at]=6;
        assert_eq!(qwen4exp_estimate(file,KvPrecision::Q8_0,4096),None);
    }
    #[test]
    fn a_large_qwen4exp_table_counts_only_the_rows_in_use(){
        let lists=BTreeMap::from([
            ("qwen4exp.attention.recurrent_layers".to_owned(),(0..40).map(|i|u64::from(i%4!=3)).collect()),
            ("qwen4exp.attention.compress_ratios".to_owned(),(0..40).map(|i|if i%4==3 {4} else {0}).collect()),
            ("qwen4exp.ple.layers".to_owned(),vec![1])]);
        let values:BTreeMap<_,_>=QWEN4EXP_VALUES.iter().map(|(k,n)|(format!("qwen4exp.{k}"),u64::from(*n))).collect();
        let keys=values.keys().chain(lists.keys()).cloned().collect();
        let names=BTreeSet::from(["output.weight".to_owned()]);
        let on_demand=|rows:u64|reference_qwen4exp(&keys,&values,&lists,&names,Some((128,88,88*rows)),
            36_000_000_000,(KvPrecision::Q8_0,256,64,4096)).unwrap().on_demand;
        // 16 lookups, each on two pages, for two batches and all tokens of the run.
        let tokens=2*table_batch(256).unwrap();
        assert!(tokens>=2*256+6*2048);
        assert_eq!(on_demand(160_003_584),(88_u64*160_003_584).saturating_sub(tokens*16*2*page_bytes()));
        assert_eq!(on_demand(ON_DEMAND_FROM/88),0);
    }
    #[test]
    fn small_and_mxfp4_blocks_are_counted_in_whole_blocks(){
        // One block of 256 elements, or eight of 32: IQ2_XXS, IQ4_NL, IQ4_XS and MXFP4.
        for (kind,bytes) in [(16,66),(20,144),(23,136),(39,136)] {
            assert_eq!(parse(fixture(None,&[("a",256,kind,0)],160)).unwrap().tensor_bytes,bytes,"{kind}");
        }
    }
    #[test]
    fn reports_declared_tensor_layout_not_runtime_memory(){
        let v=fixture(None,&[("a",32,2,0),("b",16,1,32)],64);
        let len=v.len() as u64;
        let m=parse(v).unwrap();
        assert_eq!((m.tensor_elements,m.tensor_bytes,m.file_bytes),(48,50,len));
        assert_eq!(m.architecture_reported,"llama");
        assert_eq!(m.context_length_reported,Some(4096));
        assert_eq!(m.tensor_type_counts.get(&2),Some(&1));
        assert_eq!(m.shard_count_reported,None);
    }
    #[test]
    fn rejects_truncated_overlapping_and_misaligned_spans(){
        for (items,payload,error) in [
            (vec![("a",32,2,0)],17,InspectError::Truncated),
            (vec![("a",32,2,0),("b",32,2,0)],64,InspectError::InvalidStructure),
            (vec![("a",32,2,1)],64,InspectError::InvalidStructure),
        ] {assert_eq!(parse(fixture(None,&items,payload)),Err(error));}
    }
    #[test]
    fn rejects_unknown_types_invalid_block_and_duplicate_names(){
        assert_eq!(parse(fixture(None,&[("a",32,99,0)],64)),Err(InspectError::UnsupportedTensor));
        assert_eq!(parse(fixture(None,&[("a",31,2,0)],64)),Err(InspectError::InvalidStructure));
        assert_eq!(parse(fixture(None,&[("a",32,2,0),("a",32,2,32)],64)),Err(InspectError::InvalidStructure));
    }
    #[test]
    fn rejects_duplicate_metadata_and_inconsistent_shards(){
        assert_eq!(parse(fixture(Some(("llama.context_length",1)),&[("a",32,2,0)],32)),Err(InspectError::InvalidStructure));
        assert_eq!(parse(fixture(Some(("split.count",2)),&[("a",32,2,0)],32)),Err(InspectError::InvalidStructure));
    }
    #[test]
    fn rejects_unsupported_header_and_limits_without_allocating_weights(){
        let mut v=fixture(None,&[("a",32,2,0)],32);
        v[4..8].copy_from_slice(&4u32.to_le_bytes());
        assert_eq!(parse(v),Err(InspectError::UnsupportedFormat));
        let mut v=fixture(None,&[("a",32,2,0)],32);
        v[8..16].copy_from_slice(&(MAX_ENTRIES+1).to_le_bytes());
        assert_eq!(parse(v),Err(InspectError::Limit));
        let mut v=fixture(None,&[("a",32,2,0)],32);
        v[24..32].copy_from_slice(&(MAX_STRING+1).to_le_bytes());
        assert_eq!(parse(v),Err(InspectError::Limit));
    }
    #[test]
    fn stops_expired_inspection_and_rejects_empty_weight_file(){
        assert_eq!(inspect(&mut Cursor::new(vec![0;32]),Instant::now()),Err(InspectError::Deadline));
        assert_eq!(parse(fixture(None,&[],0)),Err(InspectError::InvalidStructure));
    }
}
