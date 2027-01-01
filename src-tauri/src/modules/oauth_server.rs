// agy owns the Google redirect and exchanges the code. Cockpit coordinates
// browser launch, manual submission, cancellation and exactly one receiver.
use super::antigravity_unified_oauth::{self as agy, LoginMode, OAuthResult, OAuthSession};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use tauri::{AppHandle, Emitter};
use tokio::sync::{oneshot, watch};
use tokio::time::{timeout, Duration};

type CallbackResult = Result<OAuthResult, String>;

const LOGIN_TIMEOUT: Duration = Duration::from_secs(600);
const EXPIRED: &str = "ANTIGRAVITY_OAUTH_TIMEOUT";

// The Add dialog and a reauthorization request each own a separate agy
// process, temporary HOME, route, and one-shot code. A late result can only
// remove the exact generation it came from.
struct OAuthFlow {
    generation: u64,
    account_id: Option<String>,
    mode: LoginMode,
    session: Option<OAuthSession>,
    cancel: watch::Sender<bool>,
    sender: Option<oneshot::Sender<CallbackResult>>,
    receiver: Option<oneshot::Receiver<CallbackResult>>,
}

#[derive(Default)]
struct Coordinator {
    generation: u64,
    flows: HashMap<String, OAuthFlow>,
}

impl Coordinator {
    fn begin(
        &mut self,
        id: &str,
        account_id: Option<&str>,
        mode: LoginMode,
    ) -> (u64, watch::Receiver<bool>) {
        self.generation = self.generation.wrapping_add(1);
        let (cancel, cancelled) = watch::channel(false);
        let (sender, receiver) = oneshot::channel();
        self.flows.insert(
            id.into(),
            OAuthFlow {
                generation: self.generation,
                account_id: account_id.map(str::to_owned),
                mode,
                session: None,
                cancel,
                sender: Some(sender),
                receiver: Some(receiver),
            },
        );
        (self.generation, cancelled)
    }

    fn current(&mut self, id: &str, generation: u64) -> Option<&mut OAuthFlow> {
        self.flows
            .get_mut(id)
            .filter(|flow| flow.generation == generation)
    }

    fn cancel(&mut self, id: &str) {
        if let Some(flow) = self.flows.remove(id) {
            let _ = flow.cancel.send(true);
        }
    }

    fn clear(&mut self, id: &str, generation: u64) -> bool {
        if self.current(id, generation).is_none() {
            return false;
        }
        self.cancel(id);
        true
    }

    fn expire_unclaimed(&mut self, id: &str, generation: u64) {
        if self
            .current(id, generation)
            .is_some_and(|flow| flow.receiver.is_some())
        {
            self.cancel(id);
        }
    }
}

fn coordinator() -> std::sync::MutexGuard<'static, Coordinator> {
    static STATE: LazyLock<Mutex<Coordinator>> = LazyLock::new(Default::default);
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn cancel_oauth_flow(flow_id: &str) {
    coordinator().cancel(flow_id);
}

pub async fn prepare_oauth_url(
    flow_id: String,
    account_id: Option<String>,
    mode: LoginMode,
) -> Result<String, String> {
    let (generation, mut cancelled) = {
        let mut state = coordinator();
        if let Some(flow) = state.flows.get(&flow_id) {
            if flow.account_id != account_id {
                return Err("ANTIGRAVITY_OAUTH_ACCOUNT_MISMATCH".into());
            }
            if flow.mode != mode {
                return Err(EXPIRED.into());
            }
            return flow
                .session
                .as_ref()
                .map(|s| s.auth_url.clone())
                .ok_or_else(|| EXPIRED.into());
        }
        state.begin(&flow_id, account_id.as_deref(), mode)
    };
    let result = tokio::select! {
        result = agy::start_session(account_id.as_deref(), mode) => result,
        _ = cancelled.changed() => return Err(EXPIRED.into()),
    };
    let url = {
        let mut state = coordinator();
        let session = result.inspect_err(|_| {
            state.clear(&flow_id, generation);
        })?;
        let flow = state.current(&flow_id, generation).ok_or(EXPIRED)?;
        let url = session.auth_url.clone();
        flow.session = Some(session);
        url
    };
    // Copied links have no authorize() waiter yet. A closed/reloaded webview
    // must not keep an isolated CLI and a pending code alive indefinitely.
    tokio::spawn(async move {
        if timeout(LOGIN_TIMEOUT, cancelled.changed()).await.is_err() {
            coordinator().expire_unclaimed(&flow_id, generation);
        }
    });
    Ok(url)
}

