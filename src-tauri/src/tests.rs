//! Whole-path tests against stand-ins for Google and Microsoft. Nothing here touches the internet.

use crate::auth::{vault, AppId, Endpoints, Net};
use crate::error::Error;
use crate::model::*;
use crate::outgoing::{self, File, Original};
use crate::providers::demo;
use crate::store::Store;
use crate::sync::{Engine, Event};
use base64::{engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD}, Engine as _};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use wiremock::matchers::{body_partial_json, body_string_contains, header, method, path, path_regex, query_param, query_param_is_missing};
use wiremock::{Mock, MockServer, ResponseTemplate};

struct World {
    server: MockServer,
    engine: Arc<Engine>,
    store: Arc<Store>,
    account: Account,
    events: Arc<Mutex<Vec<Event>>>,
}

fn ok(v: Value) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(v)
}

fn endpoints(base: &str) -> Endpoints {
    Endpoints {
        google_auth: format!("{base}/auth"),
        google_token: format!("{base}/token"),
        gmail: format!("{base}/gmail"),
        gmail_upload: format!("{base}/upload"),
        calendar: format!("{base}/calendar"),
        meet: format!("{base}/meet"),
        ms_auth: format!("{base}/ms-auth"),
        ms_token: format!("{base}/token"),
        graph: format!("{base}/graph"),
    }
}

async fn world(provider: ProviderKind) -> World {
    let server = MockServer::start().await;
    let store = Arc::new(Store::in_memory());
    let net = Net::new(store.clone(), endpoints(&server.uri())).unwrap();
    net.save_app_id(provider, &AppId { client_id: "id".into(), client_secret: "secret".into() }).unwrap();
    let account = store.save_account(provider, "me@example.com", "Me", Some(&vault::seal(b"refresh-1").unwrap())).unwrap();
    let events = Arc::new(Mutex::new(vec![]));
    let sink = events.clone();
    let engine = Engine::new(store.clone(), net, move |e| sink.lock().unwrap().push(e));
    World { server, engine, store, account, events }
}

impl World {
    async fn on(&self, m: Mock) {
        m.mount(&self.server).await;
    }
    async fn token(&self) {
        self.on(Mock::given(method("POST")).and(path("/token")).respond_with(ok(json!({"access_token": "good", "expires_in": 3600})))).await;
    }
    fn ids(&self, view: &str) -> Vec<String> {
        let q = ListQuery { view: view.into(), limit: 100, ..Default::default() };
        let mut v: Vec<String> = self.store.list(&q).unwrap().items.into_iter().map(|t| t.id.rsplit(':').next().unwrap().to_string()).collect();
        v.sort();
        v
    }
    fn full_id(&self, id: &str) -> String {
        format!("{}:{id}", self.account.id)
    }
}

fn gmail_message(id: &str, labels: &[&str], subject: &str, text: &str) -> Value {
    json!({
        "id": id, "threadId": format!("t-{id}"), "labelIds": labels, "snippet": "It&#39;s here", "internalDate": (now() * 1000).to_string(),
        "payload": {"mimeType": "multipart/mixed", "filename": "", "headers": [
            {"name": "From", "value": "Mona <mona@x.com>"}, {"name": "To", "value": "me@example.com"},
            {"name": "Subject", "value": subject}, {"name": "Message-ID", "value": format!("<{id}@x.com>")}],
          "parts": [
            {"mimeType": "text/plain", "filename": "", "body": {"data": URL_SAFE_NO_PAD.encode(text)}},
            {"mimeType": "application/pdf", "filename": "a.pdf", "body": {"attachmentId": "att1", "size": 10}}]}
    })
}

async fn gmail_with_two_pages() -> World {
    let w = world(ProviderKind::Google).await;
    w.token().await;
    w.on(Mock::given(path("/gmail/profile")).respond_with(ok(json!({"historyId": "100", "emailAddress": "me@example.com"})))).await;
    w.on(Mock::given(path("/gmail/messages")).and(query_param_is_missing("pageToken")).respond_with(ok(json!({"messages": [{"id": "a"}, {"id": "b"}], "nextPageToken": "p2"})))).await;
    w.on(Mock::given(path("/gmail/messages")).and(query_param("pageToken", "p2")).respond_with(ok(json!({"messages": [{"id": "c"}, {"id": "spam"}]})))).await;
    for (id, l) in [("a", vec!["INBOX", "UNREAD"]), ("b", vec!["INBOX"]), ("c", vec!["SENT"]), ("spam", vec!["SPAM"])] {
        w.on(Mock::given(path(format!("/gmail/messages/{id}"))).and(query_param("format", "full")).respond_with(ok(gmail_message(id, &l, "Hello", "Could you review it by Friday?")))).await;
    }
    w
}

