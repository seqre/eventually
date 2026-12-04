//! Errors of API handlers, answered as problem details (`crate::project::problem_details`).

use cot::StatusCode;

/// An error a client can do something about.
#[derive(Debug, thiserror::Error)]
pub(crate) enum ApiError {
    #[error("log in or send an API token")]
    Unauthenticated,
    #[error("wrong username or password")]
    WrongCredentials,
    #[error("automatic login is off")]
    NoAutoLogin,
    #[error("only this server's own pages can log in automatically")]
    CrossSite,
    #[error("only the admin can do this")]
    AdminOnly,
    #[error("only the category's owner can do this")]
    OwnerOnly,
    #[error("{0} not found")]
    NotFound(&'static str),
    #[error("{0}")]
    Invalid(String),
    #[error("{0}")]
    Conflict(String),
}

impl ApiError {
    pub(crate) fn invalid(message: impl Into<String>) -> Self {
        Self::Invalid(message.into())
    }

    pub(crate) fn conflict(message: impl Into<String>) -> Self {
        Self::Conflict(message.into())
    }

    fn status(&self) -> StatusCode {
        match self {
            Self::Unauthenticated | Self::WrongCredentials => StatusCode::UNAUTHORIZED,
            Self::AdminOnly | Self::OwnerOnly | Self::CrossSite => StatusCode::FORBIDDEN,
            Self::NotFound(_) | Self::NoAutoLogin => StatusCode::NOT_FOUND,
            Self::Invalid(_) => StatusCode::BAD_REQUEST,
            Self::Conflict(_) => StatusCode::CONFLICT,
        }
    }
}

impl From<ApiError> for cot::Error {
    fn from(error: ApiError) -> Self {
        let status = error.status();
        cot::Error::with_status(error, status)
    }
}
