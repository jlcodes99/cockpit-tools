//! Attribute a deadline to the operation that set it. Never include a path,
//! node, configuration, process output or account in the diagnostic.
use std::{future::Future, time::Duration};

#[derive(Clone, Copy, Debug)]
pub(crate) enum Stage {
    RuntimeDirectory,
    EnginePath,
    VersionCheck,
    RuntimeLease,
    TunnelStartup,
    PreflightLease,
    Preflight,
}

impl Stage {
    fn message(self, budget: Duration) -> String {
        format!(
            "[ProxyEngine] timed out (stage={self:?}, budget_ms={})",
            budget.as_millis()
        )
    }

    pub(crate) async fn run<F: Future>(
        self,
        budget: Duration,
        work: F,
    ) -> Result<F::Output, &'static str> {
        tokio::time::timeout(budget, work).await.map_err(|_| {
            crate::modules::logger::log_warn(&self.message(budget));
            "PROXY_ENGINE_TIMEOUT"
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::future::{pending, ready};

    #[tokio::test]
    async fn only_the_expired_deadline_is_a_timeout() {
        let budget = Duration::from_millis(10);
        let error = Stage::RuntimeLease
            .run(budget, pending::<()>())
            .await
            .unwrap_err();
        assert_eq!(error, "PROXY_ENGINE_TIMEOUT");
        let inner = Stage::Preflight
            .run(budget, ready(Err::<(), _>("ENGINE_INSTALL_VERIFY")))
            .await;
        assert_eq!(inner, Ok(Err("ENGINE_INSTALL_VERIFY")));
        assert_eq!(Stage::EnginePath.run(budget, ready(42)).await, Ok(42));
    }

    #[test]
    fn equal_budgets_identify_distinct_operations() {
        let budget = Duration::from_secs(3);
        assert_eq!(
            Stage::PreflightLease.message(budget),
            "[ProxyEngine] timed out (stage=PreflightLease, budget_ms=3000)"
        );
        let messages = [
            Stage::RuntimeDirectory,
            Stage::EnginePath,
            Stage::VersionCheck,
            Stage::RuntimeLease,
            Stage::TunnelStartup,
            Stage::PreflightLease,
            Stage::Preflight,
        ]
        .map(|stage| stage.message(budget));
        for (index, message) in messages.iter().enumerate() {
            assert!(!messages[..index].contains(message));
        }
    }
}
