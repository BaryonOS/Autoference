//! The file window and the question window of Windows. A window needs a person,
//! so the tests open only the question window and press its button themselves.
use std::ffi::OsString;
use std::mem::size_of;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::time::Instant;
use windows_sys::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows_sys::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows_sys::Win32::UI::Controls::Dialogs::{
    CommDlgExtendedError, GetOpenFileNameW, OFN_DONTADDTORECENT, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY,
    OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DialogBoxIndirectParamW, EndDialog, GetDlgItem, GetWindowLongPtrW, SendMessageW, SetTimer, SetWindowLongPtrW, BS_DEFPUSHBUTTON, BS_PUSHBUTTON,
    DS_CENTER, DS_MODALFRAME, DS_SETFONT, GWLP_USERDATA, IDCANCEL, IDOK, LBN_DBLCLK, LBS_NOINTEGRALHEIGHT, LBS_NOTIFY,
    LB_ADDSTRING, LB_GETCURSEL, LB_SETCURSEL, WM_COMMAND, WM_INITDIALOG,
    WM_NEXTDLGCTL, WM_TIMER, WS_BORDER, WS_CAPTION, WS_CHILD, WS_POPUP, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
};

fn wide(text: &str) -> Vec<u16> {
    // An inner end mark would shift every field after it in the window's description.
    text.encode_utf16().filter(|unit| *unit != 0).chain([0]).collect()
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

/// The answer to a question window.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Answer {
    Cancelled,
    Other,
    /// Continue, with the number of the chosen row; 0 when there is no list.
    Accepted(usize),
}

/// What a question window shows. A missing label leaves that button out.
pub struct Question<'a> {
    pub title: &'a str,
    pub message: &'a str,
    pub rows: &'a [String],
    pub accept: Option<&'a str>,
    pub other: Option<&'a str>,
    pub cancel: &'a str,
}

const OTHER: u16 = 100;
const LIST: u16 = 101;
const NO_PREFIX: u32 = 0x80;

/// The window in the form that Windows reads: sizes in dialog units, every
/// control on a four-byte boundary.
fn template(question: &Question) -> Vec<u32> {
    let buttons: Vec<(&str, u16)> = [(question.accept, IDOK as u16), (question.other, OTHER), (Some(question.cancel), IDCANCEL as u16)]
        .into_iter().filter_map(|(label, id)| label.map(|label| (label, id))).collect();
    let wide_of = |label: &str| (label.chars().count() as i16).min(60) * 5 + 16;
    let row: i16 = buttons.iter().map(|(label, _)| wide_of(label) + 6).sum::<i16>() + 8;
    let width = row.max(300);
    // Room for long lines that wrap; a letter is at most about six units wide.
    let per_line = usize::from(width as u16 - 16) / 5;
    let lines: usize = question.message.lines().map(|line| line.chars().count() / per_line + 1).sum();
    let text = lines.min(40) as i16 * 9 + 2;
    let list = if question.rows.is_empty() { 0 } else { 84 };
    let height = 8 + text + 6 + list + 8 + 15 + 8;
    let mut words: Vec<u16> = Vec::new();
    let long = |words: &mut Vec<u16>, value: u32| words.extend([value as u16, (value >> 16) as u16]);
    long(&mut words, WS_POPUP | WS_CAPTION | WS_SYSMENU | (DS_MODALFRAME | DS_CENTER | DS_SETFONT) as u32);
    long(&mut words, 0);
    words.push(buttons.len() as u16 + 1 + u16::from(list > 0));
    words.extend([0, 0, width as u16, height as u16, 0, 0]);
    words.extend(wide(question.title));
    // The font and size of the windows of Windows itself.
    words.push(9);
    words.extend(wide("Segoe UI"));
    let mut control = |style: u32, place: [i16; 4], id: u16, class: u16, label: &str| {
        if words.len() % 2 == 1 { words.push(0); }
        long(&mut words, WS_CHILD | WS_VISIBLE | style);
        long(&mut words, 0);
        words.extend(place.map(|value| value as u16));
        words.extend([id, 0xffff, class]);
        words.extend(wide(label));
        words.push(0);
    };
    control(NO_PREFIX, [8, 8, width - 16, text], u16::MAX, 0x82, question.message);
    if list > 0 {
        let style = WS_BORDER | WS_VSCROLL | WS_TABSTOP | (LBS_NOTIFY | LBS_NOINTEGRALHEIGHT) as u32;
        control(style, [8, 14 + text, width - 16, list], LIST, 0x83, "");
    }
    let mut left = width - row + 8;
    for (label, id) in buttons {
        // Without a list the standard button is Cancel; a row is safe to accept.
        let standard = id == if list > 0 && question.accept.is_some() { IDOK as u16 } else { IDCANCEL as u16 };
        let style = WS_TABSTOP | if standard { BS_DEFPUSHBUTTON } else { BS_PUSHBUTTON } as u32;
        control(style, [left, height - 23, wide_of(label), 15], id, 0x80, label);
        left += wide_of(label) + 6;
    }
    if words.len() % 2 == 1 { words.push(0); }
    words.as_chunks::<2>().0.iter().map(|pair| u32::from(pair[0]) | u32::from(pair[1]) << 16).collect()
}