#[tokio::test]
async fn gmail_brings_in_every_page_then_only_changes() {
    let w = gmail_with_two_pages().await;
    w.engine.sync(&w.account).await.unwrap();
    assert_eq!(w.ids("inbox"), ["a", "b"]);
    assert_eq!(w.ids("sent"), ["c"]);
    let a = w.store.message(&w.full_id("a")).unwrap();
    assert_eq!((a.snippet.as_str(), a.attachments[0].name.as_str(), a.unread), ("It's here", "a.pdf", true));
    assert!(!w.events.lock().unwrap().iter().any(|e| matches!(e, Event::Important(_))), "old mail must not notify");

    w.on(Mock::given(path("/gmail/history")).and(query_param("startHistoryId", "100")).respond_with(ok(json!({"historyId": "120", "history": [
        {"messagesAdded": [{"message": {"id": "d"}}]},
        {"labelsRemoved": [{"message": {"id": "a"}}]},
        {"messagesDeleted": [{"message": {"id": "b"}}]}]})))).await;
    w.on(Mock::given(path("/gmail/messages/d")).respond_with(ok(gmail_message("d", &["INBOX", "UNREAD"], "Contract", "Could you review it? The deadline is Friday.")))).await;
    w.on(Mock::given(path("/gmail/messages/a")).and(query_param("format", "minimal")).respond_with(ok(json!({"id": "a", "labelIds": ["STARRED"]})))).await;
    w.engine.sync(&w.account).await.unwrap();
    assert_eq!(w.ids("inbox"), ["d"]);
    assert_eq!(w.ids("archive"), ["a"]);
    assert_eq!(w.ids("starred"), ["a"]);
    assert!(w.store.cursor(&w.account.id).unwrap().unwrap().contains("120"));
    assert!(w.events.lock().unwrap().iter().any(|e| matches!(e, Event::Important(m) if m.subject == "Contract")));
}

#[tokio::test]
async fn an_expired_position_starts_a_clean_resync() {
    let w = gmail_with_two_pages().await;
    w.engine.sync(&w.account).await.unwrap();
    // "ghost" was deleted on the server while the saved position expired.
    w.store.save_messages(&w.account.id, &[RemoteMessage { remote_id: "ghost".into(), thread_id: "g".into(), date: now(), ..Default::default() }], 1).unwrap();
    w.on(Mock::given(path("/gmail/history")).respond_with(ResponseTemplate::new(404).set_body_json(json!({"error": {"message": "gone"}})))).await;
    tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
    w.engine.sync(&w.account).await.unwrap();
    assert_eq!(w.ids("inbox"), ["a", "b"]);
}

#[tokio::test]
async fn tokens_renew_and_rate_limits_wait() {
    let w = world(ProviderKind::Google).await;
    w.on(Mock::given(path("/token")).and(body_string_contains("refresh-1")).respond_with(ok(json!({"access_token": "old", "expires_in": 3600}))).up_to_n_times(1)).await;
    w.on(Mock::given(path("/token")).respond_with(ok(json!({"access_token": "new", "refresh_token": "refresh-2", "expires_in": 3600})))).await;
    w.on(Mock::given(path("/gmail/x")).and(header("authorization", "Bearer old")).respond_with(ResponseTemplate::new(401))).await;
    w.on(Mock::given(path("/gmail/x")).respond_with(ResponseTemplate::new(429).insert_header("retry-after", "0")).up_to_n_times(2)).await;
    w.on(Mock::given(path("/gmail/x")).and(header("authorization", "Bearer new")).respond_with(ok(json!({"fine": true})))).await;
    let url = format!("{}/gmail/x", w.server.uri());
    let v = w.engine.net.json(&w.account, |c| c.get(&url)).await.unwrap();
    assert_eq!(v["fine"], true);
    assert_eq!(vault::open(&w.store.token(&w.account.id).unwrap().unwrap()).unwrap(), b"refresh-2");
}

