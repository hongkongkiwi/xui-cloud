use worker::*;

use crate::error::ApiError;

/// Read and parse a JSON body, mapping errors to a 400-class ApiError.
pub async fn body_json<T: serde::de::DeserializeOwned>(mut req: Request) -> Result<T, ApiError> {
    let text = req.text().await.map_err(ApiError::from)?;
    serde_json::from_str(&text).map_err(ApiError::from)
}

/// Query-string lookup that does not require a full URL parse.
pub fn query_param(req: &Request, name: &str) -> Option<String> {
    let url = req.url().ok()?;
    url.query_pairs()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.to_string())
}

pub fn json_ok<T: serde::Serialize>(obj: T) -> Result<Response> {
    crate::ok(obj)
}

pub fn json_fail(msg: impl Into<String>) -> Result<Response> {
    crate::fail(msg)
}
