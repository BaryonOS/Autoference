//! Read-only observation of a user-authorized ordered set of already open files.
//! This is not a trusted path picker, immutable snapshot, complete model
//! verification, qualification or execution boundary.
use crate::gguf::{self, FileLayout, InspectError};
use crate::runtime::KvPrecision;
use autoference_contracts::file_identity::{digest_ordered_shards, ContentIdentity, FileStamp, IdentityError};
use std::collections::BTreeSet;
use std::fs::File;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

pub mod lifecycle;
#[cfg(target_os = "linux")]
pub mod selection_linux;

pub const MAX_SHARDS: usize = 128;
const MAX_TENSORS: u64 = 200_000;
const MAX_TENSOR_NAME_BYTES: usize = 16 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ObservationError {
    NotAuthorized,
    InvalidSelection,
    ByteBudget,
    Topology,
    MetadataConflict,
    AggregateLimit,
    Deadline,
    Cancelled,
    Inspect(InspectError),
    Identity(IdentityError),
}

impl From<IdentityError> for ObservationError {
    fn from(error: IdentityError) -> Self {
        match error {
            IdentityError::Deadline => Self::Deadline,
            IdentityError::Cancelled => Self::Cancelled,
            IdentityError::Limit => Self::ByteBudget,
            _ => Self::Identity(error),
        }
    }
}

impl From<InspectError> for ObservationError {
    fn from(error: InspectError) -> Self {
        match error {
            InspectError::Deadline => Self::Deadline,
            InspectError::Cancelled => Self::Cancelled,
            _ => Self::Inspect(error),
        }
    }
}

/// A one-use in-memory selection of open handles. The native caller is
/// responsible for obtaining a fresh affirmative decision, acquiring only
/// approved local regular files, verifying the selection and scheduling I/O.
/// No paths or file handles are returned by the resulting observation.
pub struct AuthorizedLocalSelection {
    files: Vec<File>,
    max_bytes: u64,
    approved_stamps: Option<Vec<FileStamp>>,
}

/// Provisional CPU memory for a single inspected dense declaration. The
/// cache can be representable even when the peak calculation overflows.
pub struct CpuMemoryEstimate {
    pub cache_bytes: u64,
    pub host_bytes: Option<u64>,
    /// On the graphics card, with every layer there.
    pub card_bytes: Option<u64>,
}

impl CpuMemoryEstimate {
    /// Memory of the computer. With a card also what the card holds, since
    /// the runtime may keep a copy while it loads.
    pub fn required_host(&self, on_card: bool) -> Option<u64> {
        self.host_bytes?.checked_add(if on_card { self.card_bytes? } else { 0 })
    }
}

impl AuthorizedLocalSelection {
    /// The selection's own open handles, in order; never reopened by path.
    pub(crate) fn files(&self) -> &[File] {
        &self.files
    }

    pub fn from_open_files(
        affirmative: bool,
        files: Vec<File>,
        max_bytes: u64,
    ) -> Result<Self, ObservationError> {
        if !affirmative {
            return Err(ObservationError::NotAuthorized);
        }
        if files.is_empty() || files.len() > MAX_SHARDS || max_bytes == 0 {
            return Err(ObservationError::InvalidSelection);
        }
        Ok(Self { files, max_bytes, approved_stamps: None })
    }

    /// The same open handles are used for parsing and hashing, with transient
    /// size and timestamp checks before/after both stages. Ordinary mutation
    /// detection is NOT proof against hostile writes or an immutable snapshot.
    /// No path is reopened; no model data is executed, persisted or transmitted.
    /// Deadline/cancellation are cooperative between blocking OS I/O calls.
    pub fn observe(
        mut self,
        deadline: Instant,
        cancel: &AtomicBool,
    ) -> Result<LocalModelObservation, ObservationError> {
        self.observe_for_precision(deadline, cancel, None).map(|(model, _)| model)
    }

    /// Also project a dense Q8_0 KV byte estimate at the fixed reference capacity.
    /// This excludes weights and workspace and cannot establish resource admission.
    pub fn observe_with_reference_kv(
        self,
        deadline: Instant,
        cancel: &AtomicBool,
    ) -> Result<(LocalModelObservation, Option<u64>), ObservationError> {
        self.observe_with_reference_memory(deadline, cancel)
            .map(|(model, memory)| (model, memory.map(|m| m.cache_bytes)))
    }

