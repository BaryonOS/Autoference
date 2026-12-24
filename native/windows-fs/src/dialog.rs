//! The file window and the question window of Windows. A window needs a person,
//! so no test opens one: everything after the choice takes a path instead.
use std::ffi::OsString;
use std::mem::size_of;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::ptr::null;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows_sys::Win32::UI::Controls::Dialogs::{
    CommDlgExtendedError, GetOpenFileNameW, OFN_DONTADDTORECENT, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY,
    OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, IDOK, MB_DEFBUTTON2, MB_ICONQUESTION, MB_OKCANCEL};

fn wide(text: &str) -> Vec<u16> {
    // An inner end mark would cut the text short, never run past it.
    text.encode_utf16().chain([0]).collect()
}

/// The pattern as its own name, with the double end mark this list needs.
fn filter(pattern: &str) -> Vec<u16> {
    [wide(pattern), wide(pattern), vec![0]].concat()
}

/// Let the person choose one existing file, such as `*.gguf`. `Ok(None)` when
/// they close the window. `owner` is the window handle of the application;
/// the choice is not added to the recent files of Windows. Blocks.
pub fn pick_file(owner: isize, title: &str, pattern: &str) -> std::io::Result<Option<PathBuf>> {
    let (title, filter) = (wide(title), filter(pattern));
    // A thread of its own, because the file window needs one with this kind of COM.
    std::thread::scope(|threads| threads.spawn(|| {
        // SAFETY: reserved is null; a success is undone below on the same thread.
        let com = unsafe { CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) } >= 0;
        let mut path = vec![0u16; 32_768];
        let mut request = OPENFILENAMEW {
            lStructSize: size_of::<OPENFILENAMEW>() as u32,
            hwndOwner: owner as HWND,
            lpstrFilter: filter.as_ptr(),
            lpstrFile: path.as_mut_ptr(),
            nMaxFile: path.len() as u32,
            lpstrTitle: title.as_ptr(),
            Flags: OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_HIDEREADONLY | OFN_NOCHANGEDIR | OFN_DONTADDTORECENT,
            ..Default::default()
        };
        // SAFETY: every text ends with zero and outlives the call; the buffer has the stated length.
        let chosen = unsafe { GetOpenFileNameW(&mut request) } != 0;
        // SAFETY: only reads the last error of this thread.
        let failure = if chosen { 0 } else { unsafe { CommDlgExtendedError() } };
        // SAFETY: undoes the success above.
        if com { unsafe { CoUninitialize() } }
        if failure != 0 { return Err(std::io::ErrorKind::Other.into()); }
        let length = path.iter().position(|unit| *unit == 0).unwrap_or(0);
        Ok((chosen && length > 0).then(|| OsString::from_wide(&path[..length]).into()))
    }).join()).unwrap_or_else(|_| Err(std::io::ErrorKind::Other.into()))
}

/// Ask for a plain yes. Cancel is the standard button. Blocks.
pub fn confirm(owner: isize, title: &str, question: &str) -> bool {
    let (title, question) = (wide(title), wide(question));
    // SAFETY: both texts end with zero and outlive the call.
    unsafe { MessageBoxW(owner as HWND, question.as_ptr(), title.as_ptr(), MB_OKCANCEL | MB_DEFBUTTON2 | MB_ICONQUESTION) == IDOK }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_list_of_patterns_ends_twice() {
        let text = String::from_utf16(&super::filter("*.gguf")).unwrap();
        assert_eq!(text, "*.gguf\0*.gguf\0\0");
    }
}
