//! Just enough IMAP and SMTP to talk to Gmail with an app password.

use crate::error::{Error, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;

trait Pipe: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Pipe for T {}

/// No answer may be larger than this, whatever the server announces.
const MAX_LITERAL: usize = 60_000_000;

fn broken() -> Error {
    Error::Offline
}

struct Line {
    pipe: Box<dyn Pipe>,
    buf: Vec<u8>,
    at: usize,
}

impl Line {
    /// `tls://host:port`. Tests also use `tcp://`, which release builds refuse.
    async fn connect(address: &str) -> Result<Self> {
        let (scheme, rest) = address.split_once("://").ok_or_else(broken)?;
        let host = rest.split(':').next().unwrap_or_default();
        let tcp = tokio::time::timeout(Duration::from_secs(15), TcpStream::connect(rest)).await.map_err(|_| broken())?.map_err(|_| broken())?;
        let pipe: Box<dyn Pipe> = match scheme {
            "tls" => {
                let tls = tokio_native_tls::native_tls::TlsConnector::new().map_err(|_| broken())?;
                Box::new(tokio_native_tls::TlsConnector::from(tls).connect(host, tcp).await.map_err(|_| broken())?)
            }
            #[cfg(test)]
            "tcp" => Box::new(tcp),
            _ => return Err(broken()),
        };
        Ok(Self { pipe, buf: vec![], at: 0 })
    }

    async fn fill(&mut self) -> Result<()> {
        if self.at > 0 {
            self.buf.drain(..self.at);
            self.at = 0;
        }
        let mut chunk = vec![0u8; 32 * 1024];
        let n = tokio::time::timeout(Duration::from_secs(60), self.pipe.read(&mut chunk)).await.map_err(|_| broken())?.map_err(|_| broken())?;
        if n == 0 {
            return Err(broken());
        }
        self.buf.extend_from_slice(&chunk[..n]);
        Ok(())
    }

    /// One line without its line ending.
    async fn line(&mut self) -> Result<Vec<u8>> {
        let mut seen = 0;
        loop {
            if let Some(i) = self.buf[self.at + seen..].iter().position(|b| *b == b'\n') {
                let end = self.at + seen + i;
                let line = self.buf[self.at..end].strip_suffix(b"\r").unwrap_or(&self.buf[self.at..end]).to_vec();
                self.at = end + 1;
                return Ok(line);
            }
            seen = self.buf.len() - self.at;
            if seen > MAX_LITERAL {
                return Err(broken());
            }
            self.fill().await?;
        }
    }

    async fn exact(&mut self, n: usize) -> Result<Vec<u8>> {
        while self.buf.len() - self.at < n {
            self.fill().await?;
        }
        let out = self.buf[self.at..self.at + n].to_vec();
        self.at += n;
        Ok(out)
    }

    async fn write(&mut self, bytes: &[u8]) -> Result<()> {
        let all = async {
            self.pipe.write_all(bytes).await?;
            self.pipe.flush().await
        };
        tokio::time::timeout(Duration::from_secs(300), all).await.map_err(|_| broken())?.map_err(|_| broken())
    }
}

// ---- IMAP ----

/// A piece of an IMAP answer.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Nil,
    /// Atoms, quoted strings and literals. IMAP uses them interchangeably.
    Text(Vec<u8>),
    List(Vec<Value>),
}

impl Value {
    pub fn str(&self) -> String {
        match self {
            Self::Text(t) => String::from_utf8_lossy(t).into_owned(),
            _ => String::new(),
        }
    }
    pub fn bytes(&self) -> &[u8] {
        match self {
            Self::Text(t) => t,
            _ => &[],
        }
    }
    pub fn list(&self) -> &[Value] {
        match self {
            Self::List(l) => l,
            _ => &[],
        }
    }
    pub fn num(&self) -> u64 {
        self.str().parse().unwrap_or(0)
    }
    /// The value after a name in a flat list of names and values.
    pub fn get(&self, name: &str) -> &Value {
        let l = self.list();
        l.chunks(2).find(|c| c[0].str().eq_ignore_ascii_case(name)).and_then(|c| c.get(1)).unwrap_or(&Value::Nil)
    }
}

/// Reads all values in an answer whose literals are still in place as `{n}\r\n<n bytes>`.
pub fn parse(raw: &[u8]) -> Vec<Value> {
    let mut at = 0;
    values(raw, &mut at, 0)
}

