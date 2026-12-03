//! Preserve per-host results and stop queued writes when a switch is superseded.
use std::future::Future;

pub(super) async fn run<T, R, F: Future<Output = R>>(
    targets: Vec<T>,
    is_current: impl Fn() -> bool,
    is_selected: impl Fn(&T) -> Result<bool, String>,
    sync: impl Fn(T) -> F,
    mut publish: impl FnMut(R),
) -> Result<(), (T, String)> {
    for target in targets {
        if !is_current() {
            break;
        }
        match is_selected(&target) {
            Ok(false) => continue,
            Ok(true) => {}
            Err(error) => return Err((target, error)),
        }
        let result = sync(target).await;
        if !is_current() {
            break;
        }
        publish(result);
    }
    Ok(())
}
