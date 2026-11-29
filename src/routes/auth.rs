use worker::*;

use crate::auth::{hash_password, Session};
use crate::error::ApiError;

pub async fn handle(state: &crate::AppState, req: Request, route: &str) -> Result<Response> {
    match (route, req.method()) {
        ("auth/login", Method::Post) => {
            let body = crate::util::json::body_json::<LoginForm>(req).await?;
            let res = state
                .db
                .prepare("SELECT id, username, password FROM users WHERE username = ?1")
                .bind(&[body.username.clone().into()])?
                .all()
                .await?;
            let rows: Vec<UserRow> = res.results()?;
            let user = rows
                .into_iter()
                .find(|u| u.password == hash_password(&u.username, &body.password))
                .ok_or(ApiError::Unauthorized)?;
            let headers = Session::issue(&state.env, user.id, &user.username)?;
            let mut resp = crate::ok(serde_json::json!({ "username": user.username }))?;
            crate::error::extend_headers(resp.headers_mut(), &headers);
            Ok(resp)
        }

        ("auth/logout", Method::Post) => {
            let mut resp = crate::ok(serde_json::Value::Null)?;
            crate::error::extend_headers(resp.headers_mut(), &Session::clear_cookie()?);
            Ok(resp)
        }

        ("auth/session", Method::Get) => match Session::from_request(&state.env, &req) {
            Some(s) => crate::ok(serde_json::json!({ "username": s.username, "exp": s.exp })),
            None => crate::fail("not authenticated"),
        },

        _ => crate::fail("not found"),
    }
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct LoginForm {
    username: String,
    password: String,
}

#[derive(Debug, serde::Deserialize)]
struct UserRow {
    id: i64,
    username: String,
    password: String,
}
