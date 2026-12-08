use laravel::errors::Status;

/// What the content API answers when it declines a request. The wording is for the client, so it
/// is carried in the message instead of left to the framework's status text.
#[derive(Debug, PartialEq, thiserror::Error, Status)]
pub enum Refusal {
    #[error("{0}")]
    #[status(401)]
    Unauthenticated(String),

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
