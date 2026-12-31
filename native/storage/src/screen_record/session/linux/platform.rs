//! Private Linux measurement identity. No full inventories or sysfs paths.
use autoference_core::hardware::resources::linux_memory;
use serde_json::{json, Value};
use std::fs::{self, File};
use std::io::{ErrorKind, Read};
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

pub(super) fn observe(deadline: Instant, cancel: &AtomicBool) -> Option<(String, Value, Value)> {
    let mut info = String::new();
    File::open("/proc/cpuinfo")
        .ok()?
        .take(65537)
        .read_to_string(&mut info)
        .ok()?;
    let first = info.split("\n\n").next()?;
    if first.len() > 65536 {
        return None;
    }
    let cpu = cpu_identity(first)?;
    let kernel = read(Path::new("/proc/sys/kernel/osrelease"), 256)?;
    let release = distribution(&read(Path::new("/etc/os-release"), 16384)?)?;
    let memory = linux_memory::observe(deadline, cancel)?;
    let gpus = graphics(Path::new("/sys/class/drm"))?;
    Some((
        cpu,
        json!({"kernel":token(&kernel)?, "os_release":release}),
        json!({"mem_total":memory.value.total_bytes, "gpus":gpus}),
    ))
}

fn read(path: &Path, limit: u64) -> Option<String> {
    let mut text = String::new();
    File::open(path)
        .ok()?
        .take(limit + 1)
        .read_to_string(&mut text)
        .ok()?;
    (text.len() <= limit as usize).then_some(text)
}

fn cpu_identity(info: &str) -> Option<String> {
    // Match the fields consumed by stable_cpu in autoference-contracts.
    let mut cpu = String::new();
    let mut identified = false;
    for line in info.lines().take_while(|line| !line.trim().is_empty()) {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let name = name.trim();
        if !matches!(
            name,
            "vendor_id"
                | "cpu family"
                | "model"
                | "model name"
                | "stepping"
                | "microcode"
                | "flags"
                | "bugs"
                | "cache size"
                | "clflush size"
                | "address sizes"
                | "CPU implementer"
                | "CPU architecture"
                | "CPU variant"
                | "CPU part"
                | "CPU revision"
                | "Features"
        ) {
            continue;
        }
        let value = value.trim();
        if !value.is_ascii()
            || value.contains(['/', '\\'])
            || value.bytes().any(|b| b.is_ascii_control() && b != b'\t')
        {
            return None;
        }
        if matches!(name, "model name" | "CPU part") {
            identified |= !value.is_empty();
        }
        cpu.push_str(&format!("{name}: {value}\n"));
    }
    identified.then_some(cpu)
}

