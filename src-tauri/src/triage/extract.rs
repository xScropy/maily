//! Pulls the useful lines and facts out of an email. No text is invented:
//! every summary is made of sentences that are in the message.

use crate::model::Fact;
use regex::Regex;
use std::collections::HashSet;
use std::sync::LazyLock;

macro_rules! re {
    ($name:ident, $pat:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($pat).expect("valid pattern"));
    };
}

re!(DROP_BLOCKS, r"(?is)<(style|script|head|title)\b[^>]*>.*?</(style|script|head|title)\s*>|<!--.*?-->");
re!(QUOTE_BLOCKS, r#"(?is)<blockquote\b.*|<div[^>]+(class="gmail_quote|id="appendonsend|id="divRplyFwdMsg).*"#);
re!(BREAKS, r"(?i)<(br|/p|/div|/tr|/li|/h[1-6]|/table|hr)\b[^>]*>");
re!(CELLS, r"(?i)</t[dh]\s*>");
re!(TAGS, r"(?s)<[^>]*>");
re!(SPACES, r"[ \t\u{a0}\u{200b}\u{200c}\u{200d}\u{feff}\u{34f}\u{ad}]+");
re!(URLS, r"(?i)\bhttps?://\S+|\[\s*https?:[^\]]*\]");

re!(QUOTE_START, r"(?im)^\s*(on .{5,200}wrote:|-{2,}\s*original message\s*-{2,}|-{2,}\s*forwarded message\s*-{2,}|_{10,}|from:\s.+|(في|بتاريخ) .{5,200}(كتب|كتبت).{0,80}:?)\s*$");
re!(SIGNATURE, r"(?im)^\s*(--|—)\s*$|^\s*(sent from my \w+|get outlook for \w+|أرسلت من .{3,30})\.?\s*$");
re!(SIGN_OFF, r"(?im)^\s*(best|best regards|kind regards|warm regards|regards|thanks|many thanks|thank you|cheers|sincerely|مع التحية|تحياتي|شكرا|شكرًا)\s*[,،.!]?\s*$");
re!(GREETING, r"(?i)^\s*(hi|hello|hey|dear|good (morning|afternoon|evening)|مرحبا|مرحبًا|أهلا|السلام عليكم|عزيزي|عزيزتي)\b[^.!?؟]{0,40}[,،!:]?\s*$");
re!(BOILERPLATE, r"(?i)unsubscribe|view (this|it|in) .{0,20}(browser|online)|privacy policy|all rights reserved|©|do not reply|don't reply|no-?reply|manage (your )?preferences|you('re| are) receiving this|terms (of|and)|إلغاء الاشتراك|عرض في المتصفح|جميع الحقوق محفوظة");

re!(AMOUNT, r"(?i)(?:[$€£₺₹]\s?\d(?:[\d,]*\d)?(?:\.\d{1,2})?|\b(?:usd|eur|gbp|egp|sar|aed)\s?\d(?:[\d,]*\d)?(?:\.\d{1,2})?|\b\d(?:[\d,]*\d)?(?:\.\d{1,2})?\s?(?:usd|eur|gbp|egp|sar|aed)\b|\d(?:[\d,]*\d)?(?:\.\d{1,2})?\s?(?:جنيه|ريال|درهم|دولار|يورو))");
re!(DATE, r"(?i)\b(?:(?:mon|tues|wednes|thurs|fri|satur|sun)day(?:,? (?:at )?\d{1,2}(?::\d{2})?\s?(?:am|pm)?)?|(?:tomorrow|tonight|today)(?: at \d{1,2}(?::\d{2})?\s?(?:am|pm)?)?|(?:jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)[a-z]{0,6}\.? \d{1,2}(?:st|nd|rd|th)?(?:,? \d{4})?|\d{1,2}(?:st|nd|rd|th)? (?:jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)[a-z]{0,6}(?: \d{4})?|\d{4}-\d{2}-\d{2}|\d{1,2}/\d{1,2}/\d{2,4})\b|(?:يوم )?(?:الأحد|الاثنين|الإثنين|الثلاثاء|الأربعاء|الخميس|الجمعة|السبت)|غدا|غدًا|\d{1,2} (?:يناير|فبراير|مارس|أبريل|مايو|يونيو|يوليو|أغسطس|سبتمبر|أكتوبر|نوفمبر|ديسمبر)");
re!(CODE_WORDS, r"(?i)(verification|security|sign-?in|log-?in|one-?time|confirmation|authentication|access) (code|pass(code|word)|pin)|\botp\b|رمز (التحقق|الدخول|الأمان|التأكيد)|كود (التحقق|التفعيل)");
re!(CODE, r"\b(?:\d{3}[ -]\d{3}|\d{4,8})\b");
re!(ASK, r"(?i)\b(please (send|review|confirm|reply|let|sign|share|check|approve|complete|submit|pay|update|call|provide|read|join|respond)|could you|can you|would you|do you|are you able|let me know|need you to|waiting (for|on) your|your (approval|feedback|answer|reply|signature))\b|(من فضلك|يرجى|برجاء|رجاء|هل يمكنك|ممكن|في انتظار ردك|أحتاج منك)");
re!(DEADLINE, r"(?i)\b(deadline|due (by|on|date|today|tomorrow)|is due|by (end of day|eod|tomorrow|tonight|monday|tuesday|wednesday|thursday|friday|saturday|sunday)|before (monday|tuesday|wednesday|thursday|friday|tomorrow)|expires? (on|in|today|tomorrow)|urgent|asap|final notice|overdue)\b|(آخر موعد|الموعد النهائي|قبل نهاية|عاجل|مستعجل|ينتهي في)");
re!(MEET_LINK, r"(?i)\bhttps://meet\.google\.com/[a-z]{3}-[a-z]{4}-[a-z]{3}\b");

/// Readable text for a message, from its plain part if there is one.
pub fn plain_text(html: &str, text: &str) -> String {
    if !text.trim().is_empty() {
        return tidy(text);
    }
    tidy(&html_to_text(html))
}

/// Like [`plain_text`] but without quoted replies and signatures.
pub fn fresh_text(html: &str, text: &str) -> String {
    let raw = if text.trim().is_empty() {
        let without = DROP_BLOCKS.replace_all(html, " ");
        let cut = QUOTE_BLOCKS.replace(&without, " ");
        // A forward can be all quote; then the quote is the message.
        let own = html_to_text(&cut);
        if own.trim().chars().count() < 20 { html_to_text(html) } else { own }
    } else {
        text.to_string()
    };
    let body = tidy(&raw);
    let mut end = body.len();
    for pattern in [&*QUOTE_START, &*SIGNATURE, &*SIGN_OFF] {
        if let Some(m) = pattern.find(&body) {
            // Something above the cut has to remain.
            if body[..m.start()].trim().chars().count() >= 12 {
                end = end.min(m.start());
            }
        }
    }
    body[..end]
        .lines()
        .filter(|l| !l.trim_start().starts_with('>'))
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
}

fn html_to_text(html: &str) -> String {
    let s = DROP_BLOCKS.replace_all(html, " ");
    let s = s.replace(['\r', '\n'], " ");
    let s = BREAKS.replace_all(&s, "\n");
    let s = CELLS.replace_all(&s, " ");
    let s = TAGS.replace_all(&s, "");
    html_escape::decode_html_entities(&s).into_owned()
}

fn tidy(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut blank = 0;
    for line in s.lines() {
        let line = SPACES.replace_all(line, " ");
        let line = line.trim();
        if line.is_empty() {
            blank += 1;
            if blank > 1 {
                continue;
            }
        } else {
            blank = 0;
        }
        out.push_str(line);
        out.push('\n');
    }
    out.trim().to_string()
}

fn sentences(text: &str) -> Vec<String> {
    let mut out = vec![];
    for line in text.lines() {
        let line = URLS.replace_all(line, "");
        let mut current = String::new();
        let chars: Vec<char> = line.chars().collect();
        for (i, &c) in chars.iter().enumerate() {
            current.push(c);
            let ends = matches!(c, '.' | '!' | '?' | '؟')
                && chars.get(i + 1).is_none_or(|n| n.is_whitespace());
            // "Dr. Mona" and "e.g. this" are not sentence ends.
            let abbreviation = c == '.'
                && current.trim_end_matches('.').split_whitespace().last().is_some_and(|w| {
                    matches!(w.to_lowercase().as_str(), "dr" | "mr" | "mrs" | "ms" | "eng" | "prof" | "e.g" | "i.e" | "no" | "vs")
                });
            if ends && !abbreviation {
                out.push(std::mem::take(&mut current));
            }
        }
        out.push(current);
    }
    out.into_iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
}

fn words(s: &str) -> HashSet<String> {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() > 3)
        .map(str::to_lowercase)
        .collect()
}

