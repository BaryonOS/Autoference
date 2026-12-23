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
}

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
    Some(ReferenceCache { bytes: geometry.regular_kv_bytes, heads })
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
                if count>MAX_ARRAY { return Err(InspectError::Limit); }
                if let Some(width)=fixed_width(element) {
                    return self.skip(count.checked_mul(width).ok_or(InspectError::Limit)?);
                }
                if element!=8 { return Err(InspectError::UnsupportedValue); }
                for _ in 0..count { self.skip_string()?; }
                Ok(())
            }
            _ => Err(InspectError::UnsupportedValue),
        }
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
    reference: Option<(KvPrecision, u32)>,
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
    let reference_cache = reference.and_then(|(p, context)| reference_kv(&architecture, &keys, &numeric, p, context));
    drop(keys);
    drop(numeric);
    let mut names=BTreeSet::new();
    let mut retained=0usize;
    let mut spans=Vec::new();
    let mut tensor_elements=0u64;
    let mut tensor_bytes=0u64;
    let mut tensor_type_counts=BTreeMap::new();
    for _ in 0..tensor_count {
        remember(&mut names,&mut retained,r.label(64)?)?;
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
