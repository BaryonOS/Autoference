//! P03.7: Linux AArch64 runtime target observations, never execution authority.
//! Reuse H's process/build-context ISA observation and the existing retained
//! file identity contract. Neither a header nor a feature match authenticates
//! a binary, establishes loader compatibility or authorizes a workload.

use crate::hardware::topology::{CpuMemoryTopology, IsaExtension, TopologySource};
use autoference_contracts::file_identity::{FileStamp, IdentityError};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

const ELF_HEADER_BYTES: usize = 64;
const ARM_FEATURES: [IsaExtension; 5] = [
    IsaExtension::Neon, IsaExtension::Dotprod, IsaExtension::Fp16,
    IsaExtension::Sve, IsaExtension::Sve2,
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Arm64Refusal {
    UnsupportedTarget,
    UnsupportedBackend,
    InvalidRequirements,
    UnknownIsa,
    InconsistentIsa,
    MissingRequiredFeature,
    InvalidElfHeader,
    Identity(IdentityError),
}

impl From<IdentityError> for Arm64Refusal {
    fn from(error: IdentityError) -> Self { Self::Identity(error) }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Arm64Backend {
    CpuReference,
    Accelerator,
}

/// Source-reviewed manifest requirements must describe the actual pinned
/// runtime artifact and dependencies. This checker cannot infer instructions
/// from an ELF header, a model name or an architecture string.
pub struct Arm64CpuRequirements {
    required: Vec<IsaExtension>,
}

impl Arm64CpuRequirements {
    pub fn new(required: &[IsaExtension]) -> Result<Self, Arm64Refusal> {
        if required.len() > ARM_FEATURES.len() || !required.contains(&IsaExtension::Neon)
            || required.iter().enumerate().any(|(i, v)| {
                !ARM_FEATURES.contains(v) || required[..i].contains(v)
            })
            || (required.contains(&IsaExtension::Sve2) && !required.contains(&IsaExtension::Sve))
        {
            return Err(Arm64Refusal::InvalidRequirements);
        }
        Ok(Self { required: required.to_vec() })
    }

    /// The current build target must actually be Linux AArch64. The H
    /// observation describes only its process/build context, not every core
    /// or all CPU eligibility and migration conditions of the future worker.
    pub fn compare_current_target(&self, topology: &CpuMemoryTopology,
                                  backend: Arm64Backend) -> Result<(), Arm64Refusal> {
        if !cfg!(all(target_os = "linux", target_arch = "aarch64")) {
            return Err(Arm64Refusal::UnsupportedTarget);
        }
        self.compare_reported(topology, backend)
    }

    fn compare_reported(&self, topology: &CpuMemoryTopology,
                        backend: Arm64Backend) -> Result<(), Arm64Refusal> {
        if backend != Arm64Backend::CpuReference {
            return Err(Arm64Refusal::UnsupportedBackend);
        }
        if topology.target_architecture != "aarch64"
            || topology.source != TopologySource::LinuxSysfsReported
        {
            return Err(Arm64Refusal::UnsupportedTarget);
        }
        let isa = topology.process_isa.as_ref().ok_or(Arm64Refusal::UnknownIsa)?;
        if isa.detected.len() + isa.not_detected.len() > ARM_FEATURES.len()
            || isa.detected.iter().enumerate().any(|(i, v)| {
                !ARM_FEATURES.contains(v) || isa.detected[..i].contains(v)
                    || isa.not_detected.contains(v)
            })
            || isa.not_detected.iter().enumerate().any(|(i, v)| {
                !ARM_FEATURES.contains(v) || isa.not_detected[..i].contains(v)
            })
        {
            return Err(Arm64Refusal::InconsistentIsa);
        }
        for feature in &self.required {
            if isa.not_detected.contains(feature) {
                return Err(Arm64Refusal::MissingRequiredFeature);
            }
            if !isa.detected.contains(feature) {
                return Err(Arm64Refusal::UnknownIsa);
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ElfObjectType {
    Executable,
    Dynamic,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Arm64ElfObservation {
    pub object_type: ElfObjectType,
    pub byte_len: u64,
    pub program_header_count: u16,
}

fn u16_at(h: &[u8; ELF_HEADER_BYTES], offset: usize) -> u16 {
    u16::from_le_bytes(h[offset..offset+2].try_into().expect("fixed ELF64 field"))
}
fn u32_at(h: &[u8; ELF_HEADER_BYTES], offset: usize) -> u32 {
    u32::from_le_bytes(h[offset..offset+4].try_into().expect("fixed ELF64 field"))
}
fn u64_at(h: &[u8; ELF_HEADER_BYTES], offset: usize) -> u64 {
    u64::from_le_bytes(h[offset..offset+8].try_into().expect("fixed ELF64 field"))
}

fn parse_header(h: &[u8; ELF_HEADER_BYTES], byte_len: u64) -> Result<Arm64ElfObservation, Arm64Refusal> {
    // ELF64, little-endian, current version, System V or GNU/Linux ABI.
    // EM_AARCH64 = 183. Reject other machines (including x86-64/ARM32).
    if byte_len < ELF_HEADER_BYTES as u64 || &h[..7] != b"\x7fELF\x02\x01\x01"
        || !matches!(h[7], 0 | 3) || h[8] != 0
        || u16_at(h, 18) != 183 || u32_at(h, 20) != 1
        || u16_at(h, 52) != 64 || u16_at(h, 54) != 56
    {
        return Err(Arm64Refusal::InvalidElfHeader);
    }
    let object_type = match u16_at(h, 16) {
        2 => ElfObjectType::Executable,
        3 => ElfObjectType::Dynamic,
        _ => return Err(Arm64Refusal::InvalidElfHeader),
    };
    let program_header_count = u16_at(h, 56);
    let offset = u64_at(h, 32);
    if program_header_count == 0 || program_header_count == u16::MAX
        || offset < ELF_HEADER_BYTES as u64
        || offset.checked_add(u64::from(program_header_count) * 56)
            .is_none_or(|end| end > byte_len)
    {
        return Err(Arm64Refusal::InvalidElfHeader);
    }
    Ok(Arm64ElfObservation { object_type, byte_len, program_header_count })
}

fn check_time(deadline: Instant, cancel: &AtomicBool) -> Result<(), Arm64Refusal> {
    if cancel.load(Ordering::Acquire) {
        return Err(IdentityError::Cancelled.into());
    }
    if Instant::now() >= deadline {
        return Err(IdentityError::Deadline.into());
    }
    Ok(())
}

/// Bounded read of an already authorized open regular file. Do not reopen a
/// path, execute, parse dependencies or claim that ET_DYN is a loadable
/// executable. The shared stamp catches ordinary mutation only. The reader's
/// cursor ends after the header; a later R content check must rehash the full
/// same artifact and establish a stable owned execution handle independently.
pub fn observe_arm64_elf(file: &mut File, deadline: Instant,
                         cancel: &AtomicBool) -> Result<Arm64ElfObservation, Arm64Refusal> {
    check_time(deadline, cancel)?;
    let stamp = FileStamp::capture(file)?;
    if stamp.byte_len() < ELF_HEADER_BYTES as u64 {
        return Err(Arm64Refusal::InvalidElfHeader);
    }
    file.seek(SeekFrom::Start(0)).map_err(|_| IdentityError::Io)?;
    let mut header = [0; ELF_HEADER_BYTES];
    file.read_exact(&mut header).map_err(|_| IdentityError::Io)?;
    check_time(deadline, cancel)?;
    stamp.verify(file)?;
    parse_header(&header, stamp.byte_len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hardware::topology::ProcessIsaObservation;
    use std::fs::OpenOptions;
    use std::io::Write;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    fn topology() -> CpuMemoryTopology {
        CpuMemoryTopology { source: TopologySource::LinuxSysfsReported,
            target_architecture: "aarch64",
            process_isa: Some(ProcessIsaObservation {
                detected: vec![IsaExtension::Neon, IsaExtension::Dotprod],
                not_detected: vec![IsaExtension::Fp16, IsaExtension::Sve, IsaExtension::Sve2],
            }), ..Default::default() }
    }

    fn header() -> [u8; ELF_HEADER_BYTES] {
        let mut h = [0; ELF_HEADER_BYTES];
        h[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
        h[16..18].copy_from_slice(&3u16.to_le_bytes());
        h[18..20].copy_from_slice(&183u16.to_le_bytes());
        h[20..24].copy_from_slice(&1u32.to_le_bytes());
        h[32..40].copy_from_slice(&64u64.to_le_bytes());
        h[52..54].copy_from_slice(&64u16.to_le_bytes());
        h[54..56].copy_from_slice(&56u16.to_le_bytes());
        h[56..58].copy_from_slice(&1u16.to_le_bytes());
        h
    }

    #[test]
    fn reviewed_cpu_features_and_unsupported_backend() {
        let required = Arm64CpuRequirements::new(&[IsaExtension::Neon, IsaExtension::Dotprod]).unwrap();
        assert_eq!(required.compare_reported(&topology(), Arm64Backend::CpuReference), Ok(()));
        assert_eq!(required.compare_reported(&topology(), Arm64Backend::Accelerator), Err(Arm64Refusal::UnsupportedBackend));
        let optional = Arm64CpuRequirements::new(&[IsaExtension::Neon, IsaExtension::Fp16]).unwrap();
        assert_eq!(optional.compare_reported(&topology(), Arm64Backend::CpuReference), Err(Arm64Refusal::MissingRequiredFeature));
        if !cfg!(all(target_os = "linux", target_arch = "aarch64")) {
            assert_eq!(required.compare_current_target(&topology(), Arm64Backend::CpuReference), Err(Arm64Refusal::UnsupportedTarget));
        }
    }

    #[test]
    fn no_unknown_conflicting_or_cross_arch_feature_inference() {
        let required = Arm64CpuRequirements::new(&[IsaExtension::Neon, IsaExtension::Dotprod]).unwrap();
        let mut t = topology();
        t.process_isa.as_mut().unwrap().detected.pop();
        assert_eq!(required.compare_reported(&t, Arm64Backend::CpuReference), Err(Arm64Refusal::UnknownIsa));
        t.process_isa.as_mut().unwrap().not_detected.push(IsaExtension::Neon);
        assert_eq!(required.compare_reported(&t, Arm64Backend::CpuReference), Err(Arm64Refusal::InconsistentIsa));
        let mut t = topology();
        t.target_architecture = "x86_64";
        assert_eq!(required.compare_reported(&t, Arm64Backend::CpuReference), Err(Arm64Refusal::UnsupportedTarget));
        for bad in [&[][..], &[IsaExtension::Neon, IsaExtension::Neon], &[IsaExtension::Neon, IsaExtension::Avx2],
                    &[IsaExtension::Neon, IsaExtension::Sve2]] {
            assert!(matches!(Arm64CpuRequirements::new(bad), Err(Arm64Refusal::InvalidRequirements)));
        }
    }

    #[test]
    fn elf_header_rejects_other_targets_and_unbounded_tables() {
        assert_eq!(parse_header(&header(), 120).unwrap().object_type, ElfObjectType::Dynamic);
        assert_eq!(parse_header(&header(), 119), Err(Arm64Refusal::InvalidElfHeader));
        for (offset, value) in [(4, 1), (5, 2), (6, 0), (7, 9), (16, 1), (18, 62),
                                (20, 0), (52, 0), (54, 0), (56, 0)] {
            let mut h = header(); h[offset] = value;
            assert_eq!(parse_header(&h, 120), Err(Arm64Refusal::InvalidElfHeader));
        }
        let mut h = header();
        h[32..40].copy_from_slice(&u64::MAX.to_le_bytes());
        assert_eq!(parse_header(&h, u64::MAX), Err(Arm64Refusal::InvalidElfHeader));
    }

    #[test]
    fn retained_regular_file_header_and_cancel_deadline() {
        let path = std::env::temp_dir().join(format!("autoference-arm64-header-{}-{}",
            std::process::id(), SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()));
        let mut file = OpenOptions::new().create_new(true).read(true).write(true).open(&path).unwrap();
        file.write_all(&header()).unwrap();
        file.write_all(&[0; 56]).unwrap();
        file.sync_all().unwrap();
        let now = Instant::now();
        let cancel = AtomicBool::new(false);
        let observed = observe_arm64_elf(&mut file, now + Duration::from_secs(5), &cancel);
        let cancelled = observe_arm64_elf(&mut file, now + Duration::from_secs(5), &AtomicBool::new(true));
        let expired = observe_arm64_elf(&mut file, now, &cancel);
        drop(file);
        std::fs::remove_file(path).unwrap();
        assert_eq!(observed.unwrap().byte_len, 120);
        assert_eq!(cancelled, Err(Arm64Refusal::Identity(IdentityError::Cancelled)));
        assert_eq!(expired, Err(Arm64Refusal::Identity(IdentityError::Deadline)));
    }
}
