//! Sorts mail into Important, Normal, Low and Suggested trash, on this computer only.

pub mod extract;
mod learn;

pub use learn::Learner;

use crate::model::{Group, Person, Signals};
use regex::Regex;
use std::sync::LazyLock;

static RECEIPT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(your (receipt|invoice|order|booking|ticket|reservation|payment|refund|bill|statement|boarding pass)|receipt (for|from)|invoice (#|no|number|for|from|\d)|order (confirmation|confirmed|#\s?\d)|booking (confirmation|confirmed)|payment (received|confirmation|successful|failed|due)|e-?ticket|has shipped|out for delivery)|فاتورة|إيصال|تأكيد (الطلب|الحجز|الدفع)|كشف حساب|تم الدفع").unwrap()
});
static SECURITY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(security alert|new (sign-?in|login|device)|unusual (activity|sign-?in)|suspicious (activity|sign-?in|login)|password (was )?(changed|reset)|reset your password|verify your (email|account|identity)|two-factor|2-step verification|account (locked|suspended|recovery))\b|تنبيه أمني|تسجيل دخول جديد|تغيير كلمة (المرور|السر)|نشاط غير معتاد").unwrap()
});

pub struct Input<'a> {
    pub me: &'a str,
    pub from: &'a Person,
    pub to: &'a [Person],
    pub cc: &'a [Person],
    pub subject: &'a str,
    /// Message text without quotes and signatures.
    pub text: &'a str,
    pub signals: &'a Signals,
    pub starred: bool,
}

/// What Maily knows about a sender from your own mail.
#[derive(Debug, Clone, Default)]
pub struct Sender {
    /// How many times you have written to them.
    pub written: i64,
    pub received: i64,
    pub opened: i64,
    /// The pile you last put them in yourself.
    pub preferred: Option<Group>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Verdict {
    pub group: Group,
    pub reason: String,
}

fn verdict(group: Group, reason: &str) -> Verdict {
    Verdict { group, reason: reason.into() }
}

/// Mail that must never be suggested for the trash.
pub fn is_protected(m: &Input, sender: &Sender) -> bool {
    let head = opening(m);
    m.starred
        || sender.written > 0
        || extract::sign_in_code(&head).is_some()
        || RECEIPT.is_match(&head)
        || SECURITY.is_match(&head)
}

fn opening(m: &Input) -> String {
    let start: String = m.text.chars().take(1200).collect();
    format!("{}\n{}", m.subject, start)
}

pub fn sort(m: &Input, sender: &Sender, learner: &Learner) -> Verdict {
    let head = opening(m);
    let protected = is_protected(m, sender);
    let spoofed = m.signals.auth_pass == Some(false);

    // Your own correction wins, except that protected mail stays out of the trash pile
    // and a sender that fails verification is never promoted.
    if let Some(pref) = sender.preferred {
        let group = match pref {
            Group::Suggested if protected => Group::Low,
            Group::Important if spoofed => Group::Normal,
            g => g,
        };
        return verdict(group, "You sorted this sender here");
    }

    let bulk = m.signals.bulk || m.signals.list_id || !m.signals.unsubscribe.is_empty();
    let promo = m.signals.category == "promotions";
    let social = m.signals.category == "social";
    let direct = m.to.iter().any(|p| p.email.eq_ignore_ascii_case(m.me));
    let only_cc = !direct && m.cc.iter().any(|p| p.email.eq_ignore_ascii_case(m.me));
    let personal = !bulk && !m.signals.automated;

    // Each signal adds points and may offer an explanation; the strongest one is shown.
    let mut score = 0.0f32;
    let mut reasons: Vec<(f32, &str)> = vec![];
    let mut add = |points: f32, reason: &'static str| {
        score += points;
        if !reason.is_empty() {
            reasons.push((points, reason));
        }
    };

    if sender.written > 0 {
        add(2.0 + (sender.written as f32 * 0.2).min(1.0), "You write to this person");
    }
    if personal && direct {
        add(if m.to.len() + m.cc.len() <= 3 { 1.2 } else { 0.6 }, "Sent directly to you");
    }
    if only_cc {
        add(-0.8, "You're only copied in");
    }
    if personal && extract::has_ask(&head) {
        add(1.0, "Asks you for something");
    }
    if !promo && !social && extract::has_deadline(&head) {
        add(if bulk { 0.6 } else { 1.3 }, "Mentions a deadline");
    }
    if extract::sign_in_code(&head).is_some() {
        add(3.2, "Contains a sign-in code");
    } else if SECURITY.is_match(&head) {
        add(3.0, "Security notice for your account");
    } else if RECEIPT.is_match(&head) {
        add(if promo { 0.5 } else { 1.4 }, "Receipt or order update");
    }
    if m.signals.provider_important && !promo {
        add(0.6, "Marked important by your mail service");
    }
    if promo {
        add(-2.6, "Promotion");
    } else if social {
        add(-1.6, "Social network update");
    } else if m.signals.category == "forums" {
        add(-0.8, "Group discussion");
    } else if m.signals.category == "other" {
        add(-0.4, "");
    }
    if bulk {
        add(-1.6, "Newsletter or mailing list");
    } else if m.signals.automated {
        add(-0.6, "Automatic message");
    }
    if sender.received >= 5 && sender.opened == 0 && sender.written == 0 {
        add(-1.6, "You never open these");
    }
    if spoofed {
        add(-2.5, "The sender couldn't be verified");
    }
    let learned = learner.opinion(m);
    add(learned, if learned > 0.0 { "Similar to mail you kept" } else { "Similar to mail you moved down" });