fn token(value: &str) -> Option<&str> {
    let value = value.trim();
    (!value.is_empty()
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._+-".contains(&b)))
    .then_some(value)
}

fn distribution(text: &str) -> Option<String> {
    let mut id = None;
    let mut version = None;
    for line in text.lines() {
        let Some((key, raw)) = line.split_once('=') else {
            continue;
        };
        let field = match key {
            "ID" => &mut id,
            "VERSION_ID" => &mut version,
            _ => continue,
        };
        let value = raw
            .strip_prefix('"')
            .and_then(|s| s.strip_suffix('"'))
            .or_else(|| raw.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')))
            .unwrap_or(raw);
        if field.replace(token(value)?).is_some() {
            return None;
        }
    }
    let mut result = format!("ID={}", id?);
    if let Some(version) = version {
        result.push_str(&format!("\nVERSION_ID={version}"));
    }
    Some(result)
}

fn pci_id(path: &Path) -> Option<String> {
    let text = read(path, 32)?;
    let id = text.trim().strip_prefix("0x")?;
    (id.len() == 4 && id.bytes().all(|b| b.is_ascii_hexdigit())).then(|| text.trim().to_owned())
}

fn graphics(root: &Path) -> Option<Vec<Value>> {
    let mut cards = Vec::new();
    for (index, entry) in fs::read_dir(root).ok()?.enumerate() {
        if index >= 1024 {
            return None;
        }
        let entry = entry.ok()?;
        let name = entry.file_name();
        let Some(number) = name.to_str()?.strip_prefix("card") else {
            continue;
        };
        if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let device = entry.path().join("device");
        let target = device.canonicalize().ok()?;
        // The v1 GPU inventory covers PCI devices. Platform and virtual
        // displays have no PCI identity and cannot be selected by this plan.
        let bus = fs::read_link(target.join("subsystem")).ok()?;
        if bus.file_name()? != "pci" {
            continue;
        }
        let pci = target.file_name()?.to_str()?;
        if pci.len() != 12
            || !pci.bytes().enumerate().all(|(i, b)| match i {
                4 | 7 => b == b':',
                10 => b == b'.',
                _ => b.is_ascii_hexdigit(),
            })
        {
            return None;
        }
        let driver = match fs::read_link(device.join("driver")) {
            Ok(path) => Some(token(path.file_name()?.to_str()?)?.to_owned()),
            Err(e) if e.kind() == ErrorKind::NotFound => None,
            Err(_) => return None,
        };
        let vram = device.join("mem_info_vram_total");
        let total = if vram.try_exists().ok()? {
            Some(read(&vram, 32)?.trim().parse::<u64>().ok()?)
        } else {
            None
        };
        cards.push(json!({"pci":pci, "vendor":pci_id(&device.join("vendor"))?,
            "device":pci_id(&device.join("device"))?, "driver":driver, "vram_total":total}));
    }
    cards.sort_by(|a, b| a["pci"].as_str().cmp(&b["pci"].as_str()));
    Some(cards)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_first_cpu_and_distribution_identity_survive() {
        let info =
            "processor: 0\nmodel name : Example\nSerial: private\nflags: a b\n\nCPU part: other";
        assert_eq!(
            cpu_identity(info).unwrap(),
            "model name: Example\nflags: a b\n"
        );
        assert_eq!(
            distribution(
                "HOME_URL=https://example.com\nVERSION_ID=\"42\"\nID=sample\nBUILD_ID=private"
            )
            .unwrap(),
            "ID=sample\nVERSION_ID=42"
        );
        assert!(cpu_identity("flags: a b\n\nCPU part: other").is_none());
        assert!(cpu_identity("model name: ").is_none());
        assert!(distribution("NAME=Example").is_none());
        assert!(distribution("ID=/private").is_none());
        assert!(distribution("ID=a\nID=b").is_none());
    }

    #[test]
    fn drm_requires_identity_and_omits_paths_and_transient_counters() {
        use std::os::unix::fs::symlink;
        let root =
            std::env::temp_dir().join(format!("autoference-test-drm-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let card = root.join("card0");
        let device = root.join("0000:01:00.0");
        fs::create_dir(&card).unwrap();
        fs::create_dir(&device).unwrap();
        symlink(&device, card.join("device")).unwrap();
        symlink("../../bus/pci", device.join("subsystem")).unwrap();
        let display = root.join("card1");
        let platform = root.join("simple-framebuffer.0");
        fs::create_dir(&display).unwrap();
        fs::create_dir(&platform).unwrap();
        symlink(&platform, display.join("device")).unwrap();
        symlink("../../bus/platform", platform.join("subsystem")).unwrap();
        assert!(graphics(&root).is_none());
        fs::write(device.join("vendor"), "0x1002\n").unwrap();
        assert!(graphics(&root).is_none());
        fs::write(device.join("device"), "0x1234\n").unwrap();
        fs::write(device.join("mem_info_vram_total"), "8192").unwrap();
        fs::write(device.join("mem_info_vram_used"), "4096").unwrap();
        fs::write(device.join("serial"), "private").unwrap();
        symlink("../../drivers/amdgpu", device.join("driver")).unwrap();
        assert_eq!(
            graphics(&root).unwrap(),
            vec![json!({"pci":"0000:01:00.0","vendor":"0x1002",
            "device":"0x1234","driver":"amdgpu","vram_total":8192})]
        );
        // The list goes into the measurement identity: use and link speed never change it,
        // a lost reading refuses, and an absent card is another computer.
        let whole = graphics(&root).unwrap();
        fs::write(device.join("mem_info_vram_used"), "8192").unwrap();
        fs::write(device.join("current_link_width"), "1").unwrap();
        assert_eq!(graphics(&root).unwrap(), whole);
        fs::remove_file(device.join("device")).unwrap();
        assert!(graphics(&root).is_none());
        fs::write(device.join("device"), "0x1234\n").unwrap();
        assert_eq!(graphics(&root).unwrap(), whole);
        fs::remove_dir_all(&card).unwrap();
        assert_eq!(graphics(&root).unwrap(), Vec::<Value>::new());
        fs::remove_dir_all(root).unwrap();
    }
}