fn values(raw: &[u8], at: &mut usize, depth: usize) -> Vec<Value> {
    let mut out = vec![];
    while let Some(&c) = raw.get(*at) {
        match c {
            b' ' | b'\r' | b'\n' => *at += 1,
            b')' => {
                *at += 1;
                if depth > 0 {
                    return out;
                }
            }
            b'(' => {
                *at += 1;
                // Nesting this deep is an attack, not an email.
                if depth > 60 {
                    *at = raw.len();
                    return out;
                }
                out.push(Value::List(values(raw, at, depth + 1)));
            }
            b'"' => {
                *at += 1;
                let mut s = vec![];
                while let Some(&c) = raw.get(*at) {
                    *at += 1;
                    match c {
                        b'"' => break,
                        b'\\' => {
                            if let Some(&n) = raw.get(*at) {
                                s.push(n);
                                *at += 1;
                            }
                        }
                        c => s.push(c),
                    }
                }
                out.push(Value::Text(s));
            }
            b'{' => {
                let end = raw[*at..].iter().position(|b| *b == b'\n').map_or(raw.len(), |i| *at + i + 1);
                let n = literal_size(&raw[*at..end]).unwrap_or(0);
                let stop = (end + n).min(raw.len());
                out.push(Value::Text(raw[end.min(stop)..stop].to_vec()));
                *at = stop;
            }
            _ => {
                let start = *at;
                let mut bracket = false;
                while let Some(&c) = raw.get(*at) {
                    match c {
                        b'[' => bracket = true,
                        b']' => bracket = false,
                        b' ' | b'(' | b')' | b'"' | b'\r' | b'\n' if !bracket => break,
                        _ => {}
                    }
                    *at += 1;
                }
                let atom = &raw[start..*at];
                out.push(if atom.eq_ignore_ascii_case(b"NIL") { Value::Nil } else { Value::Text(atom.to_vec()) });
            }
        }
    }
    out
}

/// The `n` of a line ending in `{n}`.
fn literal_size(line: &[u8]) -> Option<usize> {
    let line = line.trim_ascii_end();
    let inner = line.strip_suffix(b"}")?;
    let open = inner.iter().rposition(|b| *b == b'{')?;
    std::str::from_utf8(&inner[open + 1..]).ok()?.trim_end_matches('+').parse().ok()
}

pub fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace(|c: char| c.is_control(), " ").replace('\\', "\\\\").replace('"', "\\\""))
}

/// A signed-in IMAP connection.
pub struct Imap {
    line: Line,
    tag: u32,
    pub selected: String,
    pub all: String,
    pub trash: String,
}

/// What the server says about a mailbox when it is opened.
#[derive(Debug, Clone, Default)]
pub struct Opened {
    pub validity: u64,
    pub next: u64,
    pub modseq: u64,
    pub exists: u64,
}

impl Imap {
    pub async fn sign_in(address: &str, email: &str, password: &str) -> Result<Self> {
        let mut line = Line::connect(address).await?;
        line.line().await?;
        let mut me = Self { line, tag: 0, selected: String::new(), all: String::new(), trash: String::new() };
        match me.command(&format!("LOGIN {} {}", quote(email), quote(password))).await {
            Ok(_) => {}
            // Only a refused password means signing in again; an outage or a pause does not.
            Err(Error::Api { status: 400, message }) if ["AUTHENTICATIONFAILED", "INVALID CREDENTIALS", "PASSWORD REQUIRED", "WEB LOGIN"].iter().any(|w| message.to_uppercase().contains(w)) => {
                return Err(Error::Reauth)
            }
            Err(e) => return Err(e),
        }
        // Folder names depend on the account's language, so they are found by their purpose.
        for l in me.command("LIST \"\" \"*\"").await? {
            let v = parse(&l);
            if v.len() < 4 || !v[0].str().eq_ignore_ascii_case("LIST") {
                continue;
            }
            for flag in v[1].list() {
                match flag.str().to_lowercase().as_str() {
                    "\\all" => me.all = v[3].str(),
                    "\\trash" => me.trash = v[3].str(),
                    _ => {}
                }
            }
        }
        if me.all.is_empty() || me.trash.is_empty() {
            return Err(Error::user("Gmail is hiding a folder that Maily needs. In Gmail on the web, open Settings, Labels, and tick \"Show in IMAP\" for All Mail and Trash."));
        }
        Ok(me)
    }

    /// Runs a command and returns its untagged answers, without the leading `* `.
    pub async fn command(&mut self, command: &str) -> Result<Vec<Vec<u8>>> {
        self.run(command, None).await
    }