    /// CPU baseline from catalog.baseline, Q8_0, batch 256, microbatch 64.
    pub fn observe_with_reference_memory(
        self, deadline: Instant, cancel: &AtomicBool,
    ) -> Result<(LocalModelObservation, Option<CpuMemoryEstimate>), ObservationError> {
        self.observe_with_memory_at(crate::runtime::REFERENCE_CONTEXT, deadline, cancel)
    }

    /// The same baseline for another context size.
    pub fn observe_with_memory_at(
        mut self, context: u32, deadline: Instant, cancel: &AtomicBool,
    ) -> Result<(LocalModelObservation, Option<CpuMemoryEstimate>), ObservationError> {
        self.observe_for_precision(deadline, cancel, Some((KvPrecision::Q8_0, 256, 64, context)))
    }

    /// The declared context length and the same estimate, from the metadata
    /// only. The contents are not hashed, so this identifies no model.
    pub fn memory_at(
        mut self, context: u32, deadline: Instant, cancel: &AtomicBool,
    ) -> Result<(Option<u64>, Option<CpuMemoryEstimate>), ObservationError> {
        let read = self.metadata(deadline, cancel, Some((KvPrecision::Q8_0, 256, 64, context)))?;
        Ok((read.context, read.memory))
    }

    /// Windows opens a model by its path, so its file must stay the one that is
    /// read here: opened again so that nobody can write, rename or replace it.
    #[cfg(windows)]
    pub(crate) fn hold_in_place(&mut self) -> Result<(), crate::runtime::RuntimeError> {
        for file in &mut self.files {
            let path = autoference_windows_fs::program::path_of(file).map_err(|_| autoference_contracts::IdentityError::Io)
                .map_err(crate::runtime::RuntimeError::Identity)?;
            *file = crate::runtime::import_windows::open_fixed(&path)?;
        }
        Ok(())
    }

    /// Borrows the selection, so a caller can keep the handles open (ADR-008
    /// model channel); the public observations above still consume it.
    pub(crate) fn observe_for_precision(
        &mut self,
        deadline: Instant,
        cancel: &AtomicBool,
        plan: Option<(KvPrecision, u32, u32, u32)>,
    ) -> Result<(LocalModelObservation, Option<CpuMemoryEstimate>), ObservationError> {
        let Metadata { stamps, total_bytes, layouts, tensor_count, context, blocks, memory } = self.metadata(deadline, cancel, plan)?;
        let identity = digest_ordered_shards(&mut self.files, self.max_bytes, deadline, cancel)?;
        verify_stamps(&self.files, &stamps, deadline, cancel)?;
        if identity.total_bytes != total_bytes {
            return Err(ObservationError::Identity(IdentityError::Changed));
        }
        check(deadline, cancel)?;
        Ok((LocalModelObservation {
            layouts,
            identity,
            tensor_count,
            context_length_reported: context,
            block_count_reported: blocks,
        }, memory))
    }

