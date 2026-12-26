//! A made-up mailbox for trying Maily without an account. All people and companies are fictional.

use crate::error::Result;
use crate::model::*;
use crate::store::Store;

const ME: &str = "you@maily.demo";

/// A small picture of a lake at dusk, drawn here so that no image file has to ship with the app.
fn lake() -> Vec<u8> {
    let (w, h) = (480i32, 300i32);
    let mut out = b"BM".to_vec();
    for n in [54 + w * h * 3, 0, 54, 40, w, h] {
        out.extend(n.to_le_bytes());
    }
    out.extend([1, 0, 24, 0]);
    out.extend([0u8; 24]);
    for y in 0..h {
        for x in 0..w {
            let hill = 120 + ((x as f32 / 70.0).sin() * 22.0 + (x as f32 / 31.0).cos() * 9.0) as i32;
            let sun = (x - 330).pow(2) + (y - 205).pow(2) < 28 * 28;
            let t = y * 90 / h;
            // Blue, green, red, from the bottom row up.
            let c = if y < 95 { [120 + t, 86 + t, 70 + t] } else if y < hill { [70, 48, 60] } else if sun { [170, 225, 255] } else { [110 + t, 140 - t / 2, 235 - t] };
            out.extend(c.map(|v| v.clamp(0, 255) as u8));
        }
    }
    out
}

pub fn attachment(att: &Attachment) -> Vec<u8> {
    if att.mime == "image/bmp" {
        return lake();
    }
    format!("This is a demo file standing in for {}.\n", att.name).into_bytes()
}

struct Mail<'a> {
    id: &'a str,
    thread: &'a str,
    from: (&'a str, &'a str),
    subject: &'a str,
    body: &'a str,
    html: Option<String>,
    minutes: i64,
    unread: bool,
    folder: Folder,
    category: &'a str,
    list: bool,
    auto: bool,
    files: &'a [(&'a str, &'a str, u64)],
}

impl Default for Mail<'_> {
    fn default() -> Self {
        Mail { id: "", thread: "", from: ("", ""), subject: "", body: "", html: None, minutes: 0, unread: true, folder: Folder::Inbox, category: "", list: false, auto: false, files: &[] }
    }
}

fn promo(color: &str, title: &str, line: &str, button: &str) -> Option<String> {
    Some(format!(
        "<table width=\"100%\" style=\"background:{color};font-family:Georgia,serif\"><tr><td align=\"center\" style=\"padding:44px 24px;color:#fff\">\
         <h1 style=\"margin:0 0 10px;font-size:34px\">{title}</h1><p style=\"font-size:17px;margin:0 0 22px\">{line}</p>\
         <a href=\"https://example.com/shop\" style=\"background:#fff;color:#222;padding:12px 26px;border-radius:6px;text-decoration:none\">{button}</a>\
         </td></tr></table><p style=\"font-size:12px;color:#777;text-align:center\">You are receiving this because you signed up. <a href=\"https://example.com/u\">Unsubscribe</a></p>\
         <img src=\"https://example.com/open.gif\" width=\"1\" height=\"1\">"
    ))
}

