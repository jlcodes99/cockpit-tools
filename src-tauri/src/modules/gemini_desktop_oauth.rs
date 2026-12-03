use super::gemini_desktop_account::{self as accounts, Store};
use crate::models::gemini_desktop::{GeminiDesktopAccount, GeminiOAuthStartResponse};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use rand::{rngs::OsRng, RngCore};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    sync::LazyLock,
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::Mutex,
};
use tokio_util::sync::CancellationToken;
use url::Url;

const CLIENT_ID: &str = "839509190550-l232s7lupkp6f57818eshd7u4sl4920h.apps.googleusercontent.com";
// Installed desktop OAuth client configuration in Gemini 1.150.3.1601.
const CLIENT_SECRET: &str = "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";
const AUTH_URL: &str = "https://accounts.google.com/o/oauth2/auth";
const TOKEN_URL: &str = "https://www.googleapis.com/oauth2/v4/token";
const USERINFO_URL: &str = "https://www.googleapis.com/oauth2/v2/userinfo";
const TTL: Duration = Duration::from_secs(600);
const SCOPES: &str = concat!(
    "openid",
    " https://www.googleapis.com/auth/userinfo.email",
    " https://www.googleapis.com/auth/userinfo.profile",
    " https://www.googleapis.com/auth/assistant",
    " https://www.googleapis.com/auth/client_channel",
    " https://www.googleapis.com/auth/gemini",
    " https://www.googleapis.com/auth/calendar",
    " https://www.googleapis.com/auth/drive",
    " https://www.googleapis.com/auth/photos.image.readonly",
    " https://www.googleapis.com/auth/photospicker.mediaitems.readonly",
    " https://www.googleapis.com/auth/oauth_integrations",
    " https://www.googleapis.com/auth/experimentsandconfigs",
    " https://www.googleapis.com/auth/cclog",
    " https://www.googleapis.com/auth/supportcontent",
    " https://www.googleapis.com/auth/mobile_user_preferences",
    " https://www.googleapis.com/auth/notifications",
    " https://www.googleapis.com/auth/cloud-platform",
    " https://www.googleapis.com/auth/aicode",
);

static SESSIONS: LazyLock<Mutex<HashMap<String, Session>>> = LazyLock::new(Default::default);

struct Session {
    info: GeminiOAuthStartResponse,
    state: String,
    verifier: String,
    deadline: Instant,
    stop_listener: CancellationToken,
    phase: Phase,
}

enum Phase {
    Waiting,
    Ready(String),
    Exchanging,
    Completed(GeminiDesktopAccount),
    Failed(String),
}

#[cfg(test)]
#[derive(serde::Serialize)]
pub struct GeminiOAuthPoll {
    pub status: &'static str,
    pub account: Option<GeminiDesktopAccount>,
    pub error: Option<String>,
    pub expires_at: i64,
}

#[derive(Deserialize)]
pub(super) struct OAuthTokens {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub id_token: Option<String>,
    pub expires_in: i64,
    pub scope: Option<String>,
}

#[derive(Default, Deserialize)]
pub(super) struct Identity {
    #[serde(alias = "sub", alias = "id")]
    pub gaia_id: Option<String>,
    pub email: Option<String>,
    pub name: Option<String>,
    pub picture: Option<String>,
    pub hd: Option<String>,
}

pub(super) fn default_scopes() -> Vec<String> {
    SCOPES.split_whitespace().map(str::to_owned).collect()
}

pub(super) fn default_client_id() -> &'static str {
    CLIENT_ID
}

pub(super) async fn client(account_id: Option<&str>) -> Result<reqwest::Client, String> {
    use super::tray_layout::PLATFORM_GEMINI_DESKTOP;
    let proxy = match account_id {
        Some(id) => super::platform_account_proxy::url(PLATFORM_GEMINI_DESKTOP, id).await?,
        None => None,
    };
    crate::utils::http::create_platform_client_with_proxy(
        PLATFORM_GEMINI_DESKTOP,
        15,
        proxy.as_deref(),
    )
}

fn random_value() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    OsRng
        .try_fill_bytes(&mut bytes)
        .map_err(|_| "GEMINI_OAUTH_RANDOM_UNAVAILABLE")?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

