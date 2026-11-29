//! Map Cloudflare errors into the shared error type.

use xui_core::error::ApiError;

pub fn map<E: std::fmt::Display>(e: E) -> ApiError {
    ApiError::storage(e.to_string())
}
