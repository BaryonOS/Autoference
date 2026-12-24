//! The libraries a 64-bit Windows program names in its own file.
use super::{trust::ClosureError, RuntimeError};

/// More than any real program; bounds what a crafted file can make us keep.
const MAX_NAMES: usize = 1024;

/// The names in the import and delay-import tables of an x64 PE image. Every
/// offset is bounds-checked; anything else refuses, and so does a name that
/// could point outside the program's folder.
pub(super) fn needed(image: &[u8]) -> Result<Vec<String>, RuntimeError> {
    let bad = || RuntimeError::Closure(ClosureError::NotElf);
    let read = |offset: usize, len: usize| image.get(offset..offset.checked_add(len)?);
    let u16_at = |offset: usize| read(offset, 2).map(|b| usize::from(u16::from_le_bytes([b[0], b[1]])));
    let u32_at = |offset: usize| read(offset, 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    let tables = || {
        let header = u32_at(0x3c)?;
        let optional = header.checked_add(24)?;
        let x64 = read(0, 2)? == b"MZ" && read(header, 4)? == b"PE\0\0"
            && u16_at(header + 4)? == 0x8664 && u16_at(optional)? == 0x20b;
        // (address in memory, size in the file, offset in the file) of each section.
        let sections = optional.checked_add(u16_at(header + 20)?)?;
        let sections = (0..u16_at(header + 6)?).map(|i| {
            let section = sections + i * 40;
            Some((u32_at(section + 12)?, u32_at(section + 16)?, u32_at(section + 20)?))
        }).collect::<Option<Vec<_>>>()?;
        let table = |index: usize| if index < u32_at(optional + 108)? { u32_at(optional + 112 + index * 8) } else { Some(0) };
        x64.then_some((sections, table(1)?, table(13)?))
    };
    let (sections, imports, delayed) = tables().ok_or_else(bad)?;
    let offset = |address: usize| sections.iter()
        .find(|(start, size, _)| (*start..start.saturating_add(*size)).contains(&address))
        .and_then(|(start, _, file)| file.checked_add(address - start));
    let mut names = Vec::new();
    // Each table is a list of fixed-size entries that ends at one without a name.
    for (table, size, field) in [(imports, 20, 12), (delayed, 32, 4)] {
        let mut entry = if table == 0 { continue } else { offset(table).ok_or_else(bad)? };
        loop {
            let name = u32_at(entry + field).ok_or_else(bad)?;
            if name == 0 { break; }
            let tail = offset(name).and_then(|start| image.get(start..)).ok_or_else(bad)?;
            // 260 is the longest name the Windows loader takes.
            let end = tail.iter().take(260).position(|&b| b == 0).ok_or_else(bad)?;
            let name = std::str::from_utf8(&tail[..end]).map_err(|_| bad())?;
            if name.contains(['/', '\\', ':']) { return Err(RuntimeError::Closure(ClosureError::LinkEscapes)); }
            names.push(name.to_owned());
            if names.len() > MAX_NAMES { return Err(bad()); }
            entry += size;
        }
    }
    Ok(names)
}

/// A small x64 image that names `imports`, and `delayed` for later loading.
#[cfg(test)]
pub(super) fn image(imports: &[&str], delayed: &[&str]) -> Vec<u8> {
    const START: usize = 0x200;
    const MEMORY: usize = 0x1000;
    let mut image = vec![0u8; START];
    let put = |image: &mut Vec<u8>, at: usize, value: usize, len: usize| image[at..at + len].copy_from_slice(&value.to_le_bytes()[..len]);
    image[..2].copy_from_slice(b"MZ");
    put(&mut image, 0x3c, 0x40, 4);
    image[0x40..0x44].copy_from_slice(b"PE\0\0");
    for (at, value, len) in [(0x44, 0x8664, 2), (0x46, 1, 2), (0x54, 240, 2), (0x58, 0x20b, 2), (0x58 + 108, 16, 4)] {
        put(&mut image, at, value, len);
    }
    for (index, names, size, field) in [(1, imports, 20, 12), (13, delayed, 32, 4)] {
        let table = image.len();
        put(&mut image, 0x58 + 112 + index * 8, table - START + MEMORY, 4);
        image.resize(table + (names.len() + 1) * size, 0);
        for (i, name) in names.iter().enumerate() {
            let at = image.len() - START + MEMORY;
            put(&mut image, table + i * size + field, at, 4);
            image.extend(name.bytes().chain([0]));
        }
    }
    let size = image.len() - START;
    for (field, value) in [(12, MEMORY), (16, size), (20, START)] {
        put(&mut image, 0x58 + 240 + field, value, 4);
    }
    image
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_tables_are_read_and_every_shorter_file_is_refused() {
        let whole = image(&["ggml.dll", "KERNEL32.dll"], &["late.dll"]);
        assert_eq!(needed(&whole).unwrap(), ["ggml.dll", "KERNEL32.dll", "late.dll"]);
        assert_eq!(needed(&image(&[], &[])).unwrap(), Vec::<String>::new());
        // The last bytes are the end of the last name.
        for end in 0..whole.len() {
            assert_eq!(needed(&whole[..end]), Err(RuntimeError::Closure(ClosureError::NotElf)), "{end}");
        }
    }

    #[test]
    fn other_machines_and_names_with_a_path_are_refused() {
        let mut arm = image(&[], &[]);
        arm[0x44..0x46].copy_from_slice(&0xaa64u16.to_le_bytes());
        assert!(needed(&arm).is_err());
        for name in ["..\\other.dll", "C:other.dll", "a/b.dll"] {
            assert_eq!(needed(&image(&[name], &[])), Err(RuntimeError::Closure(ClosureError::LinkEscapes)));
        }
        assert!(needed(&image(&["long.dll".repeat(40).as_str()], &[])).is_err());
    }

    #[test]
    fn altered_bytes_never_panic() {
        let whole = image(&["ggml.dll"], &["late.dll"]);
        for at in 0..whole.len() {
            for value in [0, 1, 0x7f, 0xff] {
                let mut altered = whole.clone();
                altered[at] = value;
                let _ = needed(&altered);
            }
        }
    }

    #[cfg(windows)]
    #[test]
    fn this_real_program_names_a_windows_library() {
        let names = needed(&std::fs::read(std::env::current_exe().unwrap()).unwrap()).unwrap();
        assert!(names.iter().any(|name| name.eq_ignore_ascii_case("kernel32.dll")), "{names:?}");
    }
}
