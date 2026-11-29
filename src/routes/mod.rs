use worker::*;

/// Fan out a request to the module that owns its route prefix.
///
/// The API is mounted at `/panel/api/*` — the exact prefix the React panel
/// frontend in `web/` already calls — so the upstream UI works unmodified.
/// `/api/*` is accepted as an alias.
pub async fn dispatch(state: &crate::AppState, req: Request) -> Result<Response> {
    let path = req.path();
    let path = path.trim_start_matches('/');

    let route = path
        .strip_prefix("panel/api/")
        .or_else(|| path.strip_prefix("api/"))
        .unwrap_or(path);

    let resp = match route {
        r if r.starts_with("auth") || r == "login" || r == "logout" => {
            crate::routes::auth::handle(state, req, route).await
        }
        r if r.starts_with("nodes") => crate::routes::nodes::handle(state, req, r).await,
        r if r.starts_with("inbounds") => crate::routes::inbounds::handle(state, req, r).await,
        r if r.starts_with("clients") => crate::routes::clients::handle(state, req, r).await,
        r if r.starts_with("hosts") => crate::routes::hosts::handle(state, req, r).await,
        r if r.starts_with("groups") => crate::routes::groups::handle(state, req, r).await,
        r if r.starts_with("server") => crate::routes::server::handle(state, req, r).await,
        r if r.starts_with("setting") => crate::routes::settings::handle(state, req, r).await,
        r if r.starts_with("sub") => crate::routes::sub::handle(state, req, r).await,
        _ => crate::fail("not found"),
    };

    match resp {
        Ok(r) => Ok(r),
        Err(e) => crate::fail(e.to_string()),
    }
}

pub mod auth;
pub mod clients;
pub mod groups;
pub mod hosts;
pub mod inbounds;
pub mod nodes;
pub mod server;
pub mod settings;
pub mod sub;
pub mod support;
