use worker::*;

/// Placeholder: implemented against the 3x-ui /panel/api/inbounds contract.
pub async fn handle(_state: &crate::AppState, _req: Request, _route: &str) -> Result<Response> {
    crate::fail("not implemented")
}