    let group = if score >= 2.0 && !spoofed {
        Group::Important
    } else if score > -1.0 {
        Group::Normal
    } else if score <= -3.4 && !protected {
        Group::Suggested
    } else {
        Group::Low
    };
    let up = matches!(group, Group::Important) || (group == Group::Normal && score >= 0.0);
    let best = reasons
        .iter()
        .filter(|(p, _)| if up { *p > 0.3 } else { *p < -0.3 })
        .max_by(|a, b| a.0.abs().total_cmp(&b.0.abs()))
        .map(|r| r.1);
    verdict(group, best.unwrap_or("Nothing stood out"))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Case {
        name: &'static str,
        from: &'static str,
        cc_only: bool,
        subject: &'static str,
        text: &'static str,
        signals: Signals,
        sender: Sender,
        starred: bool,
        want: &'static [Group],
        protected: bool,
    }

    fn base() -> Case {
        Case {
            name: "",
            from: "someone@example.com",
            cc_only: false,
            subject: "",
            text: "",
            signals: Signals::default(),
            sender: Sender::default(),
            starred: false,
            want: &[],
            protected: false,
        }
    }

    fn promo() -> Signals {
        Signals { bulk: true, category: "promotions".into(), unsubscribe: "<https://x.test/u>".into(), ..Default::default() }
    }

    fn run(c: &Case) -> Verdict {
        let me = Person { name: "Me".into(), email: "me@example.com".into() };
        let other = Person { name: "O".into(), email: "other@example.com".into() };
        let from = Person { name: "S".into(), email: c.from.into() };
        let (to, cc) = if c.cc_only { (vec![other], vec![me]) } else { (vec![me], vec![]) };
        let input = Input {
            me: "me@example.com",
            from: &from,
            to: &to,
            cc: &cc,
            subject: c.subject,
            text: c.text,
            signals: &c.signals,
            starred: c.starred,
        };
        assert_eq!(is_protected(&input, &c.sender), c.protected, "protection of {}", c.name);
        sort(&input, &c.sender, &Learner::default())
    }