pub fn install(store: &Store) -> Result<Account> {
    let account = store.save_account(ProviderKind::Demo, ME, "Demo mailbox", None)?;
    let mona = ("Mona Farid", "mona@northquay.example");
    let sami = ("Sami Haddad", "sami.haddad@northquay.example");
    let mails = [
        // Sent first, so the people you write to are known when their mail is sorted.
        Mail { id: "s1", thread: "contract", from: ("You", ME), subject: "Re: Quayside contract", body: "Hi Mona,\n\nHappy to look at it. Send me the final version when it's ready.\n\nThanks", minutes: 2900, unread: false, folder: Folder::Sent, ..Default::default() },
        Mail { id: "s2", thread: "trip", from: ("You", ME), subject: "Weekend at the lake", body: "Are we still on for the lake house? I can bring the grill.", minutes: 4400, unread: false, folder: Folder::Sent, ..Default::default() },
        Mail { id: "m1", thread: "contract", from: mona, subject: "Re: Quayside contract", body: "Hi,\n\nThe final version is attached. Could you review sections 4 and 7 and sign it by Thursday? The client wants to start on Monday, so we have a little room but not much.\n\nThe total is now $48,200, down from the first draft.\n\nBest,\nMona", minutes: 24, files: &[("Quayside-contract-final.pdf", "application/pdf", 284_113), ("Change-notes.docx", "application/vnd.openxmlformats-officedocument.wordprocessingml.document", 41_220)], ..Default::default() },
        Mail { id: "m0", thread: "contract", from: mona, subject: "Quayside contract", body: "Hi,\n\nWe're close on the Quayside contract. Would you have time to go through it this week?\n\nMona", minutes: 3000, unread: false, ..Default::default() },
        Mail { id: "m2", thread: "review", from: sami, subject: "Design review moved to tomorrow", body: "Hey,\n\nThe design review is now tomorrow at 11 am. Can you bring the updated floor plan? Here's the link: https://meet.google.com/abc-defg-hij\n\nSami", minutes: 66, ..Default::default() },
        Mail { id: "m3", thread: "code", from: ("Harbor Bank", "no-reply@harborbank.example"), subject: "Your sign-in code", body: "Your verification code is 482 913. It expires in 10 minutes. If you didn't ask for it, ignore this email.", minutes: 4, auto: true, ..Default::default() },
        Mail { id: "m4", thread: "ar", from: ("ليلى منصور", "layla@madrasa.example"), subject: "موعد اجتماع أولياء الأمور", body: "السلام عليكم،\n\nنود دعوتكم إلى اجتماع أولياء الأمور يوم الخميس الساعة الخامسة مساءً. يرجى تأكيد الحضور قبل نهاية اليوم.\n\nمع التحية\nليلى منصور", minutes: 130, ..Default::default() },
        Mail { id: "m5", thread: "trip", from: ("Noor Aziz", "noor.aziz@example.net"), subject: "Re: Weekend at the lake", body: "Yes! The house is ours from Friday. Bring the grill, I'll sort out the food. Do you want to drive up together?\n\nNoor", minutes: 210, files: &[("lake-house.bmp", "image/bmp", 432_054)], ..Default::default() },
        Mail { id: "m6", thread: "rent", from: ("Alder Property", "accounts@alderproperty.example"), subject: "Invoice #2291 for January", body: "Hello,\n\nYour invoice for January is ready. The amount of $1,350.00 is due by January 3. You can pay by bank transfer.\n\nAlder Property", minutes: 380, files: &[("Invoice-2291.pdf", "application/pdf", 88_410)], ..Default::default() },
        Mail { id: "m7", thread: "order", from: ("Tern Books", "orders@ternbooks.example"), subject: "Your order has shipped", body: "Good news: order #77120 has shipped and should arrive on Tuesday. It contains 2 books.", minutes: 560, auto: true, category: "updates", ..Default::default() },
        Mail { id: "m8", thread: "sec", from: ("Harbor Bank", "alerts@harborbank.example"), subject: "New sign-in to your account", body: "We noticed a new sign-in from Edge on Windows. If this was you, there's nothing to do. If not, call us using the number on your card.", minutes: 1500, auto: true, unread: false, ..Default::default() },
        Mail { id: "m9", thread: "board", from: ("Omar Said", "omar@fernwood.example"), subject: "Building meeting notes", body: "Hi all,\n\nNotes from the building meeting are below. The lift will be serviced next week and the garden gate has a new lock. Keys are at reception.\n\nOmar", minutes: 1700, unread: false, ..Default::default() },
        Mail { id: "n1", thread: "n1", from: ("The Slow Kitchen", "letters@slowkitchen.example"), subject: "Five soups for cold evenings", body: "This week: a lentil soup worth the wait, how to rescue a flat broth, and a reader's note on bread. Read it with something warm.", minutes: 300, list: true, ..Default::default() },
        Mail { id: "n2", thread: "n2", from: ("Rust Notes Weekly", "hello@rustnotes.example"), subject: "Issue 214: smaller binaries", body: "In this issue we look at what makes a binary large, and which settings are worth the build time.", minutes: 1300, list: true, unread: false, ..Default::default() },
        Mail { id: "n3", thread: "n3", from: ("Fernwood Forum", "forum@fernwood.example"), subject: "3 new replies in Bike storage", body: "Three neighbours replied to the thread about bike storage in the basement.", minutes: 900, list: true, category: "forums", ..Default::default() },
        Mail { id: "p1", thread: "p1", from: ("Lumen Outlet", "deals@lumenoutlet.example"), subject: "LAST CHANCE: 70% off every lamp", html: promo("#b5442f", "70% off every lamp", "Tonight only. Use code GLOW70 at checkout.", "Shop the sale"), minutes: 95, category: "promotions", list: true, ..Default::default() },
        Mail { id: "p2", thread: "p2", from: ("Cirrus Air", "offers@cirrusair.example"), subject: "Fly from $39 this spring", html: promo("#2f6db5", "Spring fares from $39", "Forty cities, one very short sale.", "See flights"), minutes: 480, category: "promotions", list: true, ..Default::default() },
        Mail { id: "p3", thread: "p3", from: ("FitLoop", "team@fitloop.example"), subject: "We miss you! Come back for 3 free months", html: promo("#3b8a5a", "We miss you", "Three months free if you come back this week.", "Restart my plan"), minutes: 1100, category: "promotions", list: true, ..Default::default() },
        Mail { id: "p4", thread: "p4", from: ("LinkUp", "updates@linkup.example"), subject: "You appeared in 9 searches this week", body: "See who's looking at your profile.", minutes: 1250, category: "social", list: true, auto: true, ..Default::default() },
        Mail { id: "p5", thread: "p5", from: ("متجر الواحة", "offers@alwaha.example"), subject: "خصومات تصل إلى 60% على كل شيء", html: promo("#8a5a2f", "خصومات تصل إلى 60%", "العرض ساري حتى نفاد الكمية", "تسوق الآن"), minutes: 1900, category: "promotions", list: true, ..Default::default() },
    ];
    let messages: Vec<RemoteMessage> = mails.iter().map(|m| build(m)).collect();
    store.save_messages(&account.id, &messages, 0)?;
    store.set_cursor(&account.id, Some("demo"))?;
    store.resort(Some(&account.id), None)?;
    Ok(account)
}

