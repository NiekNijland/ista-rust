//! Infrastructure: HTTP transport, clock, cache, cookie jar, request engine and the login flow.
//!
//! These are the building blocks the [`Ista`](crate::Ista) client is made of. They are public so
//! they can be tested and replaced, but they follow the portal closely and may change with it.

mod authenticator;
mod cache;
mod clock;
mod cookies;
mod engine;
mod headers;
mod html;
mod http_date;
mod portal_pages;
mod random;
mod request;
mod sanitize;
mod session;
mod stats;
mod transport;
pub(crate) mod value;

pub use authenticator::{AuthenticationStep, Authenticator};
pub use cache::{Cache, CacheStore, MemoryCache};
pub use clock::{Clock, TokioClock};
pub use cookies::CookieStore;
pub use engine::{EngineSettings, HttpEngine};
pub use headers::BrowserHeaders;
pub use html::{Attributes, HtmlDocument, HtmlForm, SelectOption};
pub use portal_pages::PortalPages;
pub use request::{RequestKind, TransportRequest, TransportResponse};
pub use session::Session;
pub use stats::Stats;
pub use transport::{
    BoxFuture, HttpRequest, HttpResponse, HttpTransport, Method, ReqwestTransport, TransportError,
};