/// What `answer` needs from its caller; it outlives the window.
struct First<'a> {
    rows: Vec<Vec<u16>>,
    limit: Option<u32>,
    work: Option<&'a Working>,
}

/// Work that runs while its window is open.
pub struct Working {
    stop: AtomicBool,
    done: AtomicBool,
    window: AtomicIsize,
}

impl Working {
    /// Becomes true when the person presses Cancel.
    pub fn stop(&self) -> &AtomicBool {
        &self.stop
    }
    /// The owner for a question that the work asks. `owner` as long as there is no window.
    pub fn owner(&self, owner: isize) -> isize {
        match self.window.load(Ordering::Acquire) { 0 => owner, window => window }
    }
}

/// Run `job` on another thread behind a window with only a Cancel button. The
/// window closes when the job ends. Cancel, or a window that cannot open, asks
/// the job to stop. Returns its result and whether it was asked to stop, which
/// can be after its last step. Blocks.
pub fn work<T: Send>(owner: isize, title: &str, cancel: &str, job: impl FnOnce(&Working) -> T + Send) -> (T, bool) {
    let working = Working { stop: AtomicBool::new(false), done: AtomicBool::new(false), window: AtomicIsize::new(0) };
    struct Done<'a>(&'a AtomicBool);
    impl Drop for Done<'_> {
        fn drop(&mut self) { self.0.store(true, Ordering::Release); }
    }
    std::thread::scope(|threads| {
        let job = threads.spawn(|| {
            // Also after a panic, because the window waits for it.
            let _done = Done(&working.done);
            job(&working)
        });
        let question = Question { title, message: title, rows: &[], accept: None, other: None, cancel };
        if show(owner, &question, None, Some(&working)) != Answer::Other { working.stop.store(true, Ordering::Release); }
        let result = job.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic));
        (result, working.stop.load(Ordering::Acquire))
    })
}