    fn metadata(
        &mut self,
        deadline: Instant,
        cancel: &AtomicBool,
        plan: Option<(KvPrecision, u32, u32, u32)>,
    ) -> Result<Metadata, ObservationError> {
        check(deadline, cancel)?;
        let mut stamps = Vec::with_capacity(self.files.len());
        let mut total_bytes = 0u64;
        for (index, file) in self.files.iter().enumerate() {
            check(deadline, cancel)?;
            let stamp = FileStamp::capture(file)?;
            if self.approved_stamps.as_ref().is_some_and(|approved| approved.get(index) != Some(&stamp)) {
                return Err(ObservationError::Identity(IdentityError::Changed));
            }
            total_bytes = total_bytes.checked_add(stamp.byte_len()).ok_or(ObservationError::ByteBudget)?;
            if total_bytes > self.max_bytes {
                return Err(ObservationError::ByteBudget);
            }
            stamps.push(stamp);
        }

        let count = self.files.len() as u64;
        let mut layouts: Vec<FileLayout> = Vec::with_capacity(self.files.len());
        let mut names = BTreeSet::new();
        let mut name_bytes = 0usize;
        let mut tensor_count = 0u64;
        let mut declared_total = None;
        let mut context = None;
        let mut blocks = None;
        let mut cache = None;

        for (index, (file, stamp)) in self.files.iter_mut().zip(stamps.iter()).enumerate() {
            check(deadline, cancel)?;
            stamp.verify(file)?;
            let first_architecture = layouts.first().map(|first| first.architecture_reported.as_str());
            let details = gguf::inspect_details(file, deadline, Some(cancel), first_architecture, plan)?;
            if index == 0 {
                cache = details.reference_cache;
            } else if !details.split_metadata_only {
                cache = None;
            }
            stamp.verify(file)?;
            let layout = details.layout;
            if layout.file_bytes != stamp.byte_len() {
                return Err(ObservationError::Identity(IdentityError::Changed));
            }
            match (layout.shard_index_reported, layout.shard_count_reported) {
                (None, None) if count == 1 => {}
                (Some(i), Some(n)) if i == index as u64 && n == count => {}
                _ => return Err(ObservationError::Topology),
            }
            // Require a declared aggregate count in the first shard of a split
            // model; subsequent shards may omit it but cannot contradict it.
            if index == 0 && count > 1 && details.total_tensor_count_reported.is_none() {
                return Err(ObservationError::Topology);
            }
            combine(&mut declared_total, details.total_tensor_count_reported)?;
            combine(&mut context, layout.context_length_reported)?;
            combine(&mut blocks, layout.block_count_reported)?;
            if layouts.first().is_some_and(|first| first.architecture_reported != layout.architecture_reported || first.version != layout.version) {
                return Err(ObservationError::MetadataConflict);
            }
            tensor_count = tensor_count.checked_add(layout.tensor_count).ok_or(ObservationError::AggregateLimit)?;
            if tensor_count > MAX_TENSORS {
                return Err(ObservationError::AggregateLimit);
            }
            for name in details.tensor_names {
                check(deadline, cancel)?;
                name_bytes = name_bytes.checked_add(name.len()).ok_or(ObservationError::AggregateLimit)?;
                if name_bytes > MAX_TENSOR_NAME_BYTES {
                    return Err(ObservationError::AggregateLimit);
                }
                if !names.insert(name) {
                    return Err(ObservationError::Topology);
                }
            }
            layouts.push(layout);
        }
        if declared_total.is_some_and(|total| total != tensor_count) || names.len() as u64 != tensor_count {
            return Err(ObservationError::Topology);
        }
        // Do not retain potentially identifying/untrusted tensor names beyond
        // the transient duplicate check.
        drop(names);
        verify_stamps(&self.files, &stamps, deadline, cancel)?;
        let memory = cache.zip(plan).map(|(cache, (precision, batch, ubatch, context))| CpuMemoryEstimate {
            cache_bytes: cache.bytes,
            host_bytes: crate::hardware::weight_workspace::reference_host_bytes(
                total_bytes.saturating_sub(cache.on_demand), cache.bytes, cache.heads, batch, ubatch, precision, context,
            ).and_then(|bytes| bytes.checked_add(cache.extra)),
            card_bytes: crate::hardware::weight_workspace::full_card_bytes(
                total_bytes.saturating_sub(cache.off_card), cache.bytes, cache.heads, ubatch, precision, context,
            ).and_then(|bytes| bytes.checked_add(cache.extra)),
        });
        Ok(Metadata { stamps, total_bytes, layouts, tensor_count, context, blocks, memory })
    }
}

struct Metadata {
    stamps: Vec<FileStamp>,
    total_bytes: u64,
    layouts: Vec<FileLayout>,
    tensor_count: u64,
    context: Option<u64>,
    blocks: Option<u64>,
    memory: Option<CpuMemoryEstimate>,
}

/// Observed bytes and declared structural metadata only. In particular, this
/// does not establish immutable snapshot provenance, full architecture metadata
/// or layer coverage, runtime suitability, quality, safety or qualification.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LocalModelObservation {
    pub layouts: Vec<FileLayout>,
    pub identity: ContentIdentity,
    pub tensor_count: u64,
    pub context_length_reported: Option<u64>,
    pub block_count_reported: Option<u64>,
}

fn combine(target: &mut Option<u64>, observed: Option<u64>) -> Result<(), ObservationError> {
    if let Some(value) = observed {
        if target.is_some_and(|old| old != value) {
            return Err(ObservationError::MetadataConflict);
        }
        *target = Some(value);
    }
    Ok(())
}

fn check(deadline: Instant, cancel: &AtomicBool) -> Result<(), ObservationError> {
    if cancel.load(Ordering::Acquire) {
        return Err(ObservationError::Cancelled);
    }
    if Instant::now() >= deadline {
        return Err(ObservationError::Deadline);
    }
    Ok(())
}