#[tokio::test]
async fn a_revoked_sign_in_asks_to_sign_in_again() {
    let w = world(ProviderKind::Google).await;
    w.on(Mock::given(path("/token")).respond_with(ResponseTemplate::new(400).set_body_json(json!({"error": "invalid_grant"})))).await;
    assert!(matches!(w.engine.sync(&w.account).await, Err(Error::Reauth)));
    assert_eq!(w.store.account(&w.account.id).unwrap().status, "reauth");
    // A waiting change must not keep waking the app while nothing can be sent.
    w.store.save_messages(&w.account.id, &[RemoteMessage { remote_id: "a".into(), thread_id: "a".into(), unread: true, ..Default::default() }], 0).unwrap();
    w.store.act(&[w.full_id("a")], ActionKind::Read).unwrap();
    assert_eq!(w.store.next_due().unwrap(), None);
    w.store.set_status(&w.account.id, "ok", "").unwrap();
    assert_eq!(w.store.next_due().unwrap(), Some(0));
}

#[tokio::test]
async fn undo_before_sending_never_reaches_the_server() {
    let w = gmail_with_two_pages().await;
    w.engine.sync(&w.account).await.unwrap();
    let set = w.store.act(&[w.full_id("a")], ActionKind::Trash).unwrap();
    assert_eq!(w.ids("inbox"), ["b"]);
    assert_eq!(w.ids("trash"), ["a"]);
    w.store.undo(&set).unwrap();
    assert_eq!(w.ids("inbox"), ["a", "b"]);
    assert_eq!(w.store.next_due().unwrap(), None);
}

#[tokio::test]
async fn a_refused_change_is_put_back_and_reported() {
    let w = gmail_with_two_pages().await;
    w.engine.sync(&w.account).await.unwrap();
    w.on(Mock::given(path("/gmail/history")).respond_with(ok(json!({"historyId": "100"})))).await;
    w.on(Mock::given(method("POST")).and(path("/gmail/messages/a/modify")).respond_with(ResponseTemplate::new(403).set_body_json(json!({"error": {"message": "no"}})))).await;
    w.store.act(&[w.full_id("a")], ActionKind::Read).unwrap();
    assert!(!w.store.message(&w.full_id("a")).unwrap().unread);
    w.engine.sync(&w.account).await.unwrap();
    assert!(w.store.message(&w.full_id("a")).unwrap().unread);
    assert!(w.events.lock().unwrap().iter().any(|e| matches!(e, Event::Rejected(_))));
}

#[tokio::test]
async fn offline_changes_wait_and_are_not_overwritten() {
    let w = gmail_with_two_pages().await;
    w.engine.sync(&w.account).await.unwrap();
    w.on(Mock::given(method("POST")).and(path("/gmail/messages/a/modify")).respond_with(ResponseTemplate::new(500))).await;
    w.store.act(&[w.full_id("a")], ActionKind::Read).unwrap();
    w.on(Mock::given(path("/gmail/history")).respond_with(ok(json!({"historyId": "101", "history": [{"labelsAdded": [{"message": {"id": "a"}}]}]})))).await;
    w.on(Mock::given(path("/gmail/messages/a")).and(query_param("format", "minimal")).respond_with(ok(json!({"id": "a", "labelIds": ["INBOX", "UNREAD"]})))).await;
    w.engine.sync(&w.account).await.unwrap();
    assert!(!w.store.message(&w.full_id("a")).unwrap().unread, "a waiting change must win over the older server state");
    assert!(w.store.next_due().unwrap().is_some());
}

fn graph_message(id: &str, read: bool) -> Value {
    json!({"id": id, "conversationId": format!("c-{id}"), "subject": "Hi", "bodyPreview": "Hi", "body": {"contentType": "html", "content": "<p>Hi</p>"},
        "from": {"emailAddress": {"name": "Sami", "address": "Sami@x.com"}}, "toRecipients": [{"emailAddress": {"name": "me@example.com", "address": "me@example.com"}}],
        "ccRecipients": [], "receivedDateTime": "2026-12-20T10:00:00Z", "isRead": read, "flag": {"flagStatus": "notFlagged"}, "hasAttachments": false,
        "inferenceClassification": "focused", "internetMessageId": format!("<{id}@x>"), "isDraft": false})
}