pub(crate) async fn start(
    target_account_id: Option<String>,
    login_hint: Option<String>,
) -> Result<GeminiOAuthStartResponse, String> {
    let target = match &target_account_id {
        Some(id) => {
            let id = id.clone();
            Some(accounts::blocking(move |store| store.summary(&id)).await?)
        }
        None => None,
    };
    let login_hint = target.and_then(|account| account.email).or(login_hint);
    let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .await
        .map_err(|_| "GEMINI_OAUTH_LOOPBACK_UNAVAILABLE")?;
    let callback_url = format!(
        "http://{}",
        listener
            .local_addr()
            .map_err(|_| "GEMINI_OAUTH_LOOPBACK_UNAVAILABLE")?
    );
    let login_id = uuid::Uuid::new_v4().to_string();
    let state = random_value()?;
    let verifier = random_value()?;
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let mut url = Url::parse(AUTH_URL).expect("constant Gemini OAuth URL");
    url.query_pairs_mut().extend_pairs([
        ("client_id", CLIENT_ID),
        ("redirect_uri", &callback_url),
        ("response_type", "code"),
        ("scope", SCOPES),
        ("access_type", "offline"),
        ("prompt", "consent"),
        ("code_challenge", &challenge),
        ("code_challenge_method", "S256"),
        ("state", &state),
    ]);
    if let Some(hint) = &login_hint {
        url.query_pairs_mut().append_pair("login_hint", hint);
    }
    let info = GeminiOAuthStartResponse {
        login_id: login_id.clone(),
        auth_url: url.into(),
        callback_url,
        expires_at: chrono::Utc::now().timestamp() + TTL.as_secs() as i64,
        target_account_id,
        login_hint,
    };
    let stop_listener = CancellationToken::new();
    {
        let mut sessions = SESSIONS.lock().await;
        if sessions.len() >= 16 {
            return Err("GEMINI_OAUTH_TOO_MANY_SESSIONS".into());
        }
        if info.target_account_id.is_some()
            && sessions.values().any(|session| {
                session.info.target_account_id == info.target_account_id
                    && matches!(
                        session.phase,
                        Phase::Waiting | Phase::Ready(_) | Phase::Exchanging
                    )
            })
        {
            return Err("GEMINI_OAUTH_TARGET_BUSY".into());
        }
        sessions.insert(
            login_id.clone(),
            Session {
                info: info.clone(),
                state,
                verifier,
                deadline: Instant::now() + TTL,
                stop_listener: stop_listener.clone(),
                phase: Phase::Waiting,
            },
        );
    }
    let listener_login_id = login_id.clone();
    tokio::spawn(async move {
        tokio::select! {
            _ = stop_listener.cancelled() => {}
            _ = listen(listener, &listener_login_id) => {}
        }
    });
    tokio::spawn(async move {
        tokio::time::sleep(TTL).await;
        let mut sessions = SESSIONS.lock().await;
        if let Some(session) = sessions.remove(&login_id) {
            session.stop_listener.cancel();
        }
    });
    Ok(info)
}

async fn listen(listener: TcpListener, login_id: &str) {
    while let Ok((mut stream, _)) = listener.accept().await {
        let response =
            tokio::time::timeout(Duration::from_secs(2), read_request(&mut stream)).await;
        let Ok(Ok(target)) = response else { continue };
        let result = submit(login_id, &target, CallbackSource::Loopback).await;
        let (status, body) = if result.is_ok() {
            (
                "200 OK",
                "Return to Cockpit Tools to complete Gemini sign-in.",
            )
        } else {
            (
                "400 Bad Request",
                "Invalid or expired Gemini sign-in callback.",
            )
        };
        let response = format!(
            "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = tokio::time::timeout(
            Duration::from_secs(1),
            stream.write_all(response.as_bytes()),
        )
        .await;
        if result.is_ok() {
            return;
        }
    }
}

async fn read_request(stream: &mut TcpStream) -> Result<String, String> {
    let mut request = Vec::new();
    let mut buffer = [0; 512];
    while request.len() < 8192 {
        let length = stream
            .read(&mut buffer)
            .await
            .map_err(|_| "GEMINI_OAUTH_BAD_CALLBACK")?;
        if length == 0 {
            break;
        }
        request.extend_from_slice(&buffer[..length]);
        if request.windows(4).any(|part| part == b"\r\n\r\n") {
            let end = request
                .windows(2)
                .position(|pair| pair == b"\r\n")
                .ok_or("GEMINI_OAUTH_BAD_CALLBACK")?;
            let line =
                std::str::from_utf8(&request[..end]).map_err(|_| "GEMINI_OAUTH_BAD_CALLBACK")?;
            let mut parts = line.split_whitespace();
            if let (Some("GET"), Some(path), Some("HTTP/1.1" | "HTTP/1.0"), None) =
                (parts.next(), parts.next(), parts.next(), parts.next())
            {
                if path.starts_with("/?") {
                    return Ok(path.to_owned());
                }
            }
            break;
        }
    }
    Err("GEMINI_OAUTH_BAD_CALLBACK".into())
}

