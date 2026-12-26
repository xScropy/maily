//! Picks up an app password that was just copied from Google's page.
//!
//! The clipboard is read only when the "Add Gmail" form asks for it, and nothing leaves
//! this file unless it looks exactly like an app password.

use windows::Win32::Foundation::HGLOBAL;
use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard};
use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};

const UNICODE_TEXT: u32 = 13;

/// Sixteen lower-case letters, written together or in Google's groups of four.
fn app_password(text: &str) -> Option<String> {
    if text.len() > 60 {
        return None;
    }
    let groups: Vec<&str> = text.split_whitespace().collect();
    let shape = matches!(groups.as_slice(), [one] if one.len() == 16) || (groups.len() == 4 && groups.iter().all(|g| g.len() == 4));
    let joined = groups.concat();
    (shape && joined.bytes().all(|b| b.is_ascii_lowercase())).then_some(joined)
}

fn text() -> Option<String> {
    // SAFETY: the clipboard is closed on every path, the memory is only read while it is locked,
    // and the length comes from Windows, not from the data.
    unsafe {
        OpenClipboard(None).ok()?;
        let read = || {
            let handle = HGLOBAL(GetClipboardData(UNICODE_TEXT).ok()?.0);
            let units = GlobalSize(handle) / 2;
            let start = GlobalLock(handle) as *const u16;
            if start.is_null() {
                return None;
            }
            let all = std::slice::from_raw_parts(start, units.min(200));
            let end = all.iter().position(|c| *c == 0).unwrap_or(all.len());
            let out = String::from_utf16_lossy(&all[..end]);
            let _ = GlobalUnlock(handle);
            Some(out)
        };
        let out = read();
        let _ = CloseClipboard();
        out
    }
}

pub fn copied_app_password() -> Option<String> {
    app_password(&text()?)
}

/// Empties the clipboard if the password is still on it.
pub fn forget_app_password(password: &str) {
    if copied_app_password().as_deref() != Some(password) {
        return;
    }
    // SAFETY: opened and closed as a pair; no pointers are involved.
    unsafe {
        if OpenClipboard(None).is_ok() {
            let _ = EmptyClipboard();
            let _ = CloseClipboard();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::app_password;

    #[test]
    fn takes_app_passwords_and_nothing_else() {
        for good in ["abcd efgh ijkl mnop", "abcd\u{a0}efgh\u{a0}ijkl\u{a0}mnop", "abcdefghijklmnop", " abcd efgh ijkl mnop\r\n"] {
            assert_eq!(app_password(good).as_deref(), Some("abcdefghijklmnop"), "{good:?}");
        }
        for bad in ["", "MyRealPassw0rd!!", "abcd efgh ijkl", "this that then when what", "ABCD EFGH IJKL MNOP", "ab cdefgh ijkl mnop", "abcdefghijklmno1", "https://a.test/x"] {
            assert_eq!(app_password(bad), None, "{bad:?}");
        }
    }
}
