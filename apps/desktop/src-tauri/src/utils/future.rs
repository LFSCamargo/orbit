//! Running several futures at once without spawning tasks.
use std::future::Future;
use std::pin::Pin;
use std::task::Poll;

/// Awaits every future concurrently on the current task; outputs keep the
/// input order. Each future is polled until it is ready and never after.
pub async fn join_all<F: Future>(futures: Vec<F>) -> Vec<F::Output> {
    let mut futures: Vec<Pin<Box<F>>> = futures.into_iter().map(Box::pin).collect();
    let mut outputs: Vec<Option<F::Output>> = futures.iter().map(|_| None).collect();
    std::future::poll_fn(|cx| {
        let mut pending = false;
        for (future, output) in futures.iter_mut().zip(outputs.iter_mut()) {
            if output.is_some() {
                continue;
            }
            match future.as_mut().poll(cx) {
                Poll::Ready(value) => *output = Some(value),
                Poll::Pending => pending = true,
            }
        }
        if pending {
            Poll::Pending
        } else {
            Poll::Ready(())
        }
    })
    .await;
    outputs.into_iter().flatten().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[tokio::test]
    async fn outputs_keep_input_order_and_run_together() {
        let started = std::time::Instant::now();
        let delays = [150u64, 50, 100];
        let futures = delays
            .iter()
            .map(|delay| async move {
                tokio::time::sleep(Duration::from_millis(*delay)).await;
                *delay
            })
            .collect();
        assert_eq!(join_all(futures).await, vec![150, 50, 100]);
        assert!(
            started.elapsed() < Duration::from_millis(280),
            "ran one after another"
        );
    }
}