#[tokio::test]
async fn outlook_follows_pages_and_change_links() {
    let w = world(ProviderKind::Microsoft).await;
    w.token().await;
    let g = format!("{}/graph", w.server.uri());
    let f = "/graph/me/mailFolders";
    w.on(Mock::given(path(format!("{f}/inbox/messages/delta"))).respond_with(ok(json!({"value": [graph_message("a", false)], "@odata.nextLink": format!("{g}/in2")})))).await;
    w.on(Mock::given(path("/graph/in2")).respond_with(ok(json!({"value": [graph_message("b", true)], "@odata.deltaLink": format!("{g}/in-delta")})))).await;
    w.on(Mock::given(path(format!("{f}/archive/messages/delta"))).respond_with(ResponseTemplate::new(404).set_body_json(json!({"error": {"message": "no folder"}})))).await;
    w.on(Mock::given(path_regex("^/graph/me/mailFolders/(sentitems|deleteditems)/")).respond_with(ok(json!({"value": [], "@odata.deltaLink": format!("{g}/other-delta")})))).await;
    w.engine.sync(&w.account).await.unwrap();
    assert_eq!(w.ids("inbox"), ["a", "b"]);
    assert_eq!(w.store.message(&w.full_id("a")).unwrap().from.email, "sami@x.com");

    // Archived here and on the server: the inbox reports it as removed, and it must stay in the archive.
    w.on(Mock::given(method("POST")).and(path("/graph/me/messages/a/move")).and(body_partial_json(json!({"destinationId": "archive"}))).respond_with(ok(json!({}))).expect(1)).await;
    w.store.act(&[w.full_id("a")], ActionKind::Archive).unwrap();
    let queued = w.store.next_action(&w.account.id).unwrap();
    assert!(queued.is_none(), "moves wait a few seconds for undo");
    tokio::time::sleep(std::time::Duration::from_millis(7100)).await;
    w.on(Mock::given(path("/graph/in-delta")).respond_with(ok(json!({"value": [{"id": "a", "@removed": {"reason": "changed"}}, {"id": "b", "isRead": false, "flag": {"flagStatus": "flagged"}}], "@odata.deltaLink": format!("{g}/in-delta2")})))).await;
    w.on(Mock::given(path("/graph/other-delta")).respond_with(ok(json!({"value": [], "@odata.deltaLink": format!("{g}/other-delta")})))).await;
    w.engine.sync(&w.account).await.unwrap();
    assert_eq!(w.ids("inbox"), ["b"]);
    assert_eq!(w.ids("archive"), ["a"]);
    let b = w.store.message(&w.full_id("b")).unwrap();
    assert!(b.unread && b.starred);
}

#[tokio::test]
async fn sending_uses_the_conversation_and_never_sends_twice() {
    let w = gmail_with_two_pages().await;
    w.engine.sync(&w.account).await.unwrap();
    w.on(Mock::given(path("/gmail/history")).respond_with(ok(json!({"historyId": "100"})))).await;
    let draft = Draft { account_id: w.account.id.clone(), to: "mona@x.com".into(), subject: "Re: Hello".into(), body: "Done".into(), reply_to: Some(w.full_id("a")), quote: "reply".into(), ..Default::default() };

    // Undo send.
    let id = w.store.queue_send(draft.clone(), 10).unwrap();
    assert_eq!(w.store.cancel_send(&id).unwrap().unwrap().body, "Done");
    assert!(w.store.next_send(&w.account.id).unwrap().is_none());

    // A server error leaves it unclear whether it went out, so it becomes a draft and is not retried.
    w.on(Mock::given(path("/upload/messages/send")).respond_with(ResponseTemplate::new(500)).up_to_n_times(1).expect(1)).await;
    w.store.delete_draft(&id).unwrap();
    w.store.queue_send(draft.clone(), 0).unwrap();
    w.engine.sync(&w.account).await.unwrap();
    assert_eq!(w.store.drafts().unwrap().len(), 1);
    assert!(w.events.lock().unwrap().iter().any(|e| matches!(e, Event::SendFailed(_))));

    w.on(Mock::given(path("/upload/messages/send")).and(body_string_contains("\"threadId\":\"t-a\"")).and(body_string_contains("In-Reply-To: <a@x.com>")).respond_with(ok(json!({}))).expect(1)).await;
    w.store.queue_send(draft, 0).unwrap();
    w.engine.sync(&w.account).await.unwrap();
    assert!(w.store.next_due().unwrap().is_none());
}

