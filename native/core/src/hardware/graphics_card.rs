//! The one graphics card a reference run may use, chosen from kernel facts
//! only: no graphics library is loaded and no device is opened here. AMD
//! cards on Linux with the `amdgpu` driver. ADR-008/009, graphics card.
#[cfg(target_os = "linux")]
use super::weight_workspace::GIB;
#[cfg(target_os = "linux")]
use rustix::fs::{makedev, stat, FileType};
#[cfg(target_os = "linux")]
use std::path::Path;

/// The Linux device class of graphics cards; render nodes carry its minor.
#[cfg(target_os = "linux")]
const DRM_MAJOR: u32 = 226;
#[cfg(target_os = "linux")]
const SYSFS: &str = "/sys/class/drm";

/// Made on Linux only.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GraphicsCard {
    product: u16,
    minor: u32,
    /// What the run places on the card.
    needed: u64,
}

impl GraphicsCard {
    pub(crate) fn needed(&self) -> u64 {
        self.needed
    }
}

#[cfg(target_os = "linux")]
impl GraphicsCard {
    /// The AMD card with the most memory of its own. `None` without one, and
    /// with two of the same product, which the runtime cannot tell apart.
    pub fn find() -> Option<Self> {
        Self::find_in(Path::new(SYSFS))
    }

    fn find_in(sysfs: &Path) -> Option<Self> {
        let mut cards = Vec::new();
        for entry in std::fs::read_dir(sysfs).ok()? {
            let name = entry.ok()?.file_name();
            let Some(minor) = name.to_str().and_then(|n| n.strip_prefix("renderD")).and_then(|n| n.parse().ok()) else { continue };
            let device = sysfs.join(&name).join("device");
            let driver = std::fs::read_link(device.join("driver")).ok();
            if driver.as_deref().and_then(Path::file_name).is_none_or(|driver| driver != "amdgpu") {
                continue;
            }
            let product = read(&device, "device")?;
            let product = u16::from_str_radix(product.strip_prefix("0x")?, 16).ok()?;
            cards.push((number(&device, "mem_info_vram_total")?, Self { product, minor, needed: 0 }));
        }
        // Equal cards of different products: the order of a listing must not decide.
        let &(_, card) = cards.iter().max_by_key(|(total, card)| (*total, card.product))?;
        (cards.iter().filter(|(_, other)| other.product == card.product).count() == 1).then_some(card)
    }

    /// This card for a run that places `needed` bytes on it, when this user can
    /// reach it and there is room now.
    pub fn for_run(self, needed: u64) -> Option<Self> {
        Some(Self { needed, ..self }).filter(Self::has_room)
    }

    /// Asked again right before the start: hashing a large model takes long
    /// enough for the selected device, access or available memory to change.
    pub fn has_room(&self) -> bool {
        self.reachable() && self.has_room_in(Path::new(SYSFS))
    }

    fn has_room_in(&self, sysfs: &Path) -> bool {
        Self::find_in(sysfs).is_some_and(|card| card.product == self.product && card.minor == self.minor)
            && self.budget_in(sysfs).is_some_and(|free| self.needed <= free)
    }

    /// Memory a run may use now: the free part minus a reserve for the
    /// screen and other programs. As `vram_budget` in `catalog.py`.
    fn budget_in(&self, sysfs: &Path) -> Option<u64> {
        let device = sysfs.join(format!("renderD{}", self.minor)).join("device");
        let (total, used) = (number(&device, "mem_info_vram_total")?, number(&device, "mem_info_vram_used")?);
        let reserve = (2 * GIB).max((u128::from(total) * 15).div_ceil(100) as u64);
        Some(total.checked_sub(used)?.saturating_sub(reserve))
    }

    #[cfg(test)]
    pub(crate) fn fixture() -> Self {
        Self { product: 0x3333, minor: 130, needed: 0 }
    }

    #[cfg(test)]
    pub(crate) fn fixture_for(needed: u64) -> Self {
        Self { needed, ..Self::fixture() }
    }

    pub(crate) fn product(&self) -> u16 {
        self.product
    }

    /// Whether a mapped file is this card's own node, still owned by the
    /// system and closed to everyone outside its group.
    pub(crate) fn is_node(&self, stat: &rustix::fs::Stat) -> bool {
        FileType::from_raw_mode(stat.st_mode) == FileType::CharacterDevice
            && stat.st_rdev == makedev(DRM_MAJOR, self.minor) && stat.st_uid == 0 && stat.st_mode & 0o002 == 0
    }

    /// Whether this user can reach the card at all.
    fn reachable(&self) -> bool {
        let node = format!("/dev/dri/renderD{}", self.minor);
        stat(node.as_str()).is_ok_and(|stat| self.is_node(&stat))
            && rustix::fs::access(node.as_str(), rustix::fs::Access::READ_OK | rustix::fs::Access::WRITE_OK).is_ok()
    }
}

