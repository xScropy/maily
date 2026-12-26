//! Signing in through the normal browser, and keeping tokens fresh and encrypted.

pub mod vault;

use crate::error::{Error, Result};
use crate::model::*;
use crate::providers::wire::Imap;
use crate::store::Store;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use reqwest::{Client, RequestBuilder, Response, StatusCode};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const GOOGLE_SCOPES: &str = "https://www.googleapis.com/auth/gmail.modify https://www.googleapis.com/auth/calendar.events https://www.googleapis.com/auth/meetings.space.created";
const MICROSOFT_SCOPES: &str = "offline_access User.Read Mail.ReadWrite Mail.Send";

/// Where each service lives. Tests point these at a local server.
#[derive(Clone)]
pub struct Endpoints {
    pub google_auth: String,
    pub google_token: String,
    pub gmail: String,
    pub gmail_upload: String,
    pub calendar: String,
    pub meet: String,
    pub ms_auth: String,
    pub ms_token: String,
    pub graph: String,
    pub imap: String,
    pub smtp: String,
}

impl Default for Endpoints {
    fn default() -> Self {
        Self {
            google_auth: "https://accounts.google.com/o/oauth2/v2/auth".into(),
            google_token: "https://oauth2.googleapis.com/token".into(),
            gmail: "https://gmail.googleapis.com/gmail/v1/users/me".into(),
            gmail_upload: "https://gmail.googleapis.com/upload/gmail/v1/users/me".into(),
            calendar: "https://www.googleapis.com/calendar/v3".into(),
            meet: "https://meet.googleapis.com/v2".into(),
            ms_auth: "https://login.microsoftonline.com/common/oauth2/v2.0/authorize".into(),
            ms_token: "https://login.microsoftonline.com/common/oauth2/v2.0/token".into(),
            graph: "https://graph.microsoft.com/v1.0".into(),
            imap: "tls://imap.gmail.com:993".into(),
            smtp: "tls://smtp.gmail.com:465".into(),
        }
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct AppId {
    pub client_id: String,
    #[serde(default)]
    pub client_secret: String,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Tokens {
    pub access: String,
    pub refresh: String,
    pub expires: i64,
}

#[derive(Deserialize)]
struct TokenReply {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: i64,
    #[serde(default)]
    scope: String,
}

/// All traffic to mail services goes through here.
pub struct Net {
    pub client: Client,
    pub at: Endpoints,
    store: Arc<Store>,
    tokens: tokio::sync::Mutex<HashMap<String, Tokens>>,
    /// Idle Gmail connections, one per account.
    pub imap: std::sync::Mutex<HashMap<String, (Imap, std::time::Instant)>>,
}

fn random_bytes<const N: usize>() -> [u8; N] {
    let mut b = [0u8; N];
    getrandom::fill(&mut b).expect("Windows random number generator");
    b
}

pub fn random_id() -> String {
    URL_SAFE_NO_PAD.encode(random_bytes::<16>())
}

impl Net {
    pub fn new(store: Arc<Store>, at: Endpoints) -> Result<Self> {
        let client = Client::builder()
            .user_agent(concat!("Maily/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(90))
            .build()?;
        Ok(Self { client, at, store, tokens: Default::default(), imap: Default::default() })
    }

    // ---- app IDs ----

    pub fn app_id(&self, provider: ProviderKind) -> Result<Option<AppId>> {
        let Some(sealed) = self.store.setting_bytes(&format!("app-id.{}", provider.as_str()))? else { return Ok(None) };
        Ok(Some(serde_json::from_slice(&vault::open(&sealed)?)?))
    }

    pub fn save_app_id(&self, provider: ProviderKind, id: &AppId) -> Result<()> {
        self.store.set_setting_bytes(&format!("app-id.{}", provider.as_str()), &vault::seal(&serde_json::to_vec(id)?)?)
    }

    fn require_app_id(&self, provider: ProviderKind) -> Result<AppId> {
        self.app_id(provider)?.ok_or_else(|| {
            Error::user(match provider {
                ProviderKind::Google => "Add your Google app ID in Settings first.",
                _ => "Add your Microsoft app ID in Settings first.",
            })
        })
    }

    // ---- signing in ----

    /// Opens the browser, waits for the answer and stores the new account.
    pub async fn sign_in(&self, provider: ProviderKind, open: impl FnOnce(&str) -> Result<()>) -> Result<Account> {
        let app = self.require_app_id(provider)?;
        let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
        let port = listener.local_addr()?.port();
        let verifier = URL_SAFE_NO_PAD.encode(random_bytes::<48>());
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        let state = random_id();
        let google = provider == ProviderKind::Google;
        // Google expects the loopback address, Microsoft ignores the port only for "localhost".
        let redirect = if google { format!("http://127.0.0.1:{port}") } else { format!("http://localhost:{port}") };
        let mut query = vec![
            ("client_id", app.client_id.as_str()),
            ("redirect_uri", &redirect),
            ("response_type", "code"),
            ("scope", if google { GOOGLE_SCOPES } else { MICROSOFT_SCOPES }),
            ("code_challenge", &challenge),
            ("code_challenge_method", "S256"),
            ("state", &state),
        ];
        if google {
            query.extend([("access_type", "offline"), ("prompt", "consent select_account")]);
        } else {
            query.push(("prompt", "select_account"));
        }
        let base = if google { &self.at.google_auth } else { &self.at.ms_auth };
        let url = url::Url::parse_with_params(base, &query).map_err(|e| Error::user(e.to_string()))?;
        open(url.as_str())?;

        let code = tokio::time::timeout(Duration::from_secs(300), wait_for_code(&listener, &state))
            .await
            .map_err(|_| Error::user("Sign-in timed out. Try adding the account again."))??;

        let mut form = vec![
            ("client_id", app.client_id.as_str()),
            ("code", &code),
            ("code_verifier", &verifier),
            ("grant_type", "authorization_code"),
            ("redirect_uri", &redirect),
        ];
        if google {
            form.push(("client_secret", &app.client_secret));
        }
        let reply = self.token_request(provider, &form).await?;
        if google && !reply.scope.contains("gmail.modify") {
            return Err(Error::user("Maily wasn't given access to Gmail. Try again and tick every box on Google's permission page."));
        }
        let tokens = Tokens {
            refresh: reply.refresh_token.ok_or_else(|| Error::user("The sign-in didn't include lasting access. Try again."))?,
            access: reply.access_token,
            expires: now() + reply.expires_in,
        };
        let (email, name) = self.who(provider, &tokens.access).await?;
        let account = self.store.save_account(provider, &email, &name, Some(&vault::seal(tokens.refresh.as_bytes())?))?;
        self.tokens.lock().await.insert(account.id.clone(), tokens);
        // Google's own sign-in replaces an app password for the same address.
        if google {
            if let Some(old) = self.store.accounts()?.into_iter().find(|a| a.provider == ProviderKind::Imap && a.email.eq_ignore_ascii_case(&email)) {
                self.imap.lock().unwrap().remove(&old.id);
                self.store.remove_account(&old.id)?;
            }
        }
        Ok(account)
    }

    async fn who(&self, provider: ProviderKind, access: &str) -> Result<(String, String)> {
        let get = |url: String| async move {
            let r = self.client.get(url).bearer_auth(access).send().await?;
            check(r).await?.json::<serde_json::Value>().await.map_err(Error::from)
        };
        let text = |v: &serde_json::Value| v.as_str().unwrap_or_default().to_string();
        if provider == ProviderKind::Google {
            let profile = get(format!("{}/profile", self.at.gmail)).await?;
            // The display name is a nicety; sign-in should not fail without it.
            let aliases = get(format!("{}/settings/sendAs", self.at.gmail)).await.unwrap_or_default();
            let name = aliases["sendAs"].as_array().and_then(|l| l.iter().find(|a| a["isPrimary"] == true)).map(|a| text(&a["displayName"]));
            Ok((text(&profile["emailAddress"]), name.unwrap_or_default()))
        } else {
            let me = get(format!("{}/me?$select=mail,userPrincipalName,displayName", self.at.graph)).await?;
            let email = [&me["mail"], &me["userPrincipalName"]].into_iter().map(text).find(|s| !s.is_empty());
            Ok((email.unwrap_or_default(), text(&me["displayName"])))
        }
    }

    async fn token_request(&self, provider: ProviderKind, form: &[(&str, &str)]) -> Result<TokenReply> {
        let url = if provider == ProviderKind::Google { &self.at.google_token } else { &self.at.ms_token };
        let r = self.client.post(url).form(form).send().await?;
        if r.status().is_success() {
            return Ok(r.json().await?);
        }
        let status = r.status().as_u16();
        let body: serde_json::Value = r.json().await.unwrap_or_default();
        Err(match body["error"].as_str().unwrap_or_default() {
            "invalid_grant" | "interaction_required" | "consent_required" => Error::Reauth,
            "invalid_client" | "unauthorized_client" => {
                Error::user("The app ID or secret in Settings wasn't accepted. Check that you copied both in full.")
            }
            other => Error::Api { status, message: format!("{other} {}", body["error_description"].as_str().unwrap_or_default()) },
        })
    }

    async fn access(&self, account: &Account, renew: bool) -> Result<String> {
        // Holding the lock while refreshing stops parallel requests from refreshing twice.
        let mut cache = self.tokens.lock().await;
        if let Some(t) = cache.get(&account.id) {
            if !renew && t.expires - 60 > now() {
                return Ok(t.access.clone());
            }
        }
        let sealed = self.store.token(&account.id)?.ok_or(Error::Reauth)?;
        // A token sealed under another Windows account cannot be opened.
        let refresh = String::from_utf8(vault::open(&sealed).map_err(|_| Error::Reauth)?).map_err(|_| Error::Reauth)?;
        let app = self.require_app_id(account.provider)?;
        let mut form = vec![("client_id", app.client_id.as_str()), ("refresh_token", &refresh), ("grant_type", "refresh_token")];
        if account.provider == ProviderKind::Google {
            form.push(("client_secret", &app.client_secret));
        } else {
            form.push(("scope", MICROSOFT_SCOPES));
        }
        let reply = self.token_request(account.provider, &form).await?;
        if let Some(new) = reply.refresh_token.as_ref().filter(|r| **r != refresh) {
            self.store.set_token(&account.id, &vault::seal(new.as_bytes())?)?;
        }
        let tokens = Tokens { access: reply.access_token, refresh: reply.refresh_token.unwrap_or(refresh), expires: now() + reply.expires_in };
        let access = tokens.access.clone();
        cache.insert(account.id.clone(), tokens);
        Ok(access)
    }

    /// The account's saved secret, still encrypted.
    pub fn sealed(&self, account: &str) -> Result<Option<Vec<u8>>> {
        self.store.token(account)
    }

    pub async fn forget(&self, account: &str) {
        self.tokens.lock().await.remove(account);
        self.imap.lock().unwrap().remove(account);
    }

    /// Sends a request as an account. Renews the token once if needed, and waits when told to slow down.
    pub async fn call(&self, account: &Account, build: impl Fn(&Client) -> RequestBuilder) -> Result<Response> {
        let mut renewed = false;
        let mut waits = 0;
        loop {
            let access = self.access(account, false).await?;
            let r = build(&self.client).bearer_auth(access).send().await?;
            let status = r.status();
            if status == StatusCode::UNAUTHORIZED && !renewed {
                renewed = true;
                self.access(account, true).await?;
                continue;
            }
            if status == StatusCode::UNAUTHORIZED {
                return Err(Error::Reauth);
            }
            if (status == StatusCode::TOO_MANY_REQUESTS || status == StatusCode::SERVICE_UNAVAILABLE) && waits < 4 {
                let asked = r.headers().get("retry-after").and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<f64>().ok());
                let wait = asked.unwrap_or(f64::from(1u32 << waits)).clamp(0.05, 60.0);
                waits += 1;
                tokio::time::sleep(Duration::from_secs_f64(wait)).await;
                continue;
            }
            return check(r).await;
        }
    }

    pub async fn json(&self, account: &Account, build: impl Fn(&Client) -> RequestBuilder) -> Result<serde_json::Value> {
        Ok(self.call(account, build).await?.json().await?)
    }
}

/// Turns an error response into an [`Error`] with the service's own explanation.
async fn check(r: Response) -> Result<Response> {
    if r.status().is_success() {
        return Ok(r);
    }
    let mut status = r.status().as_u16();
    let body: serde_json::Value = r.json().await.unwrap_or_default();
    let message = body["error"]["message"].as_str().unwrap_or("no details given").to_string();
    // Gmail reports rate limits as 403.
    let reason = body["error"]["errors"][0]["reason"].as_str().unwrap_or_default();
    if status == 403 && reason.to_lowercase().contains("ratelimit") {
        status = 429;
    }
    Err(Error::Api { status, message })
}

async fn wait_for_code(listener: &TcpListener, state: &str) -> Result<String> {
    loop {
        let (mut socket, _) = listener.accept().await?;
        let mut buf = vec![0u8; 8192];
        let Ok(Ok(n)) = tokio::time::timeout(Duration::from_secs(5), socket.read(&mut buf)).await else { continue };
        let request = String::from_utf8_lossy(&buf[..n]);
        let path = request.split_whitespace().nth(1).unwrap_or("/");
        let Ok(url) = url::Url::parse(&format!("http://localhost{path}")) else { continue };
        let params: HashMap<_, _> = url.query_pairs().into_owned().collect();
        let answer = if params.get("state").map(String::as_str) != Some(state) {
            // A favicon request, or something that did not come from our sign-in page.
            None
        } else if let Some(code) = params.get("code") {
            Some(Ok(code.clone()))
        } else {
            Some(Err(match params.get("error").map(String::as_str) {
                Some("access_denied") => Error::user("Sign-in was cancelled."),
                other => Error::user(format!("Sign-in didn't finish: {}", other.unwrap_or("no reason given"))),
            }))
        };
        let (line, title, text) = match &answer {
            Some(Ok(_)) => ("200 OK", "You're signed in", "You can close this tab and go back to Maily."),
            Some(Err(_)) => ("200 OK", "Sign-in didn't finish", "Close this tab and try again from Maily."),
            None => ("404 Not Found", "Nothing here", ""),
        };
        let page = format!("<!doctype html><meta charset=utf-8><title>{title}</title><body style=\"font:18px/1.5 system-ui;display:grid;place-content:center;height:90vh;text-align:center;background:#fbeee2;color:#3a2530\"><h1>{title}</h1><p>{text}</p>");
        let _ = socket
            .write_all(format!("HTTP/1.1 {line}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}", page.len()).as_bytes())
            .await;
        let _ = socket.shutdown().await;
        if let Some(a) = answer {
            return a;
        }
    }
}
