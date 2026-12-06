//! A bounded stream of object events.
//!
//! Spec §31.15 requires bounded event queues, because a subscription to every socket event can
//! otherwise stall or exhaust the shell. The channel is bounded for the same reason the value
//! channel is (ADR-0013): a producer that outruns its consumer must be made to wait, not to
//! allocate.

use std::sync::{Arc, Mutex, PoisonError};

use ono_pipeline::{CancelToken, PipelineConfig};
use ono_value::ErrorValue;
use tokio::sync::mpsc;

use crate::ObjectEvent;

/// Where a provider puts the events it observes.
#[derive(Debug, Clone)]
pub struct EventSink {
    sender: mpsc::Sender<ObjectEvent>,
    cancel: CancelToken,
    ended: Arc<Mutex<Option<ErrorValue>>>,
}

impl EventSink {
    /// Sends one event, waiting while the consumer is behind.
    ///
    /// # Errors
    ///
    /// Returns `Err` when the consumer has gone away or the stream was cancelled, which is the
    /// signal for the provider to stop observing.
    pub async fn send(&self, event: ObjectEvent) -> Result<(), Closed> {
        if self.cancel.is_cancelled() {
            return Err(Closed);
        }
        tokio::select! {
            biased;
            () = self.cancel.cancelled() => Err(Closed),
            outcome = self.sender.send(event) => outcome.map_err(|_| Closed),
        }
    }

    /// Whether the stream has been cancelled.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.cancel.is_cancelled()
    }

    /// Ends the subscription because its source failed — a link lost, a provider gone — rather
    /// than because it finished (v0.9 §14.9, §20.2; ADR-1476). The consumer reads `error` from
    /// [`EventStream::failure`] once the stream has ended; a later failure does not replace it.
    pub fn fail(self, error: ErrorValue) {
        let mut ended = self.ended.lock().unwrap_or_else(PoisonError::into_inner);
        if ended.is_none() {
            *ended = Some(error);
        }
    }
}

/// The consumer's end of a subscription.
#[derive(Debug)]
pub struct EventStream {
    receiver: mpsc::Receiver<ObjectEvent>,
    cancel: CancelToken,
    ended: Arc<Mutex<Option<ErrorValue>>>,
}

impl EventStream {
    /// Runs `producer`, feeding the events it observes into a bounded channel.
    pub fn spawn<F, Fut>(config: PipelineConfig, producer: F) -> Self
    where
        F: FnOnce(EventSink) -> Fut + Send + 'static,
        Fut: std::future::Future<Output = ()> + Send + 'static,
    {
        let (sender, receiver) = mpsc::channel(config.capacity());
        let cancel = config.cancel_token().clone();
        let ended = Arc::default();
        let sink = EventSink {
            sender,
            cancel: cancel.clone(),
            ended: Arc::clone(&ended),
        };
        tokio::spawn(producer(sink));
        Self {
            receiver,
            cancel,
            ended,
        }
    }

    /// The next event, or `None` when the provider has finished or the stream was cancelled.
    pub async fn recv(&mut self) -> Option<ObjectEvent> {
        tokio::select! {
            biased;
            () = self.cancel.cancelled() => None,
            event = self.receiver.recv() => event,
        }
    }

    /// Why the subscription ended, when its source failed rather than finished: what the provider
    /// passed to [`EventSink::fail`]. `None` while it runs, when it finished, or when it was
    /// cancelled.
    #[must_use]
    pub fn failure(&self) -> Option<ErrorValue> {
        self.ended
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Stops the subscription. The provider observes this at its next send.
    pub fn cancel(&self) {
        self.cancel.cancel();
    }

    /// The token this stream is cancelled through, so a caller can join it to a pipeline's.
    #[must_use]
    pub fn cancel_token(&self) -> CancelToken {
        self.cancel.clone()
    }
}

/// The stream is no longer being read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Closed;

impl std::fmt::Display for Closed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the event stream is no longer being read")
    }
}

impl std::error::Error for Closed {}