enum CallbackSource {
    Loopback,
    Manual,
}

enum Callback {
    Code(String),
    Denied,
}

fn parse_callback(
    session: &Session,
    value: &str,
    source: CallbackSource,
) -> Result<Callback, String> {
    let value = value.trim();
    if value.is_empty() || value.len() > 8192 {
        return Err("GEMINI_OAUTH_BAD_CALLBACK".into());
    }
    let url = match source {
        CallbackSource::Loopback => Url::parse(&format!("{}{}", session.info.callback_url, value)),
        CallbackSource::Manual if !value.contains("://") => {
            if value
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '/' | '-' | '_' | '.' | '~'))
            {
                return Ok(Callback::Code(value.to_owned()));
            }
            return Err("GEMINI_OAUTH_BAD_CALLBACK".into());
        }
        CallbackSource::Manual => Url::parse(value),
    }
    .map_err(|_| "GEMINI_OAUTH_BAD_CALLBACK")?;
    if url.fragment().is_some()
        || url.path() != "/"
        || url.origin().ascii_serialization() != session.info.callback_url
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err("GEMINI_OAUTH_WRONG_REDIRECT".into());
    }
    let (mut state, mut code, mut error) = (None, None, None);
    for (key, value) in url.query_pairs() {
        let field = match key.as_ref() {
            "state" => &mut state,
            "code" => &mut code,
            "error" => &mut error,
            _ => continue,
        };
        if field.replace(value).is_some() {
            return Err("GEMINI_OAUTH_BAD_CALLBACK".into());
        }
    }
    if state.as_deref() != Some(&session.state) {
        return Err("GEMINI_OAUTH_STATE_MISMATCH".into());
    }
    match (code, error) {
        (Some(code), None) if !code.is_empty() => Ok(Callback::Code(code.into_owned())),
        (None, Some(_)) => Ok(Callback::Denied),
        _ => Err("GEMINI_OAUTH_BAD_CALLBACK".into()),
    }
}

async fn submit(login_id: &str, value: &str, source: CallbackSource) -> Result<(), String> {
    let mut sessions = SESSIONS.lock().await;
    let session = active_session(&mut sessions, login_id)?;
    if !matches!(session.phase, Phase::Waiting) {
        return Err("GEMINI_OAUTH_CALLBACK_ALREADY_RECEIVED".into());
    }
    let manual = matches!(source, CallbackSource::Manual);
    session.phase = match parse_callback(session, value, source)? {
        Callback::Code(code) => Phase::Ready(code),
        Callback::Denied => Phase::Failed("GEMINI_OAUTH_DENIED".into()),
    };
    if manual {
        session.stop_listener.cancel();
    }
    Ok(())
}

pub(crate) async fn submit_callback(login_id: &str, callback: &str) -> Result<(), String> {
    submit(login_id, callback, CallbackSource::Manual).await
}

fn active_session<'a>(
    sessions: &'a mut HashMap<String, Session>,
    login_id: &str,
) -> Result<&'a mut Session, String> {
    sessions
        .get_mut(login_id)
        .filter(|session| session.deadline > Instant::now())
        .ok_or_else(|| "GEMINI_OAUTH_SESSION_EXPIRED".into())
}

pub(crate) async fn pending() -> Option<GeminiOAuthStartResponse> {
    let sessions = SESSIONS.lock().await;
    sessions
        .values()
        .filter(|session| {
            session.deadline > Instant::now()
                && matches!(
                    session.phase,
                    Phase::Waiting | Phase::Ready(_) | Phase::Exchanging
                )
        })
        .max_by_key(|session| session.deadline)
        .map(|session| session.info.clone())
}

#[cfg(test)]
async fn peek(login_id: &str) -> Result<GeminiOAuthPoll, String> {
    let mut sessions = SESSIONS.lock().await;
    let session = active_session(&mut sessions, login_id)?;
    let (status, account, error) = match &session.phase {
        Phase::Waiting => ("waiting", None, None),
        Phase::Ready(_) => ("ready", None, None),
        Phase::Exchanging => ("exchanging", None, None),
        Phase::Completed(account) => ("completed", Some(account.clone()), None),
        Phase::Failed(error) => ("failed", None, Some(error.clone())),
    };
    Ok(GeminiOAuthPoll {
        status,
        account,
        error,
        expires_at: session.info.expires_at,
    })
}