#[tokio::test]
async fn signing_in_checks_state_and_stores_a_sealed_token() {
    let w = world(ProviderKind::Google).await;
    w.on(Mock::given(path("/token")).and(body_string_contains("code_verifier=")).and(body_string_contains("code=the-code")).respond_with(ok(json!({
        "access_token": "good", "refresh_token": "lasting", "expires_in": 3600, "scope": "https://www.googleapis.com/auth/gmail.modify"})))).await;
    w.on(Mock::given(path("/gmail/profile")).respond_with(ok(json!({"emailAddress": "new@example.com"})))).await;
    w.on(Mock::given(path("/gmail/settings/sendAs")).respond_with(ok(json!({"sendAs": [{"isPrimary": true, "displayName": "New Person"}]})))).await;
    let account = w
        .engine
        .net
        .sign_in(ProviderKind::Google, |auth| {
            let u = url::Url::parse(auth).unwrap();
            let q: std::collections::HashMap<_, _> = u.query_pairs().into_owned().collect();
            assert_eq!(q["code_challenge_method"], "S256");
            let (redirect, state) = (q["redirect_uri"].clone(), q["state"].clone());
            tokio::spawn(async move {
                // An answer with the wrong state must be ignored.
                let forged = reqwest::get(format!("{redirect}/?state=wrong&code=evil")).await.unwrap();
                assert_eq!(forged.status(), 404);
                reqwest::get(format!("{redirect}/?state={state}&code=the-code")).await.unwrap();
            });
            Ok(())
        })
        .await
        .unwrap();
    assert_eq!((account.email.as_str(), account.name.as_str()), ("new@example.com", "New Person"));
    let sealed = w.store.token(&account.id).unwrap().unwrap();
    assert!(!sealed.windows(7).any(|b| b == b"lasting"));
}

#[tokio::test]
async fn meetings_get_a_link_and_only_guests_are_mailed() {
    let w = world(ProviderKind::Google).await;
    w.token().await;
    let event = json!({"id": "e1", "summary": "Kick-off", "hangoutLink": "https://meet.google.com/abc-defg-hij", "start": {"dateTime": "2027-01-04T10:00:00Z"}, "end": {"dateTime": "2027-01-04T10:30:00Z"}});
    w.on(Mock::given(method("POST")).and(path("/calendar/calendars/primary/events")).and(query_param("sendUpdates", "none")).and(query_param("conferenceDataVersion", "1")).respond_with(ok(event.clone())).expect(1)).await;
    w.on(Mock::given(method("POST")).and(path("/calendar/calendars/primary/events")).and(query_param("sendUpdates", "all")).respond_with(ok(event)).expect(1)).await;
    let mut m = NewMeeting { title: "Kick-off".into(), start: 1, end: 2, ..Default::default() };
    assert_eq!(crate::meet::schedule(&w.engine.net, &w.account, &m).await.unwrap().link, "https://meet.google.com/abc-defg-hij");
    m.guests = vec!["sami@x.com".into()];
    crate::meet::schedule(&w.engine.net, &w.account, &m).await.unwrap();
    m.guests = vec!["sami".into()];
    assert!(crate::meet::schedule(&w.engine.net, &w.account, &m).await.is_err());
    // Not offered to this account: the caller opens Meet's own page instead.
    w.on(Mock::given(path("/meet/spaces")).respond_with(ResponseTemplate::new(403).set_body_json(json!({"error": {"message": "no"}})))).await;
    assert_eq!(crate::meet::instant(&w.engine.net, &w.account).await.unwrap(), None);
}

#[test]
fn outgoing_mail_cannot_be_tampered_with() {
    let store = Store::in_memory();
    let account = demo::install(&store).unwrap();
    let mut d = Draft { to: "\"Farid, Mona\" <mona@x.com>, b@y.com".into(), bcc: "hidden@z.com".into(), subject: "Hi\r\nBcc: evil@x.com".into(), body: "One <b>\n\nسطر".into(), ..Default::default() };
    outgoing::validate(&d, 100).unwrap();
    let raw = String::from_utf8(outgoing::build(&account, &d, None, vec![File { name: "a.txt".into(), mime: "text/plain".into(), data: b"file".to_vec() }]).unwrap()).unwrap();
    assert!(!raw.lines().any(|l| l.to_lowercase().starts_with("bcc:") && l.contains("evil")), "{raw}");
    let host = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "no-such-name".into());
    assert!(!raw.contains(&host), "the computer's name must not leave with the message");
    assert!(raw.contains("a.txt") && raw.contains("mona@x.com"));
    d.to = "nobody".into();
    assert!(outgoing::validate(&d, 100).is_err());
    d.to = "a@b.com".into();
    d.attachments.push(DraftAttachment { size: 101, ..Default::default() });
    assert!(outgoing::validate(&d, 100).is_err());
}

