//! Picks up an app password that was just copied from Google's page.
//!
//! The clipboard is read only when the "Add Gmail" form asks for it, and nothing leaves
//! this file unless it looks exactly like an app password.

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

pub fn copied_app_password() -> Option<String> {
    app_password(&arboard::Clipboard::new().ok()?.get_text().ok()?)
}

/// Empties the clipboard if the password is still on it.
pub fn forget_app_password(password: &str) {
    if copied_app_password().as_deref() == Some(password) {
        let _ = arboard::Clipboard::new().and_then(|mut c| c.clear());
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
