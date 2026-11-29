use worker::*;

#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    #[error("{0}")]
    BadRequest(String),
    #[error("unauthorized")]
    Unauthorized,
    #[error("not found")]
    NotFound,
    #[error("worker: {0}")]
    Worker(String),
    #[error("db: {0}")]
    Db(String),
    #[error("node: {0}")]
    Node(String),
}

impl From<worker::Error> for ApiError {
    fn from(e: worker::Error) -> Self {
        ApiError::Worker(e.to_string())
    }
}

impl From<ApiError> for worker::Error {
    fn from(e: ApiError) -> Self {
        worker::Error::RustError(e.to_string())
    }
}

/// Copy every header from `src` onto `dst` (used to attach Set-Cookie).
pub fn extend_headers(dst: &mut Headers, src: &Headers) {
    for (k, v) in src.entries() {
        let _ = dst.append(&k, &v);
    }
}

impl From<D1Error> for ApiError {
    fn from(e: D1Error) -> Self {
        ApiError::Db(e.to_string())
    }
}

impl From<serde_json::Error> for ApiError {
    fn from(e: serde_json::Error) -> Self {
        ApiError::BadRequest(format!("invalid json: {e}"))
    }
}
