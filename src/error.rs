use thiserror::Error;

use crate::support::AuthenticationStep;

/// Errors returned by this crate.
///
/// The variants mirror the exception hierarchy of the PHP package: every HTTP flavoured variant
/// ([`Error::Http`], [`Error::NotFound`], [`Error::Gone`], [`Error::RateLimit`] and
/// [`Error::NotReady`]) carries the failing step and the HTTP status. Messages state the step and
/// the status and never contain credentials, cookies, CSRF tokens, response bodies or URL query
/// strings.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum Error {
    /// The login flow of mijn.ista.nl failed.
    #[error("{message}")]
    Authentication {
        /// Human readable message naming the failing step.
        message: String,
        /// The step of the login flow that failed.
        step: AuthenticationStep,
        /// HTTP status of the failing request, when there was one.
        status: Option<u16>,
        /// The HTTP error that caused the failure, when there was one.
        #[source]
        source: Option<Box<Self>>,
    },
    /// The server answered with a non-success HTTP status.
    #[error("{message}")]
    Http {
        /// Human readable message.
        message: String,
        /// HTTP status code.
        status: u16,
        /// Label of the request that failed, for example `UserValues`.
        step: String,
    },
    /// HTTP 404.
    #[error("{message}")]
    NotFound {
        /// Human readable message.
        message: String,
        /// HTTP status code, normally 404.
        status: u16,
        /// Label of the request that failed.
        step: String,
    },
    /// HTTP 410.
    #[error("{message}")]
    Gone {
        /// Human readable message.
        message: String,
        /// HTTP status code, normally 410.
        status: u16,
        /// Label of the request that failed.
        step: String,
    },
    /// HTTP 429.
    #[error("{message}")]
    RateLimit {
        /// Human readable message.
        message: String,
        /// Label of the request that failed.
        step: String,
        /// Value of the `Retry-After` header in seconds, when present.
        retry_after_seconds: Option<u64>,
    },
    /// HTTP 425: the server is still preparing the data. `MonthValues` does this for minutes
    /// after a first request.
    #[error("{message}")]
    NotReady {
        /// Human readable message.
        message: String,
        /// Label of the request that failed.
        step: String,
        /// Value of the `Retry-After` header in seconds, when present.
        retry_after_seconds: Option<u64>,
    },
    /// The request never produced an HTTP response (DNS, connect, TLS, timeout).
    #[error("{message}")]
    Transport {
        /// Human readable message with query strings removed from URLs.
        message: String,
        /// Label of the request that failed.
        step: String,
    },
    /// `max_requests_per_window` was exceeded; call `reset_stats()` before sending more requests.
    #[error("{message}")]
    RequestLimit {
        /// Human readable message.
        message: String,
    },
    /// Invalid configuration.
    #[error("{message}")]
    Configuration {
        /// Human readable message.
        message: String,
    },
    /// Any other failure: undecodable response, changed HTML structure, unparsable date.
    #[error("{message}")]
    Client {
        /// Human readable message.
        message: String,
    },
}

/// Convenient result alias used throughout the crate.
pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    /// Creates a generic client error.
    #[must_use]
    pub fn client<S: Into<String>>(message: S) -> Self {
        Self::Client {
            message: message.into(),
        }
    }

    /// Creates a configuration error.
    #[must_use]
    pub fn configuration<S: Into<String>>(message: S) -> Self {
        Self::Configuration {
            message: message.into(),
        }
    }

    /// Creates a plain HTTP error.
    #[must_use]
    pub fn http<S: Into<String>, T: Into<String>>(message: S, status: u16, step: T) -> Self {
        Self::Http {
            message: message.into(),
            status,
            step: step.into(),
        }
    }

    /// Creates a not-ready error (HTTP 425).
    #[must_use]
    pub fn not_ready<S: Into<String>, T: Into<String>>(
        message: S,
        step: T,
        retry_after_seconds: Option<u64>,
    ) -> Self {
        Self::NotReady {
            message: message.into(),
            step: step.into(),
            retry_after_seconds,
        }
    }

    /// Creates a rate limit error (HTTP 429).
    #[must_use]
    pub fn rate_limit<S: Into<String>, T: Into<String>>(
        message: S,
        step: T,
        retry_after_seconds: Option<u64>,
    ) -> Self {
        Self::RateLimit {
            message: message.into(),
            step: step.into(),
            retry_after_seconds,
        }
    }

    /// Creates an authentication error without a cause.
    #[must_use]
    pub fn authentication<S: Into<String>>(
        message: S,
        step: AuthenticationStep,
        status: Option<u16>,
    ) -> Self {
        Self::Authentication {
            message: message.into(),
            step,
            status,
            source: None,
        }
    }

    /// The error message.
    #[must_use]
    pub fn message(&self) -> &str {
        match self {
            Self::Authentication { message, .. }
            | Self::Http { message, .. }
            | Self::NotFound { message, .. }
            | Self::Gone { message, .. }
            | Self::RateLimit { message, .. }
            | Self::NotReady { message, .. }
            | Self::Transport { message, .. }
            | Self::RequestLimit { message }
            | Self::Configuration { message }
            | Self::Client { message } => message,
        }
    }

    /// The HTTP status, when the error originated from a response.
    #[must_use]
    pub fn status(&self) -> Option<u16> {
        match self {
            Self::Authentication { status, .. } => *status,
            Self::Http { status, .. }
            | Self::NotFound { status, .. }
            | Self::Gone { status, .. } => Some(*status),
            Self::RateLimit { .. } => Some(429),
            Self::NotReady { .. } => Some(425),
            _ => None,
        }
    }

    /// Label of the failing request, for HTTP and transport errors.
    #[must_use]
    pub fn step(&self) -> Option<&str> {
        match self {
            Self::Http { step, .. }
            | Self::NotFound { step, .. }
            | Self::Gone { step, .. }
            | Self::RateLimit { step, .. }
            | Self::NotReady { step, .. }
            | Self::Transport { step, .. } => Some(step),
            _ => None,
        }
    }

    /// The `Retry-After` value in seconds of a 425 or 429 answer.
    #[must_use]
    pub fn retry_after_seconds(&self) -> Option<u64> {
        match self {
            Self::RateLimit {
                retry_after_seconds,
                ..
            }
            | Self::NotReady {
                retry_after_seconds,
                ..
            } => *retry_after_seconds,
            _ => None,
        }
    }

    /// True for every variant that carries an HTTP status of a server response.
    #[must_use]
    pub fn is_http(&self) -> bool {
        matches!(
            self,
            Self::Http { .. }
                | Self::NotFound { .. }
                | Self::Gone { .. }
                | Self::RateLimit { .. }
                | Self::NotReady { .. }
        )
    }

    /// True for [`Error::NotReady`].
    #[must_use]
    pub fn is_not_ready(&self) -> bool {
        matches!(self, Self::NotReady { .. })
    }

    /// True for [`Error::Authentication`].
    #[must_use]
    pub fn is_authentication(&self) -> bool {
        matches!(self, Self::Authentication { .. })
    }
}
