use serde::{Deserialize, Serialize};
use worker::*;

use crate::error::ApiError;

/// Shared by every collection endpoint: `{ page, pageSize }` 1-indexed.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Paging {
    #[serde(default = "one")]
    pub page: i64,
    #[serde(default = "fifty")]
    pub page_size: i64,
}

fn one() -> i64 {
    1
}

fn fifty() -> i64 {
    50
}

impl Paging {
    pub fn limit(&self) -> i64 {
        self.page_size.clamp(1, 500)
    }

    pub fn offset(&self) -> i64 {
        (self.page.max(1) - 1) * self.limit()
    }
}

/// 3x-ui list responses: `{ items, total }`.
#[derive(Debug, Serialize)]
pub struct Paged<T> {
    pub items: Vec<T>,
    pub total: i64,
}

impl<T> Paged<T> {
    pub fn new(items: Vec<T>, total: i64) -> Self {
        Self { items, total }
    }
}

/// Apply a JSON patch object onto an existing camelCase row.
pub fn merge_patch(row: &mut serde_json::Value, patch: &serde_json::Value) {
    if let (Some(dst), Some(src)) = (row.as_object_mut(), patch.as_object()) {
        for (k, v) in src {
            if !v.is_null() {
                dst.insert(k.clone(), v.clone());
            }
        }
    }
}

/// Deserialize a JSON column with a fallback instead of failing the row.
pub fn json_or_default<T: serde::de::DeserializeOwned + Default>(raw: &str) -> T {
    serde_json::from_str(raw).unwrap_or_default()
}

pub async fn count(db: &D1Database, sql: &str) -> Result<i64, ApiError> {
    let stmt = db.prepare(sql);
    let res: worker::d1::D1Result = stmt.all().await?;
    let rows: Vec<serde_json::Value> = res.results()?;
    let n = rows
        .first()
        .and_then(|v: &serde_json::Value| v.get("n").and_then(|n| n.as_i64()))
        .unwrap_or(0);
    Ok(n)
}
