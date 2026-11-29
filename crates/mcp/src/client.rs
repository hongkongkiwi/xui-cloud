//! HTTP client for the panel compatibility API.

use reqwest::Client;
use serde_json::Value;

pub struct PanelClient {
    http: Client,
    base_url: String,
    api_key: String,
}

impl PanelClient {
    pub fn new(base_url: String, api_key: String) -> Self {
        Self {
            http: Client::new(),
            base_url: base_url.trim_end_matches('/').to_string(),
            api_key,
        }
    }

    pub async fn get(&self, route: &str) -> Result<Value, String> {
        self.request(reqwest::Method::GET, route, None).await
    }

    pub async fn post(&self, route: &str, body: Value) -> Result<Value, String> {
        self.request(reqwest::Method::POST, route, Some(body)).await
    }

    async fn request(
        &self,
        method: reqwest::Method,
        route: &str,
        body: Option<Value>,
    ) -> Result<Value, String> {
        let url = format!("{}/panel/api/{}", self.base_url, route);
        let mut req = self.http.request(method, url);
        if !self.api_key.is_empty() {
            req = req.bearer_auth(&self.api_key);
        }
        if let Some(b) = body {
            req = req.json(&b);
        }
        let resp = req
            .send()
            .await
            .map_err(|e| format!("request failed: {e}"))?;
        let status = resp.status().as_u16();
        let text = resp.text().await.map_err(|e| e.to_string())?;
        let value: Value =
            serde_json::from_str(&text).unwrap_or_else(|_| Value::String(text.clone()));
        if value.get("success").and_then(|s| s.as_bool()) == Some(false) {
            let msg = value
                .get("msg")
                .and_then(|m| m.as_str())
                .unwrap_or("request failed");
            return Err(format!("{msg}"));
        }
        if status >= 400 {
            return Err(format!("HTTP {status}"));
        }
        Ok(value.get("obj").cloned().unwrap_or(value))
    }
}
