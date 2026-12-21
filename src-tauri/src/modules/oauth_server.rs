// agy owns the Google redirect and exchanges the code. Cockpit coordinates
// browser launch, manual submission, cancellation and exactly one receiver.
use super::antigravity_unified_oauth::{self as agy, UnifiedOAuthResult, UnifiedOAuthSession};
use std::sync::{Mutex, OnceLock};
use tauri::{AppHandle, Emitter};
use tokio::sync::{oneshot, watch};
use tokio::time::{timeout, Duration};

type CallbackResult = Result<UnifiedOAuthResult, String>;

struct OAuthFlow {
    url: String,
    session: Option<UnifiedOAuthSession>,
    cancel: watch::Sender<bool>,
    sender: Option<oneshot::Sender<CallbackResult>>,
    receiver: Option<oneshot::Receiver<CallbackResult>>,
}

#[derive(Default)]
struct Coordinator {
    generation: u64,
    preparing: Option<oneshot::Sender<()>>,
    active: Option<OAuthFlow>,
}

impl Coordinator {
    fn cancel(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        if let Some(stop) = self.preparing.take() {
            let _ = stop.send(());
        }
        if let Some(flow) = self.active.take() {
            let _ = flow.cancel.send(true);
        }
    }

    fn clear(&mut self, generation: u64) {
        if generation == self.generation {
            self.cancel();
        }
    }
}

fn coordinator() -> std::sync::MutexGuard<'static, Coordinator> {
    static STATE: OnceLock<Mutex<Coordinator>> = OnceLock::new();
    STATE
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

pub fn cancel_oauth_flow() {
    coordinator().cancel();
}

pub async fn prepare_oauth_url(app: AppHandle) -> Result<String, String> {
    static PREPARING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let generation = coordinator().generation;
    let _preparing = PREPARING.lock().await;
    let (stop, cancelled) = oneshot::channel();
    {
        let mut state = coordinator();
        if state.generation != generation {
            return Err("OAuth 流程已取消".into());
        }
        if let Some(flow) = &state.active {
            return Ok(flow.url.clone());
        }
        state.preparing = Some(stop);
    }
    let result = tokio::select! {
        result = agy::start_session() => result,
        _ = cancelled => return Err("OAuth 流程已取消".into()),
    };
    let mut state = coordinator();
    if generation != state.generation {
        return Err("OAuth 流程已取消".into());
    }
    state.preparing = None;
    let session = result?;
    let url = session.auth_url.clone();
    let (sender, receiver) = oneshot::channel();
    state.active = Some(OAuthFlow {
        url: url.clone(),
        session: Some(session),
        cancel: watch::channel(false).0,
        sender: Some(sender),
        receiver: Some(receiver),
    });
    drop(state);
    let _ = app.emit("oauth-url-generated", &url);
    Ok(url)
}

pub async fn submit_oauth_callback_url(app: AppHandle, input: &str) -> Result<(), String> {
    let (generation, session, mut cancel) = {
        let mut state = coordinator();
        let generation = state.generation;
        let flow = state
            .active
            .as_mut()
            .ok_or("OAuth 状态不存在，请先发起授权")?;
        let session = flow
            .session
            .take()
            .ok_or("OAuth 回调已处理或会话已失效，请重新发起授权")?;
        (generation, session, flow.cancel.subscribe())
    };
    let result = tokio::select! {
        res = agy::submit_and_finish(session, input) => res,
        _ = cancel.changed() => return Err("OAuth 授权已取消".into()),
    };
    let mut state = coordinator();
    if state.generation != generation {
        return Err("OAuth 授权已取消".into());
    }
    // When browser login is already waiting, deliver the CLI error through
    // that login. Clearing it here would replace the real error with "cancelled".
    if let Err(error) = &result {
        if state
            .active
            .as_ref()
            .is_some_and(|flow| flow.receiver.is_some())
        {
            state.clear(generation);
            return Err(error.clone());
        }
    }
    let sender = state
        .active
        .as_mut()
        .and_then(|flow| flow.sender.take())
        .ok_or("OAuth 回调已处理，请勿重复提交")?;
    drop(state);
    if result.is_ok() && !sender.is_closed() {
        let _ = app.emit("oauth-callback-received", ());
    }
    sender
        .send(result)
        .map_err(|_| "OAuth 回调发送失败，请重新发起授权".into())
}

pub(crate) async fn authorize(app: &AppHandle, browser: Option<Option<String>>) -> CallbackResult {
    let url = prepare_oauth_url(app.clone()).await?;
    let (generation, receiver) = {
        let mut state = coordinator();
        let generation = state.generation;
        let flow = state
            .active
            .as_mut()
            .filter(|f| f.url == url)
            .ok_or("OAuth 状态不存在")?;
        let receiver = flow.receiver.take().ok_or("OAuth 授权已在进行中")?;
        (generation, receiver)
    };
    if let Some(browser_id) = browser {
        if let Err(error) = super::authorization_browser::open_link(app, browser_id, &url).await {
            coordinator().clear(generation);
            return Err(error);
        }
    }
    let result = timeout(Duration::from_secs(600), receiver).await;
    let mut state = coordinator();
    if state.generation != generation {
        return Err("OAuth 授权已取消".into());
    }
    state.clear(generation);
    result
        .map_err(|_| "ANTIGRAVITY_OAUTH_TIMEOUT")?
        .map_err(|_| "ANTIGRAVITY_OAUTH_FAILED")?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn cancel_interrupts_preparation_without_cancelling_the_next_generation() {
        let (sender, receiver) = oneshot::channel();
        let mut state = Coordinator {
            preparing: Some(sender),
            ..Default::default()
        };
        let old = state.generation;
        state.cancel();
        assert!(receiver.await.is_ok());
        let (next, mut waiting) = oneshot::channel();
        state.preparing = Some(next);
        state.clear(old);
        assert!(matches!(
            waiting.try_recv(),
            Err(oneshot::error::TryRecvError::Empty)
        ));
    }

    #[test]
    fn late_waiter_cannot_cancel_a_new_login() {
        let mut state = Coordinator::default();
        let old = state.generation;
        state.cancel();
        let current = state.generation;
        state.clear(old);
        assert_eq!(state.generation, current);
        state.clear(current);
        assert_ne!(state.generation, current);
    }
}