pub(crate) async fn cancel(login_id: &str) -> Result<(), String> {
    let mut sessions = SESSIONS.lock().await;
    if sessions
        .get(login_id)
        .is_some_and(|session| matches!(session.phase, Phase::Exchanging))
    {
        return Err("GEMINI_OAUTH_EXCHANGE_IN_PROGRESS".into());
    }
    if let Some(session) = sessions.remove(login_id) {
        session.stop_listener.cancel();
    }
    Ok(())
}

pub(crate) async fn complete(login_id: &str) -> Result<GeminiDesktopAccount, String> {
    let (code, verifier, info, deadline) = {
        let mut sessions = SESSIONS.lock().await;
        let session = active_session(&mut sessions, login_id)?;
        let code = match &session.phase {
            Phase::Ready(code) => code.clone(),
            Phase::Completed(account) => return Ok(account.clone()),
            Phase::Failed(error) => return Err(error.clone()),
            Phase::Waiting => return Err("GEMINI_OAUTH_CALLBACK_PENDING".into()),
            Phase::Exchanging => return Err("GEMINI_OAUTH_EXCHANGE_IN_PROGRESS".into()),
        };
        session.phase = Phase::Exchanging;
        (
            code,
            session.verifier.clone(),
            session.info.clone(),
            session.deadline,
        )
    };

    // Own the exchange so closing the polling view cannot strand the session in Exchanging.
    let run = tokio::spawn(async move {
        let exchanged = tokio::time::timeout_at(tokio::time::Instant::from_std(deadline), async {
            let client = client(info.target_account_id.as_deref()).await?;
            let tokens = token_request(
                &client,
                &[
                    ("grant_type", "authorization_code"),
                    ("redirect_uri", &info.callback_url),
                    ("code_verifier", &verifier),
                    ("code", &code),
                ],
            )
            .await?;
            let identity = resolve_identity(&client, &tokens).await?;
            let initial_usage = tokio::time::timeout(
                Duration::from_secs(6),
                super::gemini_desktop_usage::fetch(&client, &tokens.access_token),
            )
            .await
            .ok();
            Ok::<_, String>((identity, tokens, initial_usage))
        })
        .await;
        let outcome = match exchanged {
            Ok(Ok((identity, tokens, initial_usage))) if Instant::now() < deadline => {
                accounts::blocking(move |store: Store| {
                    store.authorize(
                        info.target_account_id.as_deref(),
                        identity,
                        tokens,
                        initial_usage,
                    )
                })
                .await
            }
            Ok(Err(error)) => Err(error),
            _ => Err("GEMINI_OAUTH_SESSION_EXPIRED".into()),
        };
        let mut sessions = SESSIONS.lock().await;
        if let Some(session) = sessions.get_mut(&info.login_id) {
            session.phase = match &outcome {
                Ok(account) => Phase::Completed(account.clone()),
                Err(error) => Phase::Failed(error.clone()),
            };
            session.verifier.clear();
        }
        outcome
    });
    run.await
        .map_err(|_| "GEMINI_OAUTH_TASK_FAILED".to_string())?
}

#[derive(Deserialize)]
struct TokenError {
    error: Option<String>,
}

async fn token_request(
    client: &reqwest::Client,
    params: &[(&str, &str)],
) -> Result<OAuthTokens, String> {
    let secret = std::env::var("GEMINI_DESKTOP_OAUTH_CLIENT_SECRET")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| CLIENT_SECRET.to_owned());
    let mut form = vec![("client_id", CLIENT_ID), ("client_secret", &secret)];
    form.extend(params);
    let response = client
        .post(TOKEN_URL)
        .form(&form)
        .send()
        .await
        .map_err(|_| "GEMINI_OAUTH_NETWORK")?;
    if !response.status().is_success() {
        let status = response.status();
        let error = response
            .json::<TokenError>()
            .await
            .ok()
            .and_then(|body| body.error);
        return Err(match error.as_deref() {
            Some("invalid_grant") => "GEMINI_OAUTH_INVALID_GRANT".into(),
            Some("invalid_client") => "GEMINI_OAUTH_INVALID_CLIENT".into(),
            Some("unauthorized_client") => "GEMINI_OAUTH_UNAUTHORIZED_CLIENT".into(),
            _ => format!("GEMINI_OAUTH_HTTP_{}", status.as_u16()),
        });
    }
    let tokens = response
        .json::<OAuthTokens>()
        .await
        .map_err(|_| "GEMINI_OAUTH_BAD_TOKEN_RESPONSE")?;
    if tokens.access_token.trim().is_empty() || tokens.expires_in <= 0 {
        return Err("GEMINI_OAUTH_BAD_TOKEN_RESPONSE".into());
    }
    Ok(tokens)
}

