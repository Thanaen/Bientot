//! Timers for tasks that wait on the main thread.

use std::time::Duration;

use gpui::BackgroundExecutor;

/// Resolves after `duration`, like [`BackgroundExecutor::timer`] without its background task:
/// that task wakes a worker thread on each tick before the main thread, for nothing when the
/// waiting task runs on the main thread (docs/perf/wakeups-at-rest.md).
pub fn after(
    executor: &BackgroundExecutor,
    duration: Duration,
) -> impl Future<Output = ()> + use<> {
    let timer = (!duration.is_zero()).then(|| executor.scheduler_executor().timer(duration));
    async move {
        if let Some(timer) = timer {
            timer.await;
        }
    }
}
