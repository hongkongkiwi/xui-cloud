use serde_json::Value;

use crate::error::ApiError;
use crate::routes::Ctx;
use crate::store::Store;
use crate::transport::HttpTransport;

pub async fn handle<S: Store, T: HttpTransport>(
    _ctx: &Ctx<'_, S, T>,
    _route: &str,
    _method: &str,
    _body: Option<&Value>,
) -> Result<Value, ApiError> {
    Err(ApiError::NotFound)
}
