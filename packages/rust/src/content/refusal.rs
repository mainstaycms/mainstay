use laravel::errors::Status;

pub const UNLISTED_REQUEST_ID: &str = "unlisted";

/// What the content API answers when it declines a request. The wording is for the client, so it
/// is carried in the message instead of left to the framework's status text.
#[derive(Debug, PartialEq, thiserror::Error, Status)]
pub enum Refusal {
    #[error("{0}")]
    #[status(401)]
    Unauthenticated(String),

    /// The `401` of a handle nobody may read, which is the same answer for every such handle.
    #[error("this needs an API token")]
    #[status(401)]
    Unlisted,

    #[error("{0}")]
    #[status(403)]
    Forbidden(String),

    #[error("{0}")]
    #[status(404)]
    NotFound(String),

    #[error("{0}")]
    #[status(413)]
    TooLarge(String),

    #[error("{0}")]
    #[status(422)]
    Unprocessable(String),
}

impl Refusal {
    /// A `401`, which alone of the refusals carries a header naming the scheme to use.
    pub fn unauthenticated(message: impl Into<String>) -> laravel::Error {
        laravel::Error::from(Self::Unauthenticated(message.into())).with_header("www-authenticate", "Bearer")
    }

    /// What nobody is answered for a handle it is not listed. The framework gives every response its own
    /// `x-request-id` unless one is set, which would tell two such answers apart, so this one is set.
    pub fn unlisted() -> laravel::Error {
        laravel::Error::from(Self::Unlisted)
            .with_header("www-authenticate", "Bearer")
            .with_header("x-request-id", UNLISTED_REQUEST_ID)
    }

    pub fn forbidden(message: impl Into<String>) -> Self {
        Self::Forbidden(message.into())
    }

    pub fn too_large(message: impl Into<String>) -> Self {
        Self::TooLarge(message.into())
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::NotFound(message.into())
    }

    pub fn unprocessable(message: impl Into<String>) -> Self {
        Self::Unprocessable(message.into())
    }
}
