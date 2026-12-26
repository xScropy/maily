//! Shared reading of email headers.

use crate::model::{Person, Signals};
use std::collections::HashMap;

/// Splits an address header such as `"Doe, Jane" <jane@x.com>, bob@y.com`.
pub fn addresses(header: &str) -> Vec<Person> {
    let mut parts = vec![String::new()];
    let (mut quoted, mut angle, mut escaped) = (false, false, false);
    for c in header.chars() {
        let last = parts.last_mut().unwrap();
        if escaped {
            escaped = false;
            last.push(c);
            continue;
        }
        match c {
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            '<' if !quoted => {
                angle = true;
                last.push(c)
            }
            '>' if !quoted => {
                angle = false;
                last.push(c)
            }
            ',' | ';' if !quoted && !angle => parts.push(String::new()),
            _ => last.push(c),
        }
    }
    parts
        .iter()
        .filter_map(|p| {
            let p = p.trim();
            let person = match (p.rfind('<'), p.rfind('>')) {
                (Some(a), Some(b)) if a < b => Person { name: p[..a].trim().to_string(), email: p[a + 1..b].trim().to_string() },
                _ => Person { name: String::new(), email: p.to_string() },
            };
            (!person.email.is_empty()).then_some(person)
        })
        .collect()
}

/// Good enough to catch typing mistakes before a message leaves.
pub fn looks_like_email(s: &str) -> bool {
    let Some((user, host)) = s.rsplit_once('@') else { return false };
    !user.is_empty() && host.contains('.') && !host.starts_with('.') && !host.ends_with('.') && !s.contains(|c: char| c.is_whitespace() || c.is_control() || "<>,;\"".contains(c))
}

/// Header names in lower case. The first value wins, which for
/// Authentication-Results is the one added by your own mail service.
pub fn header_map<'a>(headers: impl Iterator<Item = (&'a str, &'a str)>) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for (k, v) in headers {
        map.entry(k.to_lowercase()).or_insert_with(|| v.to_string());
    }
    map
}

pub fn signals(h: &HashMap<String, String>, from_email: &str) -> Signals {
    let get = |k: &str| h.get(k).map(String::as_str).unwrap_or_default();
    let precedence = get("precedence").to_lowercase();
    let auto = get("auto-submitted").to_lowercase();
    let user = from_email.split('@').next().unwrap_or_default().to_lowercase();
    let auth = get("authentication-results").to_lowercase();
    let auth_pass = if auth.contains("dmarc=fail") || (auth.contains("spf=fail") && auth.contains("dkim=fail")) {
        Some(false)
    } else if auth.contains("dmarc=pass") {
        Some(true)
    } else {
        None
    };
    Signals {
        list_id: h.contains_key("list-id"),
        bulk: matches!(precedence.trim(), "bulk" | "list" | "junk"),
        automated: (!auto.is_empty() && auto != "no") || ["noreply", "no-reply", "donotreply", "do-not-reply", "notifications", "mailer-daemon"].iter().any(|n| user.contains(n)),
        auth_pass,
        category: String::new(),
        provider_important: false,
        unsubscribe: get("list-unsubscribe").to_string(),
        one_click: get("list-unsubscribe-post").to_lowercase().contains("one-click"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_address_lists() {
        let a = addresses(r#""Doe, Jane" <jane@x.com>, bob@y.com; منى <mona@z.com>"#);
        assert_eq!(a.len(), 3);
        assert_eq!(a[0], Person { name: "Doe, Jane".into(), email: "jane@x.com".into() });
        assert_eq!(a[1].email, "bob@y.com");
        assert_eq!(a[2].name, "منى");
        assert!(addresses("").is_empty());
    }

    #[test]
    fn spots_bad_addresses() {
        assert!(looks_like_email("a.b@example.co"));
        for bad in ["", "a", "a@b", "a b@c.com", "@c.com", "a@.com", "a@c.com\r\nBcc: x@y.com"] {
            assert!(!looks_like_email(bad), "{bad}");
        }
    }

    #[test]
    fn reads_signals() {
        let h = header_map([("List-Id", "<x>"), ("Authentication-Results", "mx; dmarc=fail"), ("Authentication-Results", "other; dmarc=pass")].into_iter());
        let s = signals(&h, "no-reply@shop.com");
        assert!(s.list_id && s.automated && s.auth_pass == Some(false));
    }
}