#[test]
fn forwards_carry_the_original_without_scripts() {
    let store = Store::in_memory();
    let a = demo::install(&store).unwrap();
    let id = format!("{}:x", a.id);
    store.save_messages(&a.id, &[RemoteMessage { remote_id: "x".into(), thread_id: "x".into(), html: "<p>Body text</p><script>bad()</script>".into(), message_id: "<x@y>".into(), ..Default::default() }], 0).unwrap();
    let (raw, view) = (store.raw(&id).unwrap(), store.message(&id).unwrap());
    let d = Draft { to: "a@b.com".into(), quote: "forward".into(), ..Default::default() };
    let out = String::from_utf8(outgoing::build(&a, &d, Some(Original { raw: &raw, view: &view }), vec![]).unwrap()).unwrap();
    let decoded = decode_parts(&out);
    assert!(decoded.contains("Body text") && !decoded.contains("bad()") && !out.contains("In-Reply-To"), "{decoded}");
}

/// Parts may be base64 or quoted-printable; this is enough to look inside either.
fn decode_parts(raw: &str) -> String {
    let mut out = raw.replace("=\r\n", "");
    for block in raw.split("\r\n\r\n") {
        let compact: String = block.split_whitespace().collect();
        if let Ok(b) = STANDARD.decode(&compact) {
            out.push_str(&String::from_utf8_lossy(&b));
        }
    }
    out
}

#[test]
fn the_demo_mailbox_is_sorted_sensibly() {
    let store = Store::in_memory();
    let a = demo::install(&store).unwrap();
    let group = |id: &str| store.message(&format!("{}:{id}", a.id)).unwrap().group;
    for id in ["m1", "m2", "m3", "m4", "m5"] {
        assert_eq!(group(id), Group::Important, "{id}");
    }
    for id in ["p1", "p2", "p3", "p5"] {
        assert_eq!(group(id), Group::Suggested, "{id}");
    }
    for id in ["m1", "m2", "m3", "m5", "m6", "m7", "m8"] {
        assert_ne!(group(id), Group::Suggested, "{id}");
    }
    let brief = store.brief(None).unwrap();
    assert!(brief.need_you_total >= 5 && brief.headline.contains("need you"));
    // Installing twice must not duplicate anything.
    let before = store.list(&ListQuery { view: "all".into(), limit: 200, ..Default::default() }).unwrap().total;
    demo::install(&store).unwrap();
    assert_eq!(store.list(&ListQuery { view: "all".into(), limit: 200, ..Default::default() }).unwrap().total, before);
}

#[test]
fn search_finds_words_in_both_languages_and_survives_odd_input() {
    let store = Store::in_memory();
    demo::install(&store).unwrap();
    let find = |s: &str| store.list(&ListQuery { view: "all".into(), search: s.into(), limit: 50, ..Default::default() }).unwrap().total;
    assert!(find("contract") >= 1 && find("quay") >= 1 && find("أولياء") >= 1);
    for odd in ["\"", "* OR *", "a AND", "'; DROP TABLE messages;--", "()"] {
        find(odd);
    }
    assert_eq!(find("\"\""), 0);
    assert!(find("contract") >= 1);
}

#[test]
fn corrections_apply_to_the_sender_and_stick() {
    let store = Store::in_memory();
    let a = demo::install(&store).unwrap();
    let id = format!("{}:n1", a.id);
    store.set_group(&[id.clone()], Group::Important).unwrap();
    assert_eq!(store.message(&id).unwrap().group, Group::Important);
    let next = RemoteMessage { remote_id: "n9".into(), thread_id: "n9".into(), from: Person { name: "".into(), email: "Letters@slowkitchen.example".into() }, subject: "Next letter".into(), date: now(), signals: Signals { list_id: true, ..Default::default() }, ..Default::default() };
    store.save_messages(&a.id, &[next], 0).unwrap();
    assert_eq!(store.message(&format!("{}:n9", a.id)).unwrap().group, Group::Important);
}

