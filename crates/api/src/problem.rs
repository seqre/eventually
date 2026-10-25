//! Errors.

use serde::{Deserialize, Serialize};

/// An error response under `/api`: a problem details object (RFC 9457), sent as
/// `application/problem+json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct Problem {
    /// The problem type. Always `about:blank`: the status code says what kind of problem it is.
    #[serde(rename = "type")]
    pub kind: String,
    /// The reason phrase of the status code, such as "Not Found".
    pub title: String,
    /// The HTTP status code.
    pub status: u16,
    /// What went wrong, for a person to read. Left out for server errors.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}