/// The one or two sentences that carry the message, in their original order.
pub fn summary(subject: &str, fresh: &str) -> String {
    let subject_words = words(subject);
    let all = sentences(fresh);
    let mut scored: Vec<(usize, f32, &String)> = all
        .iter()
        .enumerate()
        .take(60)
        .filter(|(_, s)| {
            let n = s.chars().count();
            (18..=400).contains(&n) && !GREETING.is_match(s) && !BOILERPLATE.is_match(s)
        })
        .map(|(i, s)| {
            let n = s.chars().count();
            let mut score = 1.6 / (1.0 + i as f32 * 0.35);
            if ASK.is_match(s) || s.contains(['?', '؟']) {
                score += 1.1;
            }
            if DEADLINE.is_match(s) {
                score += 1.0;
            }
            if DATE.is_match(s) {
                score += 0.5;
            }
            if AMOUNT.is_match(s) {
                score += 0.5;
            }
            if (40..=180).contains(&n) {
                score += 0.4;
            }
            score += (words(s).intersection(&subject_words).count() as f32 * 0.2).min(0.6);
            (i, score, s)
        })
        .collect();
    scored.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut picked: Vec<_> = scored.into_iter().take(2).collect();
    if picked.len() == 2 && picked[0].2.chars().count() + picked[1].2.chars().count() > 240 {
        picked.pop();
    }
    picked.sort_by_key(|p| p.0);
    // A heading has no full stop of its own; without one it would run into the next sentence.
    let joined = picked
        .iter()
        .map(|p| if p.2.ends_with(|c: char| c.is_alphanumeric()) { format!("{}.", p.2) } else { p.2.clone() })
        .collect::<Vec<_>>()
        .join(" ");
    clip(&joined, 240)
}

