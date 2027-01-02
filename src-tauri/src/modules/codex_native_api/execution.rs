//! Per-request preparation budgets. Body reads and authentication keep their
//! own short limits; selecting and preparing an account use execution limits.
use crate::modules::codex_native_api::deadline::{self, Deadline};
use std::{
    future::Future,
    sync::{Arc, OnceLock},
    time::Duration,
};

use tokio::time::Instant;

use super::{
    contract::{Caller, ExecutionPolicy, Route, RouteRequest, ServiceError},
    lifecycle::{stopping_error, RequestTracker},
    server::AppState,
};

#[derive(Clone)]
pub(super) struct Execution {
    // A compact retry nests another complete route preparation. Keep a single
    // immutable snapshot per turn instead of copying the policy onto each frame.
    pub policy: Arc<ExecutionPolicy>,
    pub total_deadline: Deadline,
    pub open_deadline: Instant,
    // All retries of one logical turn share the initial choice, including
    // automatic routing. A new WebSocket turn gets a new cell.
    thread_choice: Arc<OnceLock<Option<String>>>,
}

tokio::task_local! {
    static CURRENT: Execution;
}

impl Execution {
    pub(super) fn new(tracker: &RequestTracker, policy: &ExecutionPolicy) -> Self {
        Self::from_deadline(policy.clone(), tracker.deadline(policy.total_timeout))
    }

    pub(super) fn from_deadline(policy: ExecutionPolicy, total_deadline: impl Into<Deadline>) -> Self {
        let total_deadline = total_deadline.into();
        let open_deadline = total_deadline.cap(Instant::now() + policy.open_timeout);
        Self {
            policy: Arc::new(policy),
            total_deadline,
            open_deadline,
            thread_choice: Arc::default(),
        }
    }

    pub(super) fn selected_account(&self) -> Option<&str> {
        self.thread_choice.get()?.as_deref()
    }

    pub(super) fn bind_thread_choice(&self, choice: Option<String>) -> Option<&str> {
        self.thread_choice.get_or_init(|| choice).as_deref()
    }

    pub(super) fn prepare_deadline(&self) -> Instant {
        self.total_deadline.cap(self.open_deadline)
    }

    /// A new opening attempt receives another open budget, never another total
    /// budget. Initial selection and the first send retain their shared budget.
    pub(super) fn renew_open(&self) -> Self {
        Self {
            open_deadline: self.total_deadline.cap(Instant::now() + self.policy.open_timeout),
            ..self.clone()
        }
    }

    pub(super) fn run<F: Future>(&self, future: F) -> impl Future<Output = F::Output> {
        // Construct the scope synchronously: an async fn would retain the large
        // input F in its initial state even if it boxed F on its first poll.
        // Boxing at this boundary keeps protocol branches off each parent
        // future's inline stack layout, without spawning or changing cancellation.
        CURRENT.scope(self.clone(), Box::pin(future))
    }

    fn timeout_error(&self) -> ServiceError {
        if Instant::now() >= self.total_deadline {
            super::retry::total_timeout()
        } else {
            ServiceError::new(
                504,
                "upstream_connect_timeout",
                "Upstream preparation exceeded the opening time limit",
            )
        }
    }
}

pub(super) fn current() -> Option<Execution> {
    CURRENT.try_with(Clone::clone).ok()
}

pub(super) fn policy() -> Option<ExecutionPolicy> {
    CURRENT.try_with(|execution| (*execution.policy).clone()).ok()
}

pub(super) async fn current_or_new(state: &AppState) -> Result<Execution, ServiceError> {
    if let Some(execution) = current() {
        return Ok(execution);
    }
    let policy = super::retry::execution_policy(state).await?;
    let deadline = Deadline::after(policy.total_timeout);
    Ok(Execution::from_deadline(policy, deadline))
}

pub(super) fn within<'a, T: 'a>(
    state: &'a AppState,
    future: impl Future<Output = Result<T, ServiceError>> + 'a,
) -> impl Future<Output = Result<T, ServiceError>> + 'a {
    // Box before constructing the wrapper. Nested retry preparation otherwise
    // retains and copies every large child future into each timeout layer.
    let future = Box::pin(future);
    async move {
        let execution = current_or_new(state).await?;
        let mut stop = state.stop.clone();
        tokio::select! {
            _ = stop.wait() => Err(stopping_error()),
            result = deadline::timeout_at(execution.prepare_deadline(), future) =>
                result.map_err(|_| execution.timeout_error())?,
        }
    }
}

pub(super) fn prepare<'a, T: 'a>(
    state: &'a AppState,
    future: impl Future<Output = Result<T, ServiceError>> + 'a,
) -> impl Future<Output = Result<T, ServiceError>> + 'a {
    within(state, future)
}

pub(super) async fn total<T>(
    state: &AppState,
    future: impl Future<Output = Result<T, ServiceError>>,
) -> Result<T, ServiceError> {
    let execution = current_or_new(state).await?;
    let mut stop = state.stop.clone();
    tokio::select! {
        _ = stop.wait() => Err(stopping_error()),
        result = deadline::timeout_at(execution.total_deadline, future) =>
            result.map_err(|_| super::retry::total_timeout())?,
    }
}

pub(super) async fn route(
    state: &AppState,
    caller: &Caller,
    request: RouteRequest,
) -> Result<Route, ServiceError> {
    within(state, state.host.route(caller, request)).await
}

/// Native host async callbacks run in the request's task. Blocking workers do
/// not inherit this scope and retain their existing tracked cancellation fence.
pub(crate) fn has_thread_choice() -> bool {
    current().is_some_and(|execution| execution.selected_account().is_some())
}

pub(crate) fn remaining_prepare_budget() -> Option<Duration> {
    current().map(|execution| {
        execution
            .prepare_deadline()
            .saturating_duration_since(Instant::now())
    })
}