pub(super) async fn refresh(
    client: &reqwest::Client,
    refresh_token: &str,
) -> Result<OAuthTokens, String> {
    token_request(
        client,
        &[
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
        ],
    )
    .await
}

fn id_token_identity(token: &str) -> Option<Identity> {
    // Only used on ID tokens obtained directly from the Google token endpoint.
    let mut parts = token.split('.');
    let (_, payload, _, None) = (parts.next()?, parts.next()?, parts.next()?, parts.next()) else {
        return None;
    };
    let bytes = URL_SAFE_NO_PAD.decode(payload).ok()?;
    serde_json::from_slice(&bytes).ok()
}

pub(super) async fn resolve_identity(
    client: &reqwest::Client,
    tokens: &OAuthTokens,
) -> Result<Identity, String> {
    let mut identity = tokens
        .id_token
        .as_deref()
        .and_then(id_token_identity)
        .unwrap_or_default();
    if identity.email.is_none()
        || identity.gaia_id.is_none()
        || identity.name.is_none()
        || identity.picture.is_none()
    {
        let fallback = async {
            client
                .get(USERINFO_URL)
                .bearer_auth(&tokens.access_token)
                .send()
                .await?
                .error_for_status()?
                .json::<Identity>()
                .await
        }
        .await;
        if let Ok(fallback) = fallback {
            if let (Some(gaia_id), Some(other)) = (&identity.gaia_id, &fallback.gaia_id) {
                if gaia_id != other {
                    return Err("GEMINI_OAUTH_IDENTITY_MISMATCH".into());
                }
            }
            identity.gaia_id = identity.gaia_id.or(fallback.gaia_id);
            identity.email = identity.email.or(fallback.email);
            identity.name = identity.name.or(fallback.name);
            identity.picture = identity.picture.or(fallback.picture);
            identity.hd = identity.hd.or(fallback.hd);
        }
    }
    if identity
        .gaia_id
        .as_deref()
        .is_none_or(|value| value.trim().is_empty())
        || identity
            .email
            .as_deref()
            .is_none_or(|value| value.trim().is_empty())
    {
        return Err("GEMINI_OAUTH_IDENTITY_UNAVAILABLE".into());
    }
    Ok(identity)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn manual_callback_is_single_use_and_redirect_state_is_checked() {
        let info = start(None, Some("example@example.com".into()))
            .await
            .unwrap();
        let url = Url::parse(&info.auth_url).unwrap();
        let args: HashMap<_, _> = url.query_pairs().into_owned().collect();
        assert_eq!(args["code_challenge_method"], "S256");
        assert_eq!(args["scope"].split_whitespace().count(), 18);
        let wrong = format!("{}/?state=wrong&code=code", info.callback_url);
        assert!(submit_callback(&info.login_id, &wrong).await.is_err());
        let correct = format!("{}/?state={}&code=code", info.callback_url, args["state"]);
        submit_callback(&info.login_id, &correct).await.unwrap();
        assert!(submit_callback(&info.login_id, "another-code")
            .await
            .is_err());
        assert_eq!(peek(&info.login_id).await.unwrap().status, "ready");
        cancel(&info.login_id).await.unwrap();
        assert!(peek(&info.login_id).await.is_err());
    }

    #[tokio::test]
    async fn loopback_accepts_a_complete_request_and_closes_after_one_callback() {
        let info = start(None, None).await.unwrap();
        let url = Url::parse(&info.auth_url).unwrap();
        let state = url.query_pairs().find(|(key, _)| key == "state").unwrap().1;
        let address = info.callback_url.strip_prefix("http://").unwrap();
        let mut stream = TcpStream::connect(address).await.unwrap();
        let request = format!(
            "GET /?state={state}&code=fixture HTTP/1.1\r\nHost: {address}\r\nUser-Agent: {}\r\n\r\n",
            "a".repeat(700),
        );
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut response = String::new();
        tokio::time::timeout(Duration::from_secs(3), stream.read_to_string(&mut response))
            .await
            .unwrap()
            .unwrap();
        assert!(response.starts_with("HTTP/1.1 200 OK"));
        assert_eq!(peek(&info.login_id).await.unwrap().status, "ready");
        assert!(submit_callback(&info.login_id, "second-code")
            .await
            .is_err());
        cancel(&info.login_id).await.unwrap();
    }
}