    async fn run(&mut self, command: &str, literal: Option<&[u8]>) -> Result<Vec<Vec<u8>>> {
        self.tag += 1;
        let tag = format!("m{}", self.tag);
        let size = literal.map(|l| format!(" {{{}}}", l.len())).unwrap_or_default();
        self.line.write(format!("{tag} {command}{size}\r\n").as_bytes()).await?;
        let mut literal = literal;
        let mut out = vec![];
        loop {
            let mut answer = self.line.line().await?;
            while let Some(n) = literal_size(&answer) {
                if n > MAX_LITERAL {
                    return Err(broken());
                }
                answer.extend_from_slice(b"\r\n");
                answer.extend(self.line.exact(n).await?);
                answer.extend(self.line.line().await?);
            }
            if answer.starts_with(b"+") {
                if let Some(l) = literal.take() {
                    self.line.write(&[l, b"\r\n"].concat()).await?;
                }
            } else if let Some(rest) = answer.strip_prefix(b"* ") {
                if rest.starts_with(b"BYE") {
                    return Err(broken());
                }
                out.push(rest.to_vec());
            } else if let Some(rest) = answer.strip_prefix(format!("{tag} ").as_bytes()) {
                if rest.starts_with(b"OK") {
                    return Ok(out);
                }
                let text = String::from_utf8_lossy(rest).into_owned();
                // Gmail pauses accounts that ask for too much. That passes by itself.
                let status = if text.to_uppercase().contains("OVERQUOTA") || text.contains("THROTTLED") || text.contains("UNAVAILABLE") { 429 } else { 400 };
                return Err(Error::Api { status, message: text });
            }
        }
    }

    pub async fn open(&mut self, folder: &str) -> Result<Opened> {
        self.selected.clear();
        let mut o = Opened::default();
        for l in self.command(&format!("SELECT {} (CONDSTORE)", quote(folder))).await? {
            let s = String::from_utf8_lossy(&l).into_owned();
            let code = |name: &str| s.split_once(&format!("[{name} ")).and_then(|(_, r)| r.split(']').next()).and_then(|n| n.trim().parse::<u64>().ok());
            if let Some(n) = code("UIDVALIDITY") {
                o.validity = n;
            } else if let Some(n) = code("UIDNEXT") {
                o.next = n;
            } else if let Some(n) = code("HIGHESTMODSEQ") {
                o.modseq = n;
            } else if let Some(n) = s.strip_suffix(" EXISTS") {
                o.exists = n.trim().parse().unwrap_or(0);
            }
        }
        self.selected = folder.to_string();
        Ok(o)
    }

    pub async fn ensure(&mut self, folder: &str) -> Result<()> {
        if self.selected != folder {
            self.open(folder).await?;
        }
        Ok(())
    }

    pub async fn search(&mut self, what: &str) -> Result<Vec<u32>> {
        let answer = self.command(&format!("UID SEARCH {what}")).await?;
        Ok(Self::uids(answer))
    }

    /// Searches with Gmail's own search language, in any script.
    pub async fn search_gmail(&mut self, query: &str) -> Result<Vec<u32>> {
        let answer = self.run("UID SEARCH CHARSET UTF-8 X-GM-RAW", Some(query.replace(['\r', '\n'], " ").as_bytes())).await?;
        Ok(Self::uids(answer))
    }

    fn uids(answer: Vec<Vec<u8>>) -> Vec<u32> {
        let mut out = vec![];
        for l in answer {
            if let Some(rest) = l.strip_prefix(b"SEARCH") {
                out.extend(String::from_utf8_lossy(rest).split_whitespace().map_while(|n| n.parse::<u32>().ok()));
            }
        }
        out.sort_unstable();
        out
    }

    /// The attribute list of each message in the answer.
    pub async fn fetch(&mut self, set: &str, what: &str) -> Result<Vec<Value>> {
        Ok(self
            .command(&format!("UID FETCH {set} {what}"))
            .await?
            .iter()
            .filter_map(|l| {
                let mut v = parse(l);
                (v.len() >= 3 && v[1].str().eq_ignore_ascii_case("FETCH")).then(|| v.swap_remove(2))
            })
            .collect())
    }
}

// ---- SMTP ----

async fn answer(line: &mut Line) -> Result<(u16, String)> {
    let mut text = String::new();
    loop {
        let l = String::from_utf8_lossy(&line.line().await?).into_owned();
        let code = l.get(..3).and_then(|c| c.parse().ok()).ok_or_else(broken)?;
        text.push_str(l.get(4..).unwrap_or_default());
        text.push(' ');
        if l.as_bytes().get(3) != Some(&b'-') {
            return Ok((code, text.trim().to_string()));
        }
    }
}

