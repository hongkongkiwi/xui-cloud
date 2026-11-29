//! Metered usage for the caller's tenant.

use serde_json::{json, Value};

use crate::error::ApiError;
use crate::routes::Ctx;
use crate::store::Store;
use crate::transport::HttpTransport;

pub async fn handle<S: Store, T: HttpTransport>(
    ctx: &Ctx<'_, S, T>,
    route: &str,
    method: &str,
    _body: Option<&Value>,
) -> Result<Value, ApiError> {
    match (route, method) {
        ("usage", "GET") => {
            // Current billing period: the active subscription window, else the
            // current calendar month.
            let period_start = match ctx.store.subscription_for(ctx.tenant_id).await? {
                Some(s) => s.start_at,
                None => month_start(crate::auth::now_secs()),
            };
            let snapshot = ctx.store.usage_for(ctx.tenant_id, period_start).await?;
            let totals = ctx.store.tenant_totals(ctx.tenant_id).await?;
            Ok(json!({
                "periodStart": period_start,
                "snapshot": snapshot,
                "live": {
                    "trafficUp": totals.traffic_up,
                    "trafficDown": totals.traffic_down,
                    "clients": totals.client,
                    "inbounds": totals.inbound,
                    "nodes": totals.nodes,
                }
            }))
        }
        _ => Err(ApiError::NotFound),
    }
}

/// Unix seconds at the start of the UTC month containing `now`.
fn month_start(now: i64) -> i64 {
    let days = now.div_euclid(86_400);
    let mut year = 1970;
    let mut remaining = days;

    loop {
        let year_len = if is_leap(year) { 366 } else { 365 };
        if remaining < year_len {
            break;
        }
        remaining -= year_len;
        year += 1;
    }

    let mut month = 0;
    while remaining >= month_days(year, month) {
        remaining -= month_days(year, month);
        month += 1;
    }

    let days_before = days - remaining;
    days_before * 86_400
}

fn is_leap(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn month_days(year: i64, month: i64) -> i64 {
    match month {
        0 | 2 | 4 | 6 | 7 | 9 | 11 => 31,
        3 | 5 | 8 | 10 => 30,
        1 if is_leap(year) => 29,
        1 => 28,
        _ => 30,
    }
}

#[cfg(test)]
mod tests {
    use super::{is_leap, month_start};

    #[test]
    fn leap_years() {
        assert!(is_leap(2000));
        assert!(!is_leap(1900));
        assert!(is_leap(2024));
    }

    #[test]
    fn month_start_is_the_first_day() {
        // 2024-03-15T12:00:00Z -> 2024-03-01T00:00:00Z
        let mid = 1_710_504_000;
        let start = month_start(mid);
        assert_eq!(start % 86_400, 0, "must be midnight UTC");
        assert!(start <= mid);
        assert!(mid - start < 31 * 86_400);
        assert_eq!(start, 1_709_251_200);
    }
}