unsafe extern "system" fn answer(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> isize {
    // SAFETY: Windows calls this with the handle of the window made below; `l`
    // of the first message is the row list and the time limit, which outlive the window.
    unsafe {
        match message {
            WM_INITDIALOG => {
                let First { rows, limit, work } = &*(l as *const First);
                SetWindowLongPtrW(window, GWLP_USERDATA, work.map_or(null(), |work| &raw const *work) as isize);
                if let Some(work) = work { work.window.store(window as isize, Ordering::Release); }
                let list = GetDlgItem(window, LIST.into());
                for row in rows { SendMessageW(list, LB_ADDSTRING, 0, row.as_ptr() as LPARAM); }
                SendMessageW(list, LB_SETCURSEL, 0, 0);
                let first = if rows.is_empty() { GetDlgItem(window, IDCANCEL) } else { list };
                SendMessageW(window, WM_NEXTDLGCTL, first as WPARAM, 1);
                // Without its timer the window could stay open for ever.
                if limit.is_some_and(|limit| SetTimer(window, 1, limit, None) == 0) { EndDialog(window, 1); }
                0
            }
            WM_TIMER => {
                let work = GetWindowLongPtrW(window, GWLP_USERDATA) as *const Working;
                if work.is_null() { EndDialog(window, 1); }
                else if (*work).done.load(Ordering::Acquire) { EndDialog(window, 2); }
                1
            }
            WM_COMMAND => {
                let (id, event) = (w as u16, (w >> 16) as u32);
                let chosen = id == IDOK as u16 || (id == LIST && event == LBN_DBLCLK);
                if !chosen && id != OTHER && id != IDCANCEL as u16 { return 0; }
                // Before the window goes, so that the work never sees a closed window without a stop.
                let work = GetWindowLongPtrW(window, GWLP_USERDATA) as *const Working;
                if !work.is_null() { (*work).stop.store(true, Ordering::Release); }
                let row = SendMessageW(GetDlgItem(window, LIST.into()), LB_GETCURSEL, 0, 0).max(0);
                EndDialog(window, if chosen { row + 3 } else if id == OTHER { 2 } else { 1 });
                1
            }
            _ => 0,
        }
    }
}

/// Ask a question with its own buttons and, if there are rows, a list to choose
/// from. Closing the window is Cancel, and so is a window that cannot open. Blocks.
pub fn ask(owner: isize, question: &Question) -> Answer {
    ask_until(owner, question, None)
}

/// The same, but the window closes at `until`, and that is Cancel too.
pub fn ask_until(owner: isize, question: &Question, until: Option<Instant>) -> Answer {
    // A little later than the limit, so that it has passed when the window closes.
    let limit = until.map(|until| (until.saturating_duration_since(Instant::now()).as_millis() + 20).min(i32::MAX as u128) as u32);
    show(owner, question, limit, None)
}

fn show(owner: isize, question: &Question, limit: Option<u32>, work: Option<&Working>) -> Answer {
    let result = show_raw(owner, question, limit, work);
    match result {
        2 => Answer::Other,
        3.. => Answer::Accepted(result as usize - 3),
        _ => Answer::Cancelled,
    }
}

/// A close-only notice has no decision to make. A failed window must still
/// leave the caller able to report a problem through its normal status area.
pub fn notice(owner: isize, title: &str, message: &str, close: &str) -> bool {
    let question = Question { title, message, rows: &[], accept: None, other: None, cancel: close };
    show_raw(owner, &question, None, None) > 0
}

fn show_raw(owner: isize, question: &Question, limit: Option<u32>, work: Option<&Working>) -> isize {
    let template = template(question);
    let rows: Vec<Vec<u16>> = question.rows.iter().map(|row| wide(row)).collect();
    // With work, the timer looks ten times a second whether it is done.
    let first = First { rows, limit: work.map_or(limit, |_| Some(100)), work };
    // SAFETY: the template and `first` outlive the call; `answer` reads only `first`.
    unsafe {
        DialogBoxIndirectParamW(null_mut(), template.as_ptr().cast(), owner as HWND, Some(answer), &raw const first as LPARAM)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW, LB_GETCOUNT, WM_CLOSE};

    #[test]
    fn the_list_of_patterns_ends_twice() {
        let text = String::from_utf16(&filter("*.gguf")).unwrap();
        assert_eq!(text, "*.gguf\0*.gguf\0\0");
    }

    /// Open the window, choose `row` if there is one, and send `message`.
    fn with_window<T>(rows: &[String], message: u32, button: u16, row: usize, open: impl FnOnce(&str) -> T) -> T {
        let title = format!("Autoference question {} {message} {button} {row}", std::process::id());
        std::thread::scope(|threads| {
            threads.spawn(|| {
                let name = wide(&title);
                let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
                loop {
                    assert!(std::time::Instant::now() < until, "no window");
                    std::thread::sleep(std::time::Duration::from_millis(50));
                    // SAFETY: the name ends with zero; the messages carry only numbers.
                    unsafe {
                        let window = FindWindowW(null(), name.as_ptr());
                        if window.is_null() { continue; }
                        let list = GetDlgItem(window, LIST.into());
                        if rows.is_empty() {
                            // A wrong list ends the question, so that the test fails instead of waiting.
                            if !list.is_null() { PostMessageW(window, WM_CLOSE, 0, 0); return; }
                        } else if SendMessageW(list, LB_GETCOUNT, 0, 0) != rows.len() as isize { continue; }
                        else { SendMessageW(list, LB_SETCURSEL, row, 0); }
                        PostMessageW(window, message, button.into(), 0);
                        return;
                    }
                }
            });
            open(&title)
        })
    }

    fn sent(rows: &[String], message: u32, button: u16, row: usize, other: Option<&str>) -> Answer {
        with_window(rows, message, button, row, |title| {
            ask(0, &Question { title, message: "First line\nSecond & l\0ast", rows,
                accept: other.map(|_| "Go on"), other, cancel: "Cancel" })
        })
    }

    fn pressed(rows: &[String], button: u16, row: usize) -> Answer {
        sent(rows, WM_COMMAND, button, row, Some("Something else"))
    }

    #[test]
    fn a_window_stays_open_during_work_and_cancel_stops_it() {
        // The window closes by itself when the work is done.
        assert_eq!(work(0, "Work that ends", "Cancel", |working| {
            std::thread::sleep(std::time::Duration::from_millis(300));
            working.stop().load(Ordering::Acquire)
        }), (false, false));
        // The work ends at once, perhaps before there is a window.
        assert_eq!(work(0, "Short work", "Cancel", |_| 7), (7, false));
        let until = Instant::now() + std::time::Duration::from_secs(60);
        // The work asks a question of its own. It opens, because it stays until its limit.
        let short = std::time::Duration::from_millis(200);
        let (asked, stopped) = work(0, "Work that asks", "Cancel", |working| {
            while working.owner(0) == 0 { assert!(Instant::now() < until); std::thread::yield_now(); }
            let begin = Instant::now();
            let answer = ask_until(working.owner(0), &Question { title: "Asked", message: "", rows: &[], accept: Some("Go on"), other: None, cancel: "Cancel" }, Some(begin + short));
            (answer, begin.elapsed() >= short)
        });
        assert_eq!((asked, stopped), ((Answer::Cancelled, true), false));
        // Cancel after the last step of the work still counts.
        assert_eq!(work(0, "Late cancel", "Cancel", |working| {
            while working.owner(0) == 0 { assert!(Instant::now() < until); std::thread::yield_now(); }
            // SAFETY: the message carries only a number.
            unsafe { PostMessageW(working.owner(0) as HWND, WM_COMMAND, IDCANCEL as usize, 0); }
        }), ((), true));
        // Cancel reaches the work.
        assert!(work(0, "Work that is stopped", "Cancel", |working| {
            while working.owner(0) == 0 { assert!(Instant::now() < until); std::thread::yield_now(); }
            // SAFETY: the message carries only a number.
            unsafe { PostMessageW(working.owner(0) as HWND, WM_COMMAND, IDCANCEL as usize, 0); }
            while !working.stop().load(Ordering::Acquire) { assert!(Instant::now() < until); std::thread::yield_now(); }
        }).1);
        // Without a window nobody can cancel, so the work is asked to stop.
        assert!(work(1, "No owner", "Cancel", |working| {
            while !working.stop().load(Ordering::Acquire) { assert!(Instant::now() < until); std::thread::yield_now(); }
        }).1);
    }

    #[test]
    fn a_question_returns_the_pressed_button_and_the_chosen_row() {
        let rows: Vec<String> = (0..200).map(|n| format!("{n} · files: 1")).collect();
        assert_eq!(pressed(&rows, IDOK as u16, 150), Answer::Accepted(150));
        assert_eq!(pressed(&rows, OTHER, 1), Answer::Other);
        assert_eq!(pressed(&[], IDOK as u16, 0), Answer::Accepted(0));
        assert_eq!(pressed(&[], IDCANCEL as u16, 0), Answer::Cancelled);
        assert_eq!(sent(&[], WM_CLOSE, 0, 0, Some("Something else")), Answer::Cancelled);
        assert_eq!(sent(&[], WM_CLOSE, 0, 1, None), Answer::Cancelled);
        assert_eq!(sent(&[], WM_COMMAND, IDCANCEL as u16, 1, None), Answer::Cancelled);
        // Nobody answers: the window closes by itself.
        let soon = Instant::now() + std::time::Duration::from_millis(200);
        assert_eq!(ask_until(0, &Question { title: "Limit", message: "", rows: &[], accept: Some("Go on"), other: None, cancel: "Cancel" }, Some(soon)), Answer::Cancelled);
        assert!(Instant::now() >= soon);
        // A window without an owner that exists cannot open.
        assert!(!notice(1, "No owner", "Result", "Close"));
        assert!(with_window(&[], WM_CLOSE, 0, 2, |title| notice(0, title, "Result", "Close")));
        assert!(with_window(&[], WM_COMMAND, IDCANCEL as u16, 2, |title| notice(0, title, "Result", "Close")));
        assert_eq!(ask(1, &Question { title: "No owner", message: "", rows: &[], accept: Some("Go on"), other: None, cancel: "Cancel" }), Answer::Cancelled);
    }
}