async fn step(line: &mut Line, command: &str, want: u16) -> Result<()> {
    line.write(format!("{command}\r\n").as_bytes()).await?;
    let (code, text) = answer(line).await?;
    match code {
        c if c / 100 == want => Ok(()),
        // "Try again later", and nothing has been sent yet.
        c if c / 100 == 4 => Err(Error::Offline),
        534 | 535 => Err(Error::Reauth),
        _ => Err(Error::user(format!("Gmail didn't accept the message: {text}"))),
    }
}

/// Hands a message to the server. [`Error::Offline`] always means that it was not sent.
pub async fn submit(address: &str, email: &str, password: &str, to: &[String], mime: &[u8]) -> Result<()> {
    if to.is_empty() || to.iter().chain([&email.to_string()]).any(|a| a.contains(['<', '>', '\r', '\n', ' '])) {
        return Err(Error::user("One of the addresses can't be used."));
    }
    let mut line = Line::connect(address).await?;
    if answer(&mut line).await?.0 != 220 {
        return Err(Error::Offline);
    }
    // Not this computer's name.
    step(&mut line, "EHLO [127.0.0.1]", 2).await?;
    step(&mut line, &format!("AUTH PLAIN {}", STANDARD.encode(format!("\0{email}\0{password}"))), 2).await?;
    step(&mut line, &format!("MAIL FROM:<{email}>"), 2).await?;
    for t in to {
        step(&mut line, &format!("RCPT TO:<{t}>"), 2).await?;
    }
    step(&mut line, "DATA", 3).await?;
    let unclear = |_| Error::user("The connection dropped while the message was being sent.");
    line.write(&dotted(&without_bcc(mime))).await.map_err(unclear)?;
    let (code, text) = answer(&mut line).await.map_err(unclear)?;
    if code / 100 != 2 {
        return Err(Error::user(format!("Gmail didn't accept the message: {text}")));
    }
    let _ = line.write(b"QUIT\r\n").await;
    Ok(())
}

/// Hidden recipients are named to the server only. The header must not travel with the message.
fn without_bcc(mime: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(mime.len());
    let (mut head, mut skipping) = (true, false);
    for l in mime.split_inclusive(|b| *b == b'\n') {
        if head {
            if l == b"\r\n" || l == b"\n" {
                head = false;
            } else if !l.starts_with(b" ") && !l.starts_with(b"\t") {
                skipping = l.len() >= 4 && l[..4].eq_ignore_ascii_case(b"bcc:");
            }
            if head && skipping {
                continue;
            }
        }
        out.extend_from_slice(l);
    }
    out
}

/// Ends every line with CRLF, protects lines that start with a dot, and adds the closing dot.
fn dotted(mime: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(mime.len() + 64);
    for l in mime.split_inclusive(|b| *b == b'\n') {
        if l.starts_with(b".") {
            out.push(b'.');
        }
        let l = l.strip_suffix(b"\n").unwrap_or(l);
        out.extend_from_slice(l.strip_suffix(b"\r").unwrap_or(l));
        out.extend_from_slice(b"\r\n");
    }
    out.extend_from_slice(b".\r\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_nested_answers_with_literals() {
        let v = parse(b"12 FETCH (UID 7 FLAGS (\\Seen \\Flagged) X-GM-LABELS (\"\\\\Inbox\" \"My \\\"label\\\"\") BODY[] {5}\r\na)\"(b X NIL)");
        assert_eq!(v[0].num(), 12);
        let m = &v[2];
        assert_eq!(m.get("uid").num(), 7);
        assert_eq!(m.get("FLAGS").list()[1].str(), "\\Flagged");
        assert_eq!(m.get("X-GM-LABELS").list()[0].str(), "\\Inbox");
        assert_eq!(m.get("X-GM-LABELS").list()[1].str(), "My \"label\"");
        assert_eq!(m.get("BODY[]").bytes(), b"a)\"(b");
        assert_eq!(m.get("X"), &Value::Nil);
    }

    #[test]
    fn survives_nonsense() {
        for s in ["(((", ")))", "\"open", "{9999999999}\r\nx", "{5}\r\nab", "BODY[HEADER", ""] {
            parse(s.as_bytes());
        }
        parse("(".repeat(100_000).as_bytes());
        assert_eq!(quote("a\"b\\c\r\nd"), "\"a\\\"b\\\\c  d\"");
    }

    #[test]
    fn hides_bcc_and_protects_dots() {
        let out = String::from_utf8(dotted(&without_bcc(b"To: a@b.c\r\nBcc: <x@y.z>,\r\n <q@y.z>\r\nSubject: s\r\n\r\nBcc: stays\n.dot"))).unwrap();
        assert_eq!(out, "To: a@b.c\r\nSubject: s\r\n\r\nBcc: stays\r\n..dot\r\n.\r\n");
    }
}