fn verify_stamps(files: &[File], stamps: &[FileStamp], deadline: Instant, cancel: &AtomicBool) -> Result<(), ObservationError> {
    for (file, stamp) in files.iter().zip(stamps) {
        check(deadline, cancel)?;
        stamp.verify(file)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{self, OpenOptions};
    use std::io::Write;
    use std::path::PathBuf;
    use std::sync::atomic::AtomicU64;
    use std::time::{Duration, SystemTime};

    static SEQ: AtomicU64 = AtomicU64::new(0);
    struct Fixture {
        dir: PathBuf,
        files: Vec<File>,
    }
    impl Fixture {
        fn new(parts: &[Vec<u8>]) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "autoference-local-model-{}-{}-{}",
                std::process::id(),
                SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_nanos(),
                SEQ.fetch_add(1, Ordering::Relaxed),
            ));
            fs::create_dir(&dir).unwrap();
            let mut fixture = Self { dir, files: Vec::new() };
            for (i, part) in parts.iter().enumerate() {
                let path = fixture.dir.join(i.to_string());
                let mut file = OpenOptions::new().create_new(true).write(true).open(&path).unwrap();
                file.write_all(part).unwrap();
                file.sync_all().unwrap();
                drop(file);
                fixture.files.push(File::open(path).unwrap());
            }
            fixture
        }
        fn take(&mut self) -> Vec<File> {
            std::mem::take(&mut self.files)
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            self.files.clear();
            let _ = fs::remove_dir_all(&self.dir);
        }
    }
    fn u32b(v: &mut Vec<u8>, n: u32) { v.extend(n.to_le_bytes()); }
    fn u64b(v: &mut Vec<u8>, n: u64) { v.extend(n.to_le_bytes()); }
    fn string(v: &mut Vec<u8>, s: &str) { u64b(v, s.len() as u64); v.extend(s.as_bytes()); }
    fn text(v: &mut Vec<u8>, k: &str, s: &str) { string(v, k); u32b(v, 8); string(v, s); }
    fn integer(v: &mut Vec<u8>, k: &str, n: u32) { string(v, k); u32b(v, 4); u32b(v, n); }
    fn model(arch: &str, context: u32, name: &str, shard: Option<(u32,u32,u32)>) -> Vec<u8> {
        let mut v = b"GGUF".to_vec();
        u32b(&mut v, 3);
        u64b(&mut v, 1);
        u64b(&mut v, if shard.is_some() {6} else {3});
        text(&mut v, "general.architecture", arch);
        integer(&mut v, &format!("{arch}.context_length"), context);
        integer(&mut v, &format!("{arch}.block_count"), 1);
        if let Some((index, count, total)) = shard {
            integer(&mut v, "split.no", index);
            integer(&mut v, "split.count", count);
            integer(&mut v, "split.tensors.count", total);
        }
        string(&mut v, name);
        u32b(&mut v, 1); u64b(&mut v, 32); u32b(&mut v, 2); u64b(&mut v, 0);
        v.resize((v.len() + 31) & !31, 0);
        v.resize(v.len() + 18, 0);
        v
    }
    fn observe(parts: &[Vec<u8>]) -> Result<LocalModelObservation, ObservationError> {
        let mut f = Fixture::new(parts);
        AuthorizedLocalSelection::from_open_files(true, f.take(), 1024 * 1024)?
            .observe(Instant::now() + Duration::from_secs(5), &AtomicBool::new(false))
    }
    #[test]
    fn single_file_matches_independently_generated_python_digest() {
        let observed = observe(&[model("llama", 4096, "a", None)]).unwrap();
        assert_eq!(observed.identity.total_bytes, 210);
        assert_eq!(observed.identity.model_sha256, "aea5c06bae48286f8ef37e3662b87560c0996a790f5e02b7d8dd1cb0f4a4b325");
        assert_eq!(observed.tensor_count, 1);
        assert_eq!(observed.context_length_reported, Some(4096));
        assert_eq!(observed.block_count_reported, Some(1));
    }
    #[test]
    fn ordered_shards_match_independently_generated_python_digest() {
        let first = model("llama", 4096, "a", Some((0,2,2)));
        let second = model("llama", 4096, "b", Some((1,2,2)));
        let observed = observe(&[first.clone(), second.clone()]).unwrap();
        assert_eq!(observed.identity.total_bytes, 612);
        assert_eq!(observed.identity.model_sha256, "074bd787ea89d87166c92f6096fab49f19c78a2ff9f1709c62db59f2ecc72698");
        assert_eq!(observed.tensor_count, 2);
        assert_eq!(observe(&[second, first.clone()]), Err(ObservationError::Topology));
        assert_eq!(observe(&[first]), Err(ObservationError::Topology));
    }
    #[test]
    fn dense_kv_uses_only_unambiguous_metadata_from_the_authorized_files() {
        fn part(index: u32, extra: &[(&str, u32)], split_only: bool) -> Vec<u8> {
            named("llama", index, extra, split_only)
        }
        fn named(arch: &str, index: u32, extra: &[(&str, u32)], split_only: bool) -> Vec<u8> {
            let mut v = b"GGUF".to_vec();
            u32b(&mut v, 3);
            u64b(&mut v, 1);
            u64b(&mut v, if split_only { 3 } else { 6 + extra.len() as u64 });
            if !split_only {
                text(&mut v, "general.architecture", arch);
                integer(&mut v, &format!("{arch}.context_length"), 524288);
                integer(&mut v, &format!("{arch}.block_count"), 1);
                for &(key, n) in extra { integer(&mut v, &key.replacen("llama", arch, 1), n); }
            }
            integer(&mut v, "split.no", index);
            integer(&mut v, "split.count", 2);
            integer(&mut v, "split.tensors.count", 2);
            string(&mut v, if index == 0 { "blk.0.weight" } else { "output.weight" });
            u32b(&mut v, 1); u64b(&mut v, 32); u32b(&mut v, 2); u64b(&mut v, 0);
            v.resize(((v.len() + 31) & !31) + 18, 0);
            v
        }
        let estimate_of = |arch: &str, fields: &[(&str, u32)], split_only| {
            let mut f = Fixture::new(&[named(arch, 0, fields, false), named(arch, 1, &[], split_only)]);
            AuthorizedLocalSelection::from_open_files(true, f.take(), 1024 * 1024).unwrap()
                .observe_with_reference_kv(Instant::now() + Duration::from_secs(5), &AtomicBool::new(false))
                .unwrap().1
        };
        let estimate = |fields: &[(&str, u32)], split_only| estimate_of("llama", fields, split_only);
        let mut fields = vec![("llama.attention.head_count", 4), ("llama.embedding_length", 128)];
        assert_eq!(estimate(&fields, true), Some(142_606_336));
        fields.push(("llama.attention.head_count_kv", 1));
        assert_eq!(estimate(&fields, true), Some(35_651_584));
        let pair = [part(0, &fields, false), part(1, &[], true)];
        let bytes = pair.iter().map(Vec::len).sum::<usize>();
        let mut f = Fixture::new(&pair);
        let memory = AuthorizedLocalSelection::from_open_files(true, f.take(), 1024 * 1024).unwrap()
            .observe_with_reference_memory(Instant::now() + Duration::from_secs(5), &AtomicBool::new(false))
            .unwrap().1.unwrap();
        assert_eq!(memory.cache_bytes, 35_651_584);
        assert_eq!(memory.host_bytes, Some(((bytes as u64 + 35_651_584) * 112 / 100) + (5 << 30)));
        assert_eq!(estimate(&fields, false), None);
        for field in ["llama.attention.recurrent_layers", "llama.attention.shared_kv_layers", "llama.ssm.inner_size",
                      "llama.attention.indexer.head_count", "llama.nextn_predict_layers"] {
            fields.push((field, 1));
            assert_eq!(estimate(&fields, true), None);
            fields.pop();
        }
        // A window and experts never need more than every layer at the whole context.
        for field in ["llama.attention.sliding_window", "llama.expert_count"] {
            fields.push((field, 1));
            for arch in crate::hardware::allocation::DENSE_ARCHITECTURES {
                assert_eq!(estimate_of(arch, &fields, true), Some(35_651_584), "{arch}");
            }
            fields.pop();
        }
        for arch in ["qwen4exp", "qwen35moe", "gemma4", "unknown"] {
            assert_eq!(estimate_of(arch, &fields, true), None, "{arch}");
        }
        fields.push(("llama.attention.key_length", 33));
        assert_eq!(estimate(&fields, true), Some(53_477_376));
        fields[1].1 = 127;
        assert_eq!(estimate(&fields, true), None);
        fields[0].1 = 0;
        assert_eq!(estimate(&fields, true), None);
        assert_eq!(estimate(&[], true), None);
    }

    #[test]
    fn pinned_split_layout_matches_python_without_requiring_repeated_metadata() {
        fn part(index: u16) -> Vec<u8> {
            let mut v = b"GGUF".to_vec();
            u32b(&mut v, 3);
            u64b(&mut v, 1);
            u64b(&mut v, if index == 0 { 6 } else { 3 });
            if index == 0 {
                text(&mut v, "general.architecture", "fixture");
                integer(&mut v, "fixture.context_length", 524288);
                integer(&mut v, "fixture.block_count", 1);
            }
            for (key, value) in [("split.no", index), ("split.count", 2)] {
                string(&mut v, key);
                u32b(&mut v, 2);
                v.extend(value.to_le_bytes());
            }
            string(&mut v, "split.tensors.count");
            u32b(&mut v, 5);
            u32b(&mut v, 2);
            string(&mut v, if index == 0 { "blk.0.weight" } else { "output.weight" });
            u32b(&mut v, 1); u64b(&mut v, 32); u32b(&mut v, 2); u64b(&mut v, 0);
            v.resize(((v.len() + 31) & !31) + 18, 0);
            v
        }
        let observed = observe(&[part(0), part(1)]).unwrap();
        assert_eq!(observed.identity.model_sha256, "c605bceeb5f29e75870b1d3754f62be6b36390f05ea210221ead296f344754c9");
        assert_eq!(observed.identity.total_bytes, 484);
        assert_eq!(observed.context_length_reported, Some(524288));
        assert_eq!(observed.block_count_reported, Some(1));
        assert_eq!(observed.layouts[1].architecture_reported, "fixture");
        assert!(observe(&[part(1), part(0)]).is_err());
        assert!(observe(&[part(1)]).is_err());
        assert!(gguf::inspect(&mut std::io::Cursor::new(part(1)), Instant::now()+Duration::from_secs(2)).is_err());
    }

    #[test]
    fn duplicate_names_inconsistent_metadata_and_incomplete_tensors_rejected() {
        let first = model("llama", 4096, "a", Some((0,2,2)));
        assert_eq!(observe(&[first.clone(), model("llama", 4096, "a", Some((1,2,2)))]), Err(ObservationError::Topology));
        assert_eq!(observe(&[first.clone(), model("llama", 8192, "b", Some((1,2,2)))]), Err(ObservationError::MetadataConflict));
        assert_eq!(observe(&[first, model("other", 4096, "b", Some((1,2,2)))]), Err(ObservationError::MetadataConflict));
        assert_eq!(observe(&[model("llama", 4096, "a", Some((0,2,3))), model("llama", 4096, "b", Some((1,2,3)))]), Err(ObservationError::Topology));
    }
    #[test]
    fn refuses_unauthorized_empty_and_over_budget_selection() {
        let mut f = Fixture::new(&[model("llama", 4096, "a", None)]);
        assert!(matches!(AuthorizedLocalSelection::from_open_files(false, f.take(), 1000), Err(ObservationError::NotAuthorized)));
        assert!(matches!(AuthorizedLocalSelection::from_open_files(true, Vec::new(), 1000), Err(ObservationError::InvalidSelection)));
        let mut f = Fixture::new(&[model("llama", 4096, "a", None)]);
        let result = AuthorizedLocalSelection::from_open_files(true, f.take(), 209).unwrap()
            .observe(Instant::now() + Duration::from_secs(5), &AtomicBool::new(false));
        assert_eq!(result, Err(ObservationError::ByteBudget));
    }
    #[test]
    fn checks_deadline_and_cancellation_before_inspection() {
        for cancelled in [false, true] {
            let mut f = Fixture::new(&[model("llama", 4096, "a", None)]);
            let result = AuthorizedLocalSelection::from_open_files(true, f.take(), 1000).unwrap()
                .observe(Instant::now(), &AtomicBool::new(cancelled));
            assert_eq!(result, Err(if cancelled {ObservationError::Cancelled} else {ObservationError::Deadline}));
        }
    }
    #[test]
    fn rejects_ordinary_changes_between_stages() {
        let mut f = Fixture::new(&[model("llama", 4096, "a", None)]);
        let stamp = FileStamp::capture(&f.files[0]).unwrap();
        let mut writer = OpenOptions::new().append(true).open(f.dir.join("0")).unwrap();
        writer.write_all(b"changed").unwrap();
        writer.sync_all().unwrap();
        drop(writer);
        assert_eq!(
            verify_stamps(&f.take(), &[stamp], Instant::now() + Duration::from_secs(5), &AtomicBool::new(false)),
            Err(ObservationError::Identity(IdentityError::Changed))
        );
    }
}