pub async fn submit_oauth_callback_url(
    app: AppHandle,
    flow_id: &str,
    input: &str,
) -> Result<(), String> {
    let (generation, session, mut cancel) = {
        let mut state = coordinator();
        let flow = state.flows.get_mut(flow_id).ok_or(EXPIRED)?;
        let session = flow.session.take().ok_or(EXPIRED)?;
        (flow.generation, session, flow.cancel.subscribe())
    };
    let result = tokio::select! {
        res = agy::submit_and_finish(session, input) => res,
        _ = cancel.changed() => return Err(EXPIRED.into()),
    };
    let mut state = coordinator();
    let flow = state.current(flow_id, generation).ok_or(EXPIRED)?;
    // A waiting browser command must receive the real CLI error. With a
    // copied link there is no waiter, so return it to the submitter instead.
    if let Err(error) = &result {
        if flow.receiver.is_some() {
            state.clear(flow_id, generation);
            return Err(error.clone());
        }
    }
    let sender = flow.sender.take().ok_or(EXPIRED)?;
    drop(state);
    let notify = result.is_ok();
    sender.send(result).map_err(|_| EXPIRED.to_owned())?;
    if notify {
        let _ = app.emit("oauth-callback-received", flow_id);
    }
    Ok(())
}

pub(crate) async fn authorize(
    app: &AppHandle,
    flow_id: &str,
    browser: Option<Option<String>>,
) -> CallbackResult {
    let (generation, url, receiver) = {
        let mut state = coordinator();
        let flow = state.flows.get_mut(flow_id).ok_or(EXPIRED)?;
        // A manual code can race the browser command. Once the session
        // has been taken by the submitter, wait for it without reopening.
        let url = flow
            .session
            .as_ref()
            .map(|session| session.auth_url.clone());
        let receiver = flow.receiver.take().ok_or(EXPIRED)?;
        (flow.generation, url, receiver)
    };
    if let (Some(browser_id), Some(url)) = (browser, url) {
        if let Err(error) = super::authorization_browser::open_link(app, browser_id, &url).await {
            coordinator().clear(flow_id, generation);
            return Err(error);
        }
    }
    let result = timeout(LOGIN_TIMEOUT, receiver).await;
    if !coordinator().clear(flow_id, generation) {
        return Err(EXPIRED.into());
    }
    result
        .map_err(|_| EXPIRED)?
        .map_err(|_| "ANTIGRAVITY_OAUTH_FAILED")?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn cancel_interrupts_preparation_without_cancelling_the_next_generation() {
        let mut state = Coordinator::default();
        let (old, mut cancelled) = state.begin("dialog", Some("first"), LoginMode::Unified);
        state.cancel("dialog");
        cancelled.changed().await.unwrap();
        assert!(*cancelled.borrow());
        let (next, pending) = state.begin("dialog", Some("second"), LoginMode::Legacy);
        assert!(!state.clear("dialog", old));
        state.expire_unclaimed("dialog", old);
        assert_eq!(
            state.current("dialog", next).unwrap().mode,
            LoginMode::Legacy
        );
        assert!(!*pending.borrow());
    }

    #[tokio::test]
    async fn stale_dialog_cannot_consume_or_cancel_another_accounts_login() {
        let mut state = Coordinator::default();
        let (add, _) = state.begin("add", None, LoginMode::Unified);
        let (auth, active) = state.begin("reauth", Some("account"), LoginMode::Unified);
        assert!(state.current("reauth", add).is_none());
        let flow = state.current("reauth", auth).unwrap();
        let receiver = flow.receiver.take().unwrap();
        assert!(flow.receiver.is_none());
        let sender = flow.sender.take().unwrap();
        state.cancel("add");
        state.expire_unclaimed("reauth", auth);
        assert!(!*active.borrow());
        assert!(sender.send(Err("ANTIGRAVITY_OAUTH_NETWORK".into())).is_ok());
        assert_eq!(
            receiver.await.unwrap().err().as_deref(),
            Some("ANTIGRAVITY_OAUTH_NETWORK")
        );
        assert!(state.clear("reauth", auth));
    }

    #[test]
    fn abandoned_link_expires_without_a_browser_waiter() {
        let mut state = Coordinator::default();
        let (old, pending) = state.begin("copy", None, LoginMode::Unified);
        state.expire_unclaimed("copy", old);
        assert!(*pending.borrow());
        assert!(state.flows.is_empty());
    }
}