/// Shortens at a word boundary.
pub fn clip(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let cut: String = s.chars().take(max).collect();
    let end = cut.rfind(' ').unwrap_or(cut.len());
    format!("{}…", cut[..end].trim_end_matches([',', '.', ' ', '،']))
}

pub fn facts(subject: &str, fresh: &str, bulk: bool) -> Vec<Fact> {
    let body: String = fresh.chars().take(6000).collect();
    let all = format!("{subject}\n{body}");
    let mut out = vec![];
    let mut add = |kind: &str, text: String| {
        if !out.iter().any(|f: &Fact| f.text.eq_ignore_ascii_case(&text)) {
            out.push(Fact { kind: kind.into(), text });
        }
    };
    if let Some(code) = sign_in_code(&all) {
        add("code", code);
    }
    if let Some(m) = MEET_LINK.find(&all) {
        add("meet", m.as_str().to_string());
    }
    if !bulk {
        if let Some(s) = sentences(&body).into_iter().find(|s| ASK.is_match(s) && s.chars().count() > 12) {
            add("ask", clip(&s, 110));
        }
    }
    for m in DATE.find_iter(&all).take(2) {
        add("date", m.as_str().trim().to_string());
    }
    for m in AMOUNT.find_iter(&all).take(2) {
        add("amount", m.as_str().trim().to_string());
    }
    out
}