#[test]
fn snoozed_mail_leaves_and_comes_back() {
    let store = Store::in_memory();
    let a = demo::install(&store).unwrap();
    let id = format!("{}:m5", a.id);
    let total = |v: &str| store.list(&ListQuery { view: v.into(), limit: 100, ..Default::default() }).unwrap().total;
    let inbox = total("inbox");
    store.snooze(&[id.clone()], now() - 1).unwrap();
    assert_eq!((total("inbox"), total("snoozed")), (inbox - 1, 1));
    assert_eq!(store.wake_snoozed().unwrap().len(), 1);
    assert_eq!((total("inbox"), total("snoozed")), (inbox, 0));
}

#[test]
fn a_conversation_shows_its_newest_message() {
    let store = Store::in_memory();
    let a = store.save_account(ProviderKind::Demo, "x@x.com", "", None).unwrap();
    let m = |id: &str, date: i64, unread: bool, starred: bool| RemoteMessage { remote_id: id.into(), thread_id: "t".into(), subject: id.into(), date, unread, starred, ..Default::default() };
    // Saved out of order, with two messages in the same second.
    store.save_messages(&a.id, &[m("newest-a", 300, false, false), m("old", 100, true, true), m("newest-b", 300, false, false), m("mid", 200, false, false)], 0).unwrap();
    store.save_messages(&a.id, &[RemoteMessage { remote_id: "other".into(), thread_id: "u".into(), date: 250, ..Default::default() }], 0).unwrap();
    let p = store.list(&ListQuery { view: "inbox".into(), limit: 10, ..Default::default() }).unwrap();
    assert_eq!(p.total, 2);
    let t = &p.items[0];
    assert_eq!((t.subject.as_str(), t.count, t.unread, t.starred), ("newest-b", 4, true, true));
}

/// Ten thousand messages have to stay quick to page through.
#[test]
fn a_large_mailbox_stays_fast() {
    let store = Store::in_memory();
    let a = store.save_account(ProviderKind::Demo, "big@x.com", "", None).unwrap();
    let many: Vec<RemoteMessage> = (0..10_000)
        .map(|i| RemoteMessage { remote_id: i.to_string(), thread_id: (i / 2).to_string(), from: Person { name: format!("P{}", i % 300), email: format!("p{}@x.com", i % 300) }, subject: format!("Subject {i}"), text: "A short message body for searching.".into(), date: 1_700_000_000 + i, unread: i % 3 == 0, ..Default::default() })
        .collect();
    store.save_messages(&a.id, &many, 0).unwrap();
    let t = std::time::Instant::now();
    let p = store.list(&ListQuery { view: "inbox".into(), offset: 4000, limit: 100, ..Default::default() }).unwrap();
    let list = t.elapsed();
    let t = std::time::Instant::now();
    store.counts().unwrap();
    println!("list {list:?}, counts {:?}", t.elapsed());
    assert_eq!((p.total, p.items.len()), (5000, 100));
    assert!(list.as_millis() < 700);
}

/// Not a test: fills a database with 10,000 messages for measuring the real app.
/// `MAILY_DATA=<folder> cargo test seed_large_mailbox -- --ignored`
#[test]
#[ignore]
fn seed_large_mailbox() {
    let store = Store::open(&std::path::Path::new(&std::env::var("MAILY_DATA").unwrap()).join("maily.db")).unwrap();
    let a = store.save_account(ProviderKind::Demo, "large@maily.demo", "", None).unwrap();
    let many: Vec<RemoteMessage> = (0..10_000)
        .map(|i| RemoteMessage {
            remote_id: i.to_string(),
            thread_id: i.to_string(),
            from: Person { name: format!("Person {}", i % 300), email: format!("p{}@example.com", i % 300) },
            to: vec![Person { name: "".into(), email: "large@maily.demo".into() }],
            subject: format!("Message number {i}"),
            text: "Could you look at the notes before Thursday? The second part still needs a decision, and the budget is $1,200.".repeat(6),
            date: now() - i * 600,
            unread: i % 3 == 0,
            ..Default::default()
        })
        .collect();
    store.save_messages(&a.id, &many, 0).unwrap();
}
