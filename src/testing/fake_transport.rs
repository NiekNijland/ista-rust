use std::collections::VecDeque;
use std::fmt;
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::support::{BoxFuture, HttpRequest, HttpResponse, HttpTransport, TransportError};

type Reply = Result<HttpResponse, TransportError>;
type Responder = Box<dyn Fn(&HttpRequest) -> Reply + Send + Sync>;

enum Queued {
    Fixed(Reply),
    Dynamic(Responder),
}

/// [`HttpTransport`] that replays queued replies and records every request, like Guzzle's
/// `MockHandler` plus history middleware.
#[derive(Default)]
pub struct FakeTransport {
    queue: Mutex<VecDeque<Queued>>,
    requests: Mutex<Vec<HttpRequest>>,
}

impl fmt::Debug for FakeTransport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FakeTransport")
            .field("remaining", &self.remaining())
            .finish_non_exhaustive()
    }
}

impl FakeTransport {
    /// Creates a transport without queued replies.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn queue(&self) -> MutexGuard<'_, VecDeque<Queued>> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Queues a response.
    #[must_use]
    pub fn with_response(self, response: HttpResponse) -> Self {
        self.push(Ok(response));
        self
    }

    /// Queues several responses in order.
    #[must_use]
    pub fn with_responses<I: IntoIterator<Item = HttpResponse>>(self, responses: I) -> Self {
        for response in responses {
            self.push(Ok(response));
        }

        self
    }

    /// Queues a transport failure.
    #[must_use]
    pub fn with_error<S: Into<String>>(self, message: S) -> Self {
        self.push(Err(TransportError::new(message)));
        self
    }

    /// Queues a result.
    pub fn push(&self, result: Reply) {
        self.queue().push_back(Queued::Fixed(result));
    }

    /// Queues a function that builds the reply from the request it receives.
    pub fn push_responder<F>(&self, responder: F)
    where
        F: Fn(&HttpRequest) -> Reply + Send + Sync + 'static,
    {
        self.queue().push_back(Queued::Dynamic(Box::new(responder)));
    }

    /// Number of queued replies that were not consumed yet.
    #[must_use]
    pub fn remaining(&self) -> usize {
        self.queue().len()
    }

    /// All requests received so far.
    #[must_use]
    pub fn requests(&self) -> Vec<HttpRequest> {
        self.requests
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl HttpTransport for FakeTransport {
    fn send(&self, request: HttpRequest) -> BoxFuture<'_, Reply> {
        let next = self.queue().pop_front();
        let reply = match next {
            Some(Queued::Fixed(reply)) => reply,
            Some(Queued::Dynamic(responder)) => responder(&request),
            None => Err(TransportError::new("No queued mock response")),
        };

        self.requests
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(request);

        Box::pin(async move { reply })
    }
}