/// A one-time code, only when the text around it says that is what it is.
pub fn sign_in_code(text: &str) -> Option<String> {
    let word = CODE_WORDS.find(text)?;
    let tail = &text[word.start()..];
    let near: String = tail.chars().take(260).collect();
    if let Some(m) = CODE.find(&near) {
        return Some(m.as_str().to_string());
    }
    // "123456 is your verification code"
    let head: String = {
        let chars: Vec<char> = text[..word.start()].chars().collect();
        chars[chars.len().saturating_sub(60)..].iter().collect()
    };
    CODE.find_iter(&head).last().map(|m| m.as_str().to_string())
}

pub fn has_ask(text: &str) -> bool {
    ASK.is_match(text)
}

pub fn has_deadline(text: &str) -> bool {
    DEADLINE.is_match(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drops_quotes_and_signature() {
        let t = fresh_text("", "Hi Sam,\n\nThe draft is ready for you.\n\nBest,\nLena\n\nOn Mon, Jan 5, 2026 at 9:00 AM Sam <s@x.com> wrote:\n> Is it ready?");
        assert!(t.contains("The draft is ready"));
        assert!(!t.contains("Lena") && !t.contains("Is it ready"));
    }

    #[test]
    fn reads_html_without_styles() {
        let t = plain_text("<head><style>p{color:red}</style></head><p>Hello&nbsp;there</p><p>Two &amp; three</p>", "");
        assert_eq!(t, "Hello there\nTwo & three");
    }

    #[test]
    fn html_quote_is_removed_but_a_pure_forward_is_kept() {
        let reply = fresh_text(r#"<div>Yes, Thursday works for me.</div><div class="gmail_quote">Old words</div>"#, "");
        assert_eq!(reply, "Yes, Thursday works for me.");
        let forward = fresh_text(r#"<div class="gmail_quote">The whole message lives here.</div>"#, "");
        assert!(forward.contains("whole message"));
    }

    #[test]
    fn summary_only_uses_sentences_from_the_message() {
        let body = "Hi Sam,\nThe weather was lovely. Could you review the contract by Thursday? I also fixed the footer.";
        let s = summary("Contract review", body);
        assert!(s.contains("Could you review the contract by Thursday?"), "{s}");
        assert!(!s.contains("Hi Sam"));
    }

    #[test]
    fn finds_codes_but_not_promo_numbers() {
        assert_eq!(sign_in_code("Your verification code is 482913."), Some("482913".into()));
        assert_eq!(sign_in_code("482913 is your sign-in code"), Some("482913".into()));
        assert_eq!(sign_in_code("رمز التحقق الخاص بك هو 5521"), Some("5521".into()));
        assert_eq!(sign_in_code("Use code 20260 for 50% off"), None);
    }

    #[test]
    fn finds_facts_in_both_languages() {
        let f = facts("Invoice", "Please pay $1,250.00 by March 3.", false);
        assert!(f.iter().any(|f| f.kind == "amount" && f.text == "$1,250.00"));
        assert!(f.iter().any(|f| f.kind == "date" && f.text == "March 3"));
        assert!(f.iter().any(|f| f.kind == "ask"));
        let comma = facts("", "The total is $48,200, down from the first draft.", false);
        assert!(comma.iter().any(|f| f.text == "$48,200"));
        let ar = facts("فاتورة", "يرجى دفع 500 جنيه قبل يوم الخميس", false);
        assert!(ar.iter().any(|f| f.kind == "amount") && ar.iter().any(|f| f.kind == "date") && ar.iter().any(|f| f.kind == "ask"));
    }

    #[test]
    fn clip_is_safe_with_arabic() {
        let s = "كلمة ".repeat(100);
        assert!(clip(&s, 50).chars().count() <= 51);
    }
}