#[cfg(target_os = "linux")]
fn read(device: &Path, name: &str) -> Option<String> {
    std::fs::read_to_string(device.join(name)).ok().map(|text| text.trim().to_owned())
}

#[cfg(target_os = "linux")]
fn number(device: &Path, name: &str) -> Option<u64> {
    read(device, name)?.parse().ok()
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    struct Sysfs(std::path::PathBuf);
    impl Sysfs {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("autoference-card-{name}-{}", std::process::id()));
            std::fs::create_dir(&path).unwrap();
            Self(path)
        }
        fn card(&self, minor: u32, driver: &str, product: &str, total: u64, used: u64) {
            let device = self.0.join(format!("renderD{minor}/device"));
            std::fs::create_dir_all(&device).unwrap();
            std::os::unix::fs::symlink(format!("/drivers/{driver}"), device.join("driver")).unwrap();
            for (name, value) in [("device", product.to_owned()), ("mem_info_vram_total", total.to_string()), ("mem_info_vram_used", used.to_string())] {
                std::fs::write(device.join(name), value + "\n").unwrap();
            }
        }
    }
    impl Drop for Sysfs {
        fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
    }

    #[test]
    fn the_card_with_the_most_memory_is_chosen_and_twins_are_refused() {
        let sysfs = Sysfs::new("choice");
        assert_eq!(GraphicsCard::find_in(&sysfs.0), None);
        sysfs.card(128, "other", "0x1111", 64 * GIB, 0);
        assert_eq!(GraphicsCard::find_in(&sysfs.0), None);
        sysfs.card(129, "amdgpu", "0x2222", 2 * GIB, GIB);
        sysfs.card(130, "amdgpu", "0x3333", 16 * GIB, GIB);
        let card = GraphicsCard { product: 0x3333, minor: 130, needed: 0 };
        assert_eq!(GraphicsCard::find_in(&sysfs.0), Some(card));
        // 15 % of 16 GiB is more than 2 GiB.
        assert_eq!(card.budget_in(&sysfs.0), Some(15 * GIB - (16 * GIB * 15).div_ceil(100)));
        // The small part that graphics in a processor usually reserve leaves nothing.
        assert_eq!(GraphicsCard { product: 0x2222, minor: 129, needed: 0 }.budget_in(&sysfs.0), Some(0));
        // As much memory, another product: always the same choice.
        sysfs.card(132, "amdgpu", "0x3332", 16 * GIB, GIB);
        assert_eq!(GraphicsCard::find_in(&sysfs.0), Some(card));
        sysfs.card(131, "amdgpu", "0x3333", 16 * GIB, GIB);
        assert_eq!(GraphicsCard::find_in(&sysfs.0), None);
    }

    #[test]
    fn recheck_requires_the_same_unambiguous_card_and_current_budget() {
        let sysfs = Sysfs::new("recheck");
        sysfs.card(128, "amdgpu", "0x1111", 8 * GIB, GIB);
        let card = GraphicsCard { needed: 5 * GIB, ..GraphicsCard::find_in(&sysfs.0).unwrap() };
        let device = sysfs.0.join("renderD128/device");
        assert!(card.has_room_in(&sysfs.0));
        std::fs::write(device.join("mem_info_vram_used"), (GIB + 1).to_string()).unwrap();
        assert!(!card.has_room_in(&sysfs.0));
        std::fs::write(device.join("mem_info_vram_used"), "0").unwrap();
        std::fs::write(device.join("device"), "0x2222").unwrap();
        assert!(!card.has_room_in(&sysfs.0));
        std::fs::write(device.join("device"), "0x1111").unwrap();
        assert!(card.has_room_in(&sysfs.0));
        sysfs.card(129, "amdgpu", "0x1111", 8 * GIB, 0);
        assert!(!card.has_room_in(&sysfs.0));
        std::fs::write(device.join("device"), "0x0001").unwrap();
        assert!(!card.has_room_in(&sysfs.0));
    }

    #[test]
    fn only_the_node_of_the_card_counts() {
        let null = stat("/dev/null").unwrap();
        assert!(!GraphicsCard { product: 1, minor: 128, needed: 0 }.is_node(&null));
        let mut node = null;
        node.st_rdev = makedev(DRM_MAJOR, 128);
        node.st_mode = node.st_mode & !0o777 | 0o660;
        node.st_uid = 0;
        assert!(GraphicsCard { product: 1, minor: 128, needed: 0 }.is_node(&node));
        assert!(!GraphicsCard { product: 1, minor: 129, needed: 0 }.is_node(&node));
        node.st_mode |= 0o002;
        assert!(!GraphicsCard { product: 1, minor: 128, needed: 0 }.is_node(&node));
        node.st_mode &= !0o002;
        node.st_uid = 1000;
        assert!(!GraphicsCard { product: 1, minor: 128, needed: 0 }.is_node(&node));
    }
}
