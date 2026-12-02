use std::fmt;

/// What a successful login yields besides the cookies held by the engine: the CSRF token that
/// every API call must echo in the `X-CSRF-TOKEN-ista-NL_TP` header. Treat it like a credential.
#[derive(Clone, PartialEq)]
pub struct Session {
    /// CSRF token of the authenticated page.
    pub csrf_token: String,
    /// User key of the authenticated page, empty when the page has none.
    pub user_key: String,
    /// Unix time in seconds at which the session was created or last restored.
    pub created_at: f64,
}

impl Session {
    /// Creates a session.
    #[must_use]
    pub fn new<S: Into<String>, T: Into<String>>(
        csrf_token: S,
        user_key: T,
        created_at: f64,
    ) -> Self {
        Self {
            csrf_token: csrf_token.into(),
            user_key: user_key.into(),
            created_at,
        }
    }
}

impl fmt::Debug for Session {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Session")
            .field("created_at", &self.created_at)
            .finish_non_exhaustive()
    }
}
