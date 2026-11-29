//! reqwest implementation of the node transport.

use xui_core::error::ApiError;
use xui_core::transport::HttpTransport;

pub struct ReqwestTransport {
    client: reqwest::Client,
    timeout_ms: u64,
}

impl ReqwestTransport {
    pub fn new(timeout_ms: u64) -> Self {
        let client = reqwest::Client::builder()
            // Certificate pinning and custom CA trust are deliberately left to
            // the deployment; never disable verification here.
            .build()
            .expect("reqwest client");
        Self { client, timeout_ms }
    }
}

#[async_trait::async_trait]
impl HttpTransport for ReqwestTransport {
    async fn request(
        &self,
        method: &str,
        url: &str,
        bearer: Option<&str>,
        body: Option<&[u8]>,
        timeout_ms: u64,
    ) -> Result<(u16, Vec<u8>), ApiError> {
        let timeout = std::time::Duration::from_millis(if timeout_ms == 0 {
            self.timeout_ms
        } else {
            timeout_ms
        });

        let mut req = match method {
            "POST" => self.client.post(url),
            "PUT" => self.client.put(url),
            "DELETE" => self.client.delete(url),
            _ => self.client.get(url),
        }
        .timeout(timeout)
        .header("Accept", "application/json");

        if let Some(t) = bearer {
            req = req.bearer_auth(t);
        }
        if let Some(b) = body {
            req = req
                .header("Content-Type", "application/json")
                .body(b.to_vec());
        }

        let resp = req.send().await.map_err(|e| ApiError::Node(e.to_string()))?;
        let status = resp.status().as_u16();
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| ApiError::Node(e.to_string()))?
            .to_vec();
        Ok((status, bytes))
    }

    async fn sleep_ms(&self, ms: u64) {
        tokio::time::sleep(std::time::Duration::from_millis(ms)).await;
    }

    async fn provider_request(
        &self,
        method: &str,
        url: &str,
        api_key: &str,
        idempotency: Option<&str>,
        body: Option<&[u8]>,
        timeout_ms: u64,
    ) -> Result<(u16, Vec<u8>), ApiError> {
        self.provider_call(method, url, api_key, idempotency, None, body, timeout_ms)
            .await
    }

    async fn provider_request_confirmed(
        &self,
        method: &str,
        url: &str,
        api_key: &str,
        confirm: Option<&str>,
        idempotency: Option<&str>,
        timeout_ms: u64,
    ) -> Result<(u16, Vec<u8>), ApiError> {
        self.provider_call(method, url, api_key, idempotency, confirm, None, timeout_ms)
            .await
    }
}

impl ReqwestTransport {
    #[allow(clippy::too_many_arguments)]
    async fn provider_call(
        &self,
        method: &str,
        url: &str,
        api_key: &str,
        idempotency: Option<&str>,
        confirm: Option<&str>,
        body: Option<&[u8]>,
        timeout_ms: u64,
    ) -> Result<(u16, Vec<u8>), xui_core::error::ApiError> {
        let timeout = std::time::Duration::from_millis(if timeout_ms == 0 {
            self.timeout_ms
        } else {
            timeout_ms
        });
        let mut req = match method {
            "POST" => self.client.post(url),
            "PUT" => self.client.put(url),
            "DELETE" => self.client.delete(url),
            "PATCH" => self.client.patch(url),
            _ => self.client.get(url),
        }
        .timeout(timeout)
        .header("Accept", "application/json")
        .header("X-API-Key", api_key);

        if let Some(key) = idempotency {
            req = req.header("Idempotency-Key", key);
        }
        if let Some(id) = confirm {
            req = req.header("X-Confirm-Delete", id);
        }
        if let Some(b) = body {
            req = req.header("Content-Type", "application/json").body(b.to_vec());
        }

        let resp = req
            .send()
            .await
            .map_err(|e| xui_core::error::ApiError::Node(e.to_string()))?;
        let status = resp.status().as_u16();
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| xui_core::error::ApiError::Node(e.to_string()))?
            .to_vec();
        Ok((status, bytes))
    }
}
