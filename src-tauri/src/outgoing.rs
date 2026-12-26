//! Builds the message that leaves your computer.

use crate::error::{Error, Result};
use crate::model::*;
use crate::providers::parse::{addresses, looks_like_email};
use crate::render;
use crate::store::RawMessage;
use crate::triage::extract;
use mail_builder::headers::address::Address;
use mail_builder::MessageBuilder;

pub struct File {
    pub name: String,
    pub mime: String,
    pub data: Vec<u8>,
}

/// Checks everything a person can get wrong, before the message is queued.
pub fn validate(d: &Draft, limit: u64) -> Result<()> {
    let people: Vec<Person> = [&d.to, &d.cc, &d.bcc].into_iter().flat_map(|f| addresses(f)).collect();
    if people.is_empty() {
        return Err(Error::user("Add at least one recipient."));
    }
    if let Some(bad) = people.iter().find(|p| !looks_like_email(&p.email)) {
        return Err(Error::user(format!("\"{}\" isn't a complete email address.", bad.email)));
    }
    let size: u64 = d.attachments.iter().map(|a| a.size).sum();
    if size > limit {
        return Err(Error::user(format!("The attachments are too large. This account can send up to {} MB.", limit / 1_000_000)));
    }
    Ok(())
}

/// Header values are single lines. A crafted subject or name must not be able to add headers,
/// such as a hidden recipient, to your reply.
fn one_line(s: &str) -> String {
    s.split(|c: char| c.is_control()).map(str::trim).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" ")
}

fn message_ids(s: &str) -> Vec<String> {
    s.split_whitespace().map(|s| s.trim_matches(['<', '>'])).filter(|s| !s.is_empty() && s.is_ascii()).map(str::to_string).collect()
}

pub struct Original<'a> {
    pub raw: &'a RawMessage,
    pub view: &'a MessageView,
}

pub fn build(from: &Account, d: &Draft, original: Option<Original>, files: Vec<File>) -> Result<Vec<u8>> {
    let list = |s: &str| {
        Address::new_list(
            addresses(s)
                .into_iter()
                .map(|p| if p.name.is_empty() { Address::new_address(None::<String>, p.email) } else { Address::new_address(Some(one_line(&p.name)), p.email) })
                .collect(),
        )
    };
    let mut text = d.body.trim_end().to_string();
    let mut html = paragraphs(&text);
    if !from.signature.trim().is_empty() {
        text.push_str(&format!("\n\n-- \n{}", from.signature.trim()));
        html.push_str(&format!("<p dir=\"auto\" style=\"color:#777\">{}</p>", lines(from.signature.trim())));
    }
    let name = if from.name.is_empty() || from.provider == ProviderKind::Demo { None } else { Some(one_line(&from.name)) };
    let mut b = MessageBuilder::new().from(Address::new_address(name, from.email.clone())).to(list(&d.to)).subject(one_line(&d.subject));
    // The library's default id contains this computer's name.
    let domain = from.email.rsplit('@').next().unwrap_or("localhost");
    b = b.message_id(format!("{}@{domain}", crate::auth::random_id()));
    if !d.cc.trim().is_empty() {
        b = b.cc(list(&d.cc));
    }
    if !d.bcc.trim().is_empty() {
        b = b.bcc(list(&d.bcc));
    }
    if let Some(o) = &original {
        let quoted = extract::plain_text(&o.raw.html, &o.raw.text);
        let quoted_html = if o.raw.html.trim().is_empty() { paragraphs(&o.raw.text) } else { render::clean(&o.raw.html) };
        let sender = if o.view.from.name.is_empty() { o.view.from.email.clone() } else { format!("{} <{}>", o.view.from.name, o.view.from.email) };
        let when = chrono::DateTime::from_timestamp(o.view.date, 0).unwrap_or_default().with_timezone(&chrono::Local).format("%a, %b %-d, %Y at %H:%M");
        match d.quote.as_str() {
            "reply" => {
                let intro = format!("On {when}, {sender} wrote:");
                let lines: String = quoted.lines().map(|l| format!("> {l}\n")).collect();
                text.push_str(&format!("\n\n{intro}\n{lines}"));
                html.push_str(&format!("<div class=\"gmail_quote\"><p>{}</p><blockquote style=\"margin:0 0 0 .8ex;border-left:1px solid #ccc;padding-left:1ex\">{quoted_html}</blockquote></div>", html_escape::encode_text(&intro)));
            }
            "forward" => {
                let intro = format!("---------- Forwarded message ----------\nFrom: {sender}\nDate: {when}\nSubject: {}", o.view.subject);
                text.push_str(&format!("\n\n{intro}\n\n{quoted}"));
                html.push_str(&format!("<div class=\"gmail_quote\"><p>{}</p>{quoted_html}</div>", lines(&intro)));
            }
            _ => {}
        }
        // Threading headers belong on replies, not on forwards.
        if d.quote != "forward" && !o.raw.message_id.is_empty() {
            let ids = message_ids(&format!("{} {}", o.raw.references, o.raw.message_id));
            if let Some(last) = ids.last().cloned() {
                b = b.in_reply_to(last).references(ids);
            }
        }
    }
    b = b.text_body(text).html_body(format!("<!doctype html><html><body>{html}</body></html>"));
    for f in files {
        b = b.attachment(one_line(&f.mime), one_line(&f.name), f.data);
    }
    Ok(b.write_to_vec()?)
}

fn lines(s: &str) -> String {
    html_escape::encode_text(s).replace('\n', "<br>")
}

fn paragraphs(s: &str) -> String {
    s.split("\n\n").filter(|p| !p.trim().is_empty()).map(|p| format!("<p dir=\"auto\">{}</p>", lines(p.trim_matches('\n')))).collect()
}

/// A content type from the file name, for the kinds people usually attach.
pub fn mime_for(name: &str) -> &'static str {
    match name.rsplit_once('.').map(|x| x.1.to_lowercase()).as_deref() {
        Some("pdf") => "application/pdf",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("bmp") => "image/bmp",
        Some("txt" | "md" | "log") => "text/plain",
        Some("csv") => "text/csv",
        Some("ics") => "text/calendar",
        Some("zip") => "application/zip",
        Some("mp4") => "video/mp4",
        Some("mp3") => "audio/mpeg",
        Some("docx") => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        Some("xlsx") => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        Some("pptx") => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        _ => "application/octet-stream",
    }
}