fn build(m: &Mail) -> RemoteMessage {
    let me = Person { name: "You".into(), email: ME.into() };
    let from = Person { name: m.from.0.into(), email: m.from.1.into() };
    let to = match (m.folder, m.thread) {
        (Folder::Sent, "contract") => vec![Person { name: "Mona Farid".into(), email: "mona@northquay.example".into() }],
        (Folder::Sent, _) => vec![Person { name: "Noor Aziz".into(), email: "noor.aziz@example.net".into() }],
        _ => vec![me],
    };
    RemoteMessage {
        remote_id: m.id.into(),
        thread_id: m.thread.into(),
        folder: m.folder,
        from,
        to,
        subject: m.subject.into(),
        date: now() - m.minutes * 60,
        unread: m.unread,
        text: m.body.into(),
        html: m.html.clone().unwrap_or_default(),
        has_attachments: !m.files.is_empty(),
        attachments: m
            .files
            .iter()
            .enumerate()
            .map(|(i, (name, mime, size))| Attachment { id: i.to_string(), name: (*name).into(), mime: (*mime).into(), size: *size, ..Default::default() })
            .collect(),
        signals: Signals {
            list_id: m.list,
            bulk: m.list,
            automated: m.auto,
            category: m.category.into(),
            unsubscribe: if m.list { "<https://example.com/unsubscribe>".into() } else { String::new() },
            ..Default::default()
        },
        message_id: format!("<{}@maily.demo>", m.id),
        ..Default::default()
    }
}

pub fn meetings(account: &str) -> Vec<Meeting> {
    let soon = now() / 900 * 900 + 1800;
    let day = 86400;
    let make = |id: &str, title: &str, start: i64, minutes: i64, guests: &[&str]| Meeting {
        id: id.into(),
        account_id: account.into(),
        title: title.into(),
        start,
        end: start + minutes * 60,
        link: "https://meet.google.com/abc-defg-hij".into(),
        guests: guests.iter().map(|g| g.to_string()).collect(),
        organizer: ME.into(),
    };
    vec![
        make("d1", "Quayside kick-off", soon, 30, &["mona@northquay.example", "sami.haddad@northquay.example"]),
        make("d2", "Design review", soon + day, 60, &["sami.haddad@northquay.example"]),
        make("d3", "Catch-up with Noor", soon + 2 * day, 45, &["noor.aziz@example.net"]),
    ]
}