    fn cases() -> Vec<Case> {
        use Group::*;
        let known = Sender { written: 4, received: 9, opened: 9, preferred: None };
        let ignored = Sender { received: 12, ..Default::default() };
        vec![
            Case { name: "colleague asks", subject: "Contract", text: "Could you review the contract by Thursday?", sender: known.clone(), want: &[Important], protected: true, ..base() },
            Case { name: "stranger asks with deadline", subject: "Interview", text: "Can you confirm the interview? The deadline is Monday.", want: &[Important], ..base() },
            Case { name: "arabic request", subject: "العقد", text: "يرجى مراجعة العقد، آخر موعد يوم الخميس", want: &[Important], ..base() },
            Case { name: "plain hello from stranger", subject: "Hello", text: "Nice to meet you at the event.", want: &[Normal], ..base() },
            Case { name: "copied in", subject: "Notes", text: "Notes from the meeting are attached.", cc_only: true, want: &[Normal, Low], ..base() },
            Case { name: "promotion", subject: "50% off everything", text: "Shop the sale. Use code 20260 at checkout.", signals: promo(), want: &[Suggested], ..base() },
            Case { name: "arabic promotion", subject: "خصم 50%", text: "تسوق الآن واستمتع بأقوى العروض", signals: promo(), want: &[Suggested], ..base() },
            Case { name: "urgent-sounding promotion", subject: "URGENT: sale expires today", text: "Final notice! Offer expires tonight.", signals: promo(), want: &[Suggested], ..base() },
            Case { name: "newsletter", subject: "Weekly digest", text: "Five stories we liked this week.", signals: Signals { list_id: true, unsubscribe: "<x>".into(), ..Default::default() }, want: &[Low], ..base() },
            Case { name: "ignored newsletter with social tag", subject: "People viewed you", text: "See who.", signals: Signals { bulk: true, category: "social".into(), ..Default::default() }, sender: ignored.clone(), want: &[Suggested], ..base() },
            Case { name: "sign-in code", subject: "Your code", text: "Your verification code is 482913.", signals: Signals { automated: true, ..Default::default() }, want: &[Important], protected: true, ..base() },
            Case { name: "code sent as bulk promo", subject: "Your sign-in code", text: "123456 is your sign-in code", signals: promo(), sender: ignored.clone(), want: &[Low, Normal], protected: true, ..base() },
            Case { name: "receipt tagged as promo", subject: "Your receipt from Shop", text: "Total $40", signals: promo(), sender: ignored.clone(), want: &[Low], protected: true, ..base() },
            Case { name: "arabic receipt as promo", subject: "فاتورة شهر مارس", text: "المبلغ 500 جنيه", signals: promo(), sender: ignored.clone(), want: &[Low], protected: true, ..base() },
            Case { name: "security alert", subject: "Security alert", text: "New sign-in on Windows", signals: Signals { automated: true, ..Default::default() }, want: &[Important], protected: true, ..base() },
            Case { name: "arabic security alert as promo", subject: "تنبيه أمني", text: "تسجيل دخول جديد إلى حسابك", signals: promo(), sender: ignored.clone(), want: &[Low, Normal], protected: true, ..base() },
            Case { name: "starred promo", subject: "Deals", text: "Deals", signals: promo(), sender: ignored.clone(), starred: true, want: &[Low], protected: true, ..base() },
            Case { name: "friend on a mailing list", subject: "List post", text: "Hello list", signals: promo(), sender: known.clone(), want: &[Normal, Low], protected: true, ..base() },
            Case { name: "known sender fails verification", subject: "Wire transfer", text: "Please send the payment today, urgent", signals: Signals { auth_pass: Some(false), ..Default::default() }, sender: known, want: &[Normal, Low], protected: true, ..base() },
            Case { name: "you chose trash but it is a receipt", subject: "Your receipt", text: "Total $9", sender: Sender { preferred: Some(Suggested), ..Default::default() }, want: &[Low], protected: true, ..base() },
            Case { name: "you chose trash", subject: "Hi", text: "Hi", sender: Sender { preferred: Some(Suggested), ..Default::default() }, want: &[Suggested], ..base() },
        ]
    }

    #[test]
    fn labelled_mail_lands_in_the_right_pile() {
        for c in cases() {
            let v = run(&c);
            assert!(c.want.contains(&v.group), "{}: got {:?} because \"{}\"", c.name, v.group, v.reason);
            assert!(!v.reason.is_empty());
        }
    }

    /// The rule that matters most: whatever else is true about a message,
    /// protected mail is never suggested for the trash.
    #[test]
    fn protected_mail_is_never_suggested() {
        let senders = [
            Sender::default(),
            Sender { received: 50, ..Default::default() },
            Sender { preferred: Some(Group::Suggested), ..Default::default() },
        ];
        let mut checked = 0;
        for case in cases().into_iter().filter(|c| c.protected) {
            for sender in &senders {
                for auth in [None, Some(true), Some(false)] {
                    for category in ["", "promotions", "social", "forums", "other"] {
                        let mut c = Case { sender: sender.clone(), ..base() };
                        c.sender.written = case.sender.written;
                        c.subject = case.subject;
                        c.text = case.text;
                        c.starred = case.starred;
                        c.name = case.name;
                        c.protected = true;
                        c.signals = Signals { bulk: true, list_id: true, automated: true, auth_pass: auth, category: category.into(), unsubscribe: "<x>".into(), ..Default::default() };
                        assert_ne!(run(&c).group, Group::Suggested, "{}", c.name);
                        checked += 1;
                    }
                }
            }
        }
        assert!(checked > 300);
    }

    #[test]
    fn corrections_teach_similar_mail() {
        let from = Person { name: "".into(), email: "news@garden.test".into() };
        let me = [Person { name: "".into(), email: "me@example.com".into() }];
        let signals = Signals { list_id: true, ..Default::default() };
        let m = Input { me: "me@example.com", from: &from, to: &me, cc: &[], subject: "Garden club planting notes", text: "", signals: &signals, starred: false };
        let mut learner = Learner::default();
        let before = learner.opinion(&m);
        for _ in 0..6 {
            learner.teach(&m, Group::Important);
        }
        let up = learner.opinion(&m);
        for _ in 0..20 {
            learner.teach(&m, Group::Suggested);
        }
        assert_eq!(before, 0.0);
        assert!(up > 0.4, "{up}");
        assert!(learner.opinion(&m) < -0.4);
    }
}
