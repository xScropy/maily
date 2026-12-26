//! Google Meet: creating meetings, listing them, and checking links before they open.

use crate::auth::Net;
use crate::error::{Error, Result};
use crate::model::*;
use crate::providers::parse::looks_like_email;
use serde_json::{json, Value};

pub async fn upcoming(net: &Net, a: &Account) -> Result<Vec<Meeting>> {
    let url = format!("{}/calendars/primary/events", net.at.calendar);
    let stamp = |t: i64| chrono::DateTime::from_timestamp(t, 0).unwrap_or_default().to_rfc3339();
    let (from, to) = (stamp(now() - 3600), stamp(now() + 14 * 86400));
    let v = net
        .json(a, |c| {
            c.get(&url).query(&[("timeMin", from.as_str()), ("timeMax", &to), ("singleEvents", "true"), ("orderBy", "startTime"), ("maxResults", "50")])
        })
        .await
        .map_err(explain)?;
    Ok(v["items"].as_array().into_iter().flatten().filter_map(|e| event(e, &a.id)).filter(|m| m.end > now()).collect())
}

/// `None` for events without a Meet link or without a set time.
fn event(e: &Value, account: &str) -> Option<Meeting> {
    let time = |v: &Value| v["dateTime"].as_str().and_then(|d| chrono::DateTime::parse_from_rfc3339(d).ok()).map(|d| d.timestamp());
    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let link = text(&e["hangoutLink"]);
    if link.is_empty() || e["status"] == "cancelled" {
        return None;
    }
    Some(Meeting {
        id: text(&e["id"]),
        account_id: account.into(),
        title: e["summary"].as_str().unwrap_or("Untitled meeting").into(),
        start: time(&e["start"])?,
        end: time(&e["end"])?,
        link,
        guests: e["attendees"].as_array().into_iter().flatten().filter(|g| g["self"] != true).map(|g| text(&g["email"])).collect(),
        organizer: text(&e["organizer"]["email"]),
    })
}

/// Creates a calendar event with a Meet link. Google emails the guests, if there are any.
pub async fn schedule(net: &Net, a: &Account, m: &NewMeeting) -> Result<Meeting> {
    check(m)?;
    create(net, a, m).await
}

fn check(m: &NewMeeting) -> Result<()> {
    if m.title.trim().is_empty() {
        return Err(Error::user("Give the meeting a title."));
    }
    if m.end <= m.start {
        return Err(Error::user("The meeting has to end after it starts."));
    }
    if let Some(bad) = m.guests.iter().find(|g| !looks_like_email(g)) {
        return Err(Error::user(format!("\"{bad}\" isn't a complete email address.")));
    }
    Ok(())
}

async fn create(net: &Net, a: &Account, m: &NewMeeting) -> Result<Meeting> {
    let stamp = |t: i64| {
        let mut v = json!({"dateTime": chrono::DateTime::from_timestamp(t, 0).unwrap_or_default().to_rfc3339()});
        if !m.time_zone.is_empty() {
            v["timeZone"] = json!(m.time_zone);
        }
        v
    };
    let body = json!({
        "summary": m.title.trim(),
        "description": m.notes,
        "start": stamp(m.start),
        "end": stamp(m.end),
        "attendees": m.guests.iter().map(|g| json!({"email": g})).collect::<Vec<_>>(),
        "conferenceData": {"createRequest": {"requestId": crate::auth::random_id(), "conferenceSolutionKey": {"type": "hangoutsMeet"}}},
    });
    let url = format!("{}/calendars/primary/events", net.at.calendar);
    let updates = if m.guests.is_empty() { "none" } else { "all" };
    let mut e = net.json(a, |c| c.post(&url).query(&[("conferenceDataVersion", "1"), ("sendUpdates", updates)]).json(&body)).await.map_err(explain)?;
    // The link is sometimes ready a moment after the event.
    for _ in 0..5 {
        if e["hangoutLink"].is_string() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(600)).await;
        let one = format!("{url}/{}", e["id"].as_str().unwrap_or_default());
        e = net.json(a, |c| c.get(&one)).await.map_err(explain)?;
    }
    event(&e, &a.id).ok_or_else(|| Error::user("The event is in your calendar, but Google didn't add a Meet link to it."))
}

/// A link for a call right now. `None` when Google doesn't offer this to the account.
pub async fn instant(net: &Net, a: &Account) -> Result<Option<String>> {
    let url = format!("{}/spaces", net.at.meet);
    match net.json(a, |c| c.post(&url).json(&json!({}))).await {
        Ok(v) => Ok(v["meetingUri"].as_str().map(str::to_string)),
        Err(Error::Api { status: 400 | 403 | 404, .. }) => Ok(None),
        Err(e) => Err(e),
    }
}

fn explain(e: Error) -> Error {
    match e {
        Error::Api { status: 403, message } => Error::user(format!("Google didn't allow calendar access. Check that the Calendar API is on, then sign in to this account again and tick the calendar box. ({message})")),
        e => e,
    }
}

/// Google Calendar's "new event" page with everything filled in.
pub fn calendar_url(m: Option<&NewMeeting>) -> Result<url::Url> {
    let Some(m) = m else { return url::Url::parse("https://calendar.google.com/calendar/r").map_err(|e| Error::user(e.to_string())) };
    check(m)?;
    let stamp = |t: i64| chrono::DateTime::from_timestamp(t, 0).unwrap_or_default().format("%Y%m%dT%H%M%SZ").to_string();
    let mut url = url::Url::parse("https://calendar.google.com/calendar/render?action=TEMPLATE").map_err(|e| Error::user(e.to_string()))?;
    url.query_pairs_mut()
        .append_pair("text", m.title.trim())
        .append_pair("dates", &format!("{}/{}", stamp(m.start), stamp(m.end)))
        .append_pair("details", &m.notes);
    if !m.guests.is_empty() {
        url.query_pairs_mut().append_pair("add", &m.guests.join(","));
    }
    Ok(url)
}

/// Only real Meet addresses open in the call window.
pub fn meet_url(s: &str) -> Result<url::Url> {
    url::Url::parse(s)
        .ok()
        .filter(|u| u.scheme() == "https" && u.host_str() == Some("meet.google.com") && u.username().is_empty() && u.port().is_none())
        .ok_or_else(|| Error::user("That isn't a Google Meet link."))
}

/// Where the call window may go: Meet itself and Google's sign-in pages.
pub fn may_visit(u: &url::Url) -> bool {
    if u.as_str() == "about:blank" {
        return true;
    }
    let host = u.host_str().unwrap_or_default();
    u.scheme() == "https" && (host == "google.com" || host.ends_with(".google.com") || is_country_google(host) || host == "accounts.youtube.com")
}

/// Sign-in passes through accounts.google.<country>, such as accounts.google.com.eg.
fn is_country_google(host: &str) -> bool {
    let Some(rest) = host.strip_prefix("accounts.google.") else { return false };
    let parts: Vec<&str> = rest.split('.').collect();
    let short = |s: &str| s.len() == 2 && s.chars().all(|c| c.is_ascii_lowercase());
    match parts.as_slice() {
        [cc] => short(cc),
        ["com" | "co", cc] => short(cc),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_meet_links_open_in_the_call_window() {
        assert!(meet_url("https://meet.google.com/abc-defg-hij").is_ok());
        for bad in ["http://meet.google.com/a", "https://meet.google.com.evil.test/a", "https://evil.test/?meet.google.com", "https://x@meet.google.com/a", "javascript:alert(1)"] {
            assert!(meet_url(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_call_window_stays_on_google() {
        let ok = |s: &str| may_visit(&url::Url::parse(s).unwrap());
        assert!(ok("https://accounts.google.com/x") && ok("https://accounts.google.com.eg/x") && ok("https://accounts.google.de/x"));
        assert!(!ok("https://google.com.evil.test/") && !ok("https://evilgoogle.com/") && !ok("http://meet.google.com/") && !ok("https://accounts.google.evil/") && !ok("file:///c:/x"));
    }
}
