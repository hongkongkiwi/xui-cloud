//! Cloudflare D1 implementation of `xui_core::store::Store`.

use async_trait::async_trait;
use serde_json::Value;
use worker::d1::D1Database;
use worker::*;
use xui_core::error::ApiError;
use xui_core::models::*;
use xui_core::store::{Store, UserRow};
use xui_core::tenant::*;

pub struct D1Store {
    db: D1Database,
}

impl D1Store {
    pub fn new(db: D1Database) -> Self {
        Self { db }
    }

    async fn all(&self, sql: &str, binds: Vec<Value>) -> Result<Vec<Value>, ApiError> {
        let stmt = self.db.prepare(sql);
        let stmt = if binds.is_empty() {
            stmt
        } else {
            stmt.bind(&to_js(binds).map_err(crate::error::map)?).map_err(crate::error::map)?
        };
        let res = stmt.all().await.map_err(crate::error::map)?;
        res.results::<Value>().map_err(crate::error::map)
    }

    async fn exec(&self, sql: &str, binds: Vec<Value>) -> Result<(), ApiError> {
        let stmt = self.db.prepare(sql);
        let stmt = if binds.is_empty() {
            stmt
        } else {
            stmt.bind(&to_js(binds).map_err(crate::error::map)?).map_err(crate::error::map)?
        };
        stmt.run().await.map_err(crate::error::map)?;
        Ok(())
    }

    async fn last_id(&self) -> Result<i64, ApiError> {
        let rows = self
            .all("SELECT last_insert_rowid() AS id", vec![])
            .await?;
        Ok(rows.first().map(|r| i64v(r, "id")).unwrap_or(0))
    }
}

fn to_js(vals: Vec<Value>) -> Result<Vec<worker::wasm_bindgen::JsValue>, ApiError> {
    use worker::wasm_bindgen::JsValue;
    Ok(vals
        .into_iter()
        .map(|v| match v {
            Value::String(s) => JsValue::from_str(&s),
            Value::Number(n) => n
                .as_i64()
                .map(|i| JsValue::from_f64(i as f64))
                .or_else(|| n.as_f64().map(JsValue::from_f64))
                .unwrap_or(JsValue::NULL),
            Value::Bool(b) => JsValue::from_bool(b),
            Value::Null => JsValue::NULL,
            other => JsValue::from_str(&other.to_string()),
        })
        .collect())
}

fn strv(v: &Value, k: &str) -> String {
    v.get(k).and_then(|x| x.as_str()).unwrap_or_default().to_string()
}
fn i64v(v: &Value, k: &str) -> i64 {
    v.get(k).and_then(|x| x.as_i64()).unwrap_or(0)
}
fn f64v(v: &Value, k: &str) -> f64 {
    v.get(k).and_then(|x| x.as_f64()).unwrap_or(0.0)
}
fn boolv(v: &Value, k: &str) -> bool {
    match v.get(k) {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_i64().unwrap_or(0) != 0,
        _ => false,
    }
}
fn json_arr(v: &Value, k: &str) -> Vec<String> {
    serde_json::from_str::<Vec<String>>(&strv(v, k)).unwrap_or_default()
}

fn node_row(v: &Value) -> Node {
    Node {
        id: i64v(v, "id"),
        tenant_id: i64v(v, "tenant_id"),
        name: strv(v, "name"),
        remark: strv(v, "remark"),
        scheme: strv(v, "scheme"),
        address: strv(v, "address"),
        port: i64v(v, "port"),
        base_path: strv(v, "base_path"),
        api_token: strv(v, "api_token"),
        enable: boolv(v, "enable"),
        allow_private_address: boolv(v, "allow_private_address"),
        tls_verify_mode: strv(v, "tls_verify_mode"),
        pinned_cert_sha256: strv(v, "pinned_cert_sha256"),
        inbound_sync_mode: strv(v, "inbound_sync_mode"),
        inbound_tags: json_arr(v, "inbound_tags"),
        outbound_tag: strv(v, "outbound_tag"),
        guid: strv(v, "guid"),
        status: strv(v, "status"),
        last_heartbeat: i64v(v, "last_heartbeat"),
        latency_ms: i64v(v, "latency_ms"),
        xray_version: strv(v, "xray_version"),
        panel_version: strv(v, "panel_version"),
        cpu_pct: f64v(v, "cpu_pct"),
        mem_pct: f64v(v, "mem_pct"),
        uptime_secs: i64v(v, "uptime_secs"),
        net_up: i64v(v, "net_up"),
        net_down: i64v(v, "net_down"),
        last_error: strv(v, "last_error"),
        xray_state: strv(v, "xray_state"),
        xray_error: strv(v, "xray_error"),
        created_at: i64v(v, "created_at"),
        updated_at: i64v(v, "updated_at"),
    }
}

fn inbound_row(v: &Value) -> Inbound {
    Inbound {
        id: i64v(v, "id"),
        tenant_id: i64v(v, "tenant_id"),
        user_id: i64v(v, "user_id"),
        up: i64v(v, "up"),
        down: i64v(v, "down"),
        total: i64v(v, "total"),
        remark: strv(v, "remark"),
        enable: boolv(v, "enable"),
        expiry_time: i64v(v, "expiry_time"),
        traffic_reset: strv(v, "traffic_reset"),
        traffic_reset_day: i64v(v, "traffic_reset_day"),
        last_traffic_reset_time: i64v(v, "last_traffic_reset_time"),
        listen: strv(v, "listen"),
        port: i64v(v, "port"),
        protocol: strv(v, "protocol"),
        settings: strv(v, "settings"),
        stream_settings: strv(v, "stream_settings"),
        tag: strv(v, "tag"),
        sniffing: strv(v, "sniffing"),
        node_id: v.get("node_id").and_then(|x| x.as_i64()),
        sub_sort_index: i64v(v, "sub_sort_index"),
        exclude_from_sub: boolv(v, "exclude_from_sub"),
        origin_node_guid: strv(v, "origin_node_guid"),
        created_at: i64v(v, "created_at"),
        updated_at: i64v(v, "updated_at"),
    }
}

fn client_from_payload(v: &Value) -> Client {
    serde_json::from_str::<Client>(&strv(v, "payload")).unwrap_or_else(|_| Client {
        id: None,
        security: String::new(),
        password: None,
        flow: None,
        auth: None,
        email: strv(v, "email"),
        limit_ip: 0,
        total_gb: 0,
        expiry_time: 0,
        enable: boolv(v, "enable"),
        tg_id: 0,
        sub_id: String::new(),
        group: None,
        comment: String::new(),
        reset: 0,
        reset_day: 0,
        reset_weekday: 0,
        reset_max: 0,
        created_at: 0,
        updated_at: 0,
    })
}

fn traffic_row(v: &Value) -> ClientTraffic {
    ClientTraffic {
        id: i64v(v, "id"),
        tenant_id: i64v(v, "tenant_id"),
        inbound_id: i64v(v, "inbound_id"),
        enable: boolv(v, "enable"),
        email: strv(v, "email"),
        up: i64v(v, "up"),
        down: i64v(v, "down"),
        total: i64v(v, "total"),
        expiry_time: i64v(v, "expiry_time"),
        reset: i64v(v, "reset"),
        reset_day: i64v(v, "reset_day"),
        reset_weekday: i64v(v, "reset_weekday"),
        reset_max: i64v(v, "reset_max"),
        reset_count: i64v(v, "reset_count"),
        last_online: i64v(v, "last_online"),
    }
}

fn host_row(v: &Value) -> Host {
    Host {
        id: i64v(v, "id"),
        tenant_id: i64v(v, "tenant_id"),
        remark: strv(v, "remark"),
        address: strv(v, "address"),
        port: i64v(v, "port"),
        path: strv(v, "path"),
        sni: strv(v, "sni"),
        host: strv(v, "host"),
        security: strv(v, "security"),
        tags: json_arr(v, "tags"),
        enable: boolv(v, "enable"),
    }
}

fn group_row(v: &Value) -> ClientGroup {
    ClientGroup {
        id: i64v(v, "id"),
        tenant_id: i64v(v, "tenant_id"),
        name: strv(v, "name"),
        remark: strv(v, "remark"),
    }
}

fn provision_row(v: &Value) -> NodeProvision {
    NodeProvision {
        id: i64v(v, "id"),
        tenant_id: i64v(v, "tenant_id"),
        node_id: v.get("node_id").and_then(|x| x.as_i64()),
        provider: strv(v, "provider"),
        mode: strv(v, "mode"),
        template: strv(v, "template"),
        region: strv(v, "region"),
        instance_id: strv(v, "instance_id"),
        state: strv(v, "state"),
        last_active: i64v(v, "last_active"),
        last_scale: i64v(v, "last_scale"),
        idle_seconds: i64v(v, "idle_seconds"),
        max_runtime_seconds: i64v(v, "max_runtime_seconds"),
        monthly_budget_cents: i64v(v, "monthly_budget_cents"),
        spent_cents: i64v(v, "spent_cents"),
        last_error: strv(v, "last_error"),
        created_at: i64v(v, "created_at"),
        updated_at: i64v(v, "updated_at"),
    }
}

fn outbound_row(v: &Value) -> OutboundProxy {
    OutboundProxy {
        id: i64v(v, "id"),
        tenant_id: i64v(v, "tenant_id"),
        name: strv(v, "name"),
        kind: strv(v, "kind"),
        address: strv(v, "address"),
        port: i64v(v, "port"),
        username: strv(v, "username"),
        password: strv(v, "password"),
        settings: strv(v, "settings"),
        enable: boolv(v, "enable"),
        created_at: i64v(v, "created_at"),
    }
}

fn routing_row(v: &Value) -> RoutingRule {
    RoutingRule {
        id: i64v(v, "id"),
        tenant_id: i64v(v, "tenant_id"),
        node_id: v.get("node_id").and_then(|x| x.as_i64()),
        name: strv(v, "name"),
        priority: i64v(v, "priority"),
        match_kind: strv(v, "match_kind"),
        match_value: strv(v, "match_value"),
        inbound_tags: json_arr(v, "inbound_tags"),
        targets: json_arr(v, "targets"),
        strategy: strv(v, "strategy"),
        enable: boolv(v, "enable"),
        created_at: i64v(v, "created_at"),
        updated_at: i64v(v, "updated_at"),
    }
}

fn tenant_row(v: &Value) -> Tenant {
    Tenant {
        id: i64v(v, "id"),
        name: strv(v, "name"),
        slug: strv(v, "slug"),
        remark: strv(v, "remark"),
        enable: boolv(v, "enable"),
        created_at: i64v(v, "created_at"),
        updated_at: i64v(v, "updated_at"),
    }
}

fn plan_row(v: &Value) -> Plan {
    Plan {
        id: i64v(v, "id"),
        name: strv(v, "name"),
        slug: strv(v, "slug"),
        price_cents: i64v(v, "price_cents"),
        currency: strv(v, "currency"),
        interval: strv(v, "interval"),
        traffic_bytes: i64v(v, "traffic_bytes"),
        client_limit: i64v(v, "client_limit"),
        inbound_limit: i64v(v, "inbound_limit"),
        node_limit: i64v(v, "node_limit"),
        tenant_limit: i64v(v, "tenant_limit"),
        enable: boolv(v, "enable"),
        created_at: i64v(v, "created_at"),
    }
}

fn sub_row(v: &Value) -> Subscription {
    Subscription {
        id: i64v(v, "id"),
        tenant_id: i64v(v, "tenant_id"),
        plan_id: i64v(v, "plan_id"),
        status: strv(v, "status"),
        start_at: i64v(v, "start_at"),
        end_at: i64v(v, "end_at"),
        auto_renew: boolv(v, "auto_renew"),
        created_at: i64v(v, "created_at"),
    }
}

fn invoice_row(v: &Value) -> Invoice {
    Invoice {
        id: i64v(v, "id"),
        tenant_id: i64v(v, "tenant_id"),
        subscription_id: i64v(v, "subscription_id"),
        amount_cents: i64v(v, "amount_cents"),
        currency: strv(v, "currency"),
        status: strv(v, "status"),
        period_start: i64v(v, "period_start"),
        period_end: i64v(v, "period_end"),
        paid_at: i64v(v, "paid_at"),
        created_at: i64v(v, "created_at"),
    }
}

fn usage_row(v: &Value) -> UsageSnapshot {
    UsageSnapshot {
        id: i64v(v, "id"),
        tenant_id: i64v(v, "tenant_id"),
        period_start: i64v(v, "period_start"),
        period_end: i64v(v, "period_end"),
        traffic_up: i64v(v, "traffic_up"),
        traffic_down: i64v(v, "traffic_down"),
        clients: i64v(v, "clients"),
        inbounds: i64v(v, "inbounds"),
        nodes: i64v(v, "nodes"),
    }
}

fn key_row(v: &Value) -> ApiKey {
    ApiKey {
        id: i64v(v, "id"),
        tenant_id: i64v(v, "tenant_id"),
        name: strv(v, "name"),
        prefix: strv(v, "prefix"),
        scope: strv(v, "scope"),
        enabled: boolv(v, "enabled"),
        created_at: i64v(v, "created_at"),
        last_used_at: i64v(v, "last_used_at"),
    }
}

fn now() -> i64 {
    (worker::Date::now().as_millis() / 1000) as i64
}

#[cfg(target_arch = "wasm32")]
#[async_trait::async_trait(?Send)]
impl Store for D1Store {
    async fn ping(&self) -> Result<(), ApiError> {
        self.all("SELECT 1 AS n", vec![]).await.map(|_| ())
    }

    async fn nodes(&self) -> Result<Vec<Node>, ApiError> {
        Ok(self
            .all("SELECT * FROM nodes ORDER BY name", vec![])
            .await?
            .iter()
            .map(node_row)
            .collect())
    }

    async fn nodes_for(&self, tenant_id: i64) -> Result<Vec<Node>, ApiError> {
        Ok(self
            .all("SELECT * FROM nodes WHERE tenant_id = ? ORDER BY name", vec![v(tenant_id)])
            .await?
            .iter()
            .map(node_row)
            .collect())
    }

    async fn node(&self, id: i64) -> Result<Option<Node>, ApiError> {
        Ok(self
            .all("SELECT * FROM nodes WHERE id = ?", vec![v(id)])
            .await?
            .first()
            .map(node_row))
    }

    async fn node_create(&self, n: &Node) -> Result<i64, ApiError> {
        let t = now();
        self.exec(
            "INSERT INTO nodes (tenant_id,name,remark,scheme,address,port,base_path,api_token,enable,\
             allow_private_address,tls_verify_mode,pinned_cert_sha256,inbound_sync_mode,inbound_tags,\
             outbound_tag,status,created_at,updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,'unknown',?16,?16)",
            vec![
                v(n.tenant_id), s(&n.name), s(&n.remark), s(&n.scheme), s(&n.address),
                v(n.port), s(&n.base_path), s(&n.api_token), v(n.enable as i64),
                v(n.allow_private_address as i64), s(&n.tls_verify_mode),
                s(&n.pinned_cert_sha256), s(&n.inbound_sync_mode),
                s(&serde_json::to_string(&n.inbound_tags).unwrap_or_else(|_| "[]".into())),
                s(&n.outbound_tag), v(t),
            ],
        )
        .await?;
        self.last_id().await
    }

    async fn node_update(&self, n: &Node) -> Result<(), ApiError> {
        self.exec(
            "UPDATE nodes SET name=?1,remark=?2,scheme=?3,address=?4,port=?5,base_path=?6,\
             api_token=?7,enable=?8,allow_private_address=?9,tls_verify_mode=?10,\
             pinned_cert_sha256=?11,inbound_sync_mode=?12,inbound_tags=?13,outbound_tag=?14,\
             updated_at=?15 WHERE id=?16 AND tenant_id=?17",
            vec![
                s(&n.name), s(&n.remark), s(&n.scheme), s(&n.address), v(n.port),
                s(&n.base_path), s(&n.api_token), v(n.enable as i64),
                v(n.allow_private_address as i64), s(&n.tls_verify_mode),
                s(&n.pinned_cert_sha256), s(&n.inbound_sync_mode),
                s(&serde_json::to_string(&n.inbound_tags).unwrap_or_else(|_| "[]".into())),
                s(&n.outbound_tag), v(now()), v(n.id), v(n.tenant_id),
            ],
        )
        .await
    }

    async fn node_delete(&self, id: i64) -> Result<(), ApiError> {
        self.exec("DELETE FROM nodes WHERE id = ?", vec![v(id)]).await
    }

    async fn node_set_enable(&self, id: i64, enable: bool) -> Result<(), ApiError> {
        self.exec(
            "UPDATE nodes SET enable=?1, updated_at=?2 WHERE id=?3",
            vec![v(enable as i64), v(now()), v(id)],
        )
        .await
    }

    async fn node_apply_heartbeat(&self, id: i64, p: &HeartbeatPatch) -> Result<(), ApiError> {
        self.exec(
            "UPDATE nodes SET status=?1,last_heartbeat=?2,latency_ms=?3,xray_version=?4,\
             panel_version=?5,cpu_pct=?6,mem_pct=?7,uptime_secs=?8,net_up=?9,net_down=?10,\
             last_error=?11,xray_state=?12,xray_error=?13,guid=?14,updated_at=?15 WHERE id=?16",
            vec![
                s(&p.status), v(now()), v(p.latency_ms), s(&p.xray_version),
                s(&p.panel_version), nf(p.cpu_pct), nf(p.mem_pct), v(p.uptime_secs as i64),
                v(p.net_up as i64), v(p.net_down as i64), s(&p.last_error), s(&p.xray_state),
                s(&p.xray_error), s(&p.guid), v(now()), v(id),
            ],
        )
        .await
    }

    async fn node_mark_offline(&self, id: i64, err: &str) -> Result<(), ApiError> {
        self.exec(
            "UPDATE nodes SET status='offline', last_error=?1, updated_at=?2 WHERE id=?3",
            vec![s(err), v(now()), v(id)],
        )
        .await
    }

    async fn inbounds(
        &self,
        tenant_id: i64,
        node_id: Option<i64>,
        offset: i64,
        limit: i64,
    ) -> Result<(Vec<Inbound>, i64), ApiError> {
        let rows = match node_id {
            Some(nid) => {
                self.all(
                    "SELECT * FROM inbounds WHERE tenant_id=?1 AND node_id=?2 ORDER BY id LIMIT ?3 OFFSET ?4",
                    vec![v(tenant_id), v(nid), v(limit), v(offset)],
                )
                .await?
            }
            None => {
                self.all(
                    "SELECT * FROM inbounds WHERE tenant_id=?1 ORDER BY id LIMIT ?2 OFFSET ?3",
                    vec![v(tenant_id), v(limit), v(offset)],
                )
                .await?
            }
        };
        let total = self
            .all(
                "SELECT COUNT(*) AS n FROM inbounds WHERE tenant_id = ?",
                vec![v(tenant_id)],
            )
            .await?
            .first()
            .map(|r| i64v(r, "n"))
            .unwrap_or(0);
        Ok((rows.iter().map(inbound_row).collect(), total))
    }

    async fn inbound(&self, id: i64) -> Result<Option<Inbound>, ApiError> {
        Ok(self
            .all("SELECT * FROM inbounds WHERE id = ?", vec![v(id)])
            .await?
            .first()
            .map(inbound_row))
    }

    async fn inbound_create(&self, ib: &Inbound) -> Result<i64, ApiError> {
        let t = now();
        self.exec(
            "INSERT INTO inbounds (tenant_id,user_id,up,down,total,remark,enable,expiry_time,\
             traffic_reset,traffic_reset_day,listen,port,protocol,settings,stream_settings,sniffing,\
             tag,node_id,sub_sort_index,exclude_from_sub,origin_node_guid,created_at,updated_at) \
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?22)",
            vec![
                v(ib.tenant_id), v(ib.user_id), v(ib.up), v(ib.down), v(ib.total),
                s(&ib.remark), v(ib.enable as i64), v(ib.expiry_time), s(&ib.traffic_reset),
                v(ib.traffic_reset_day), s(&ib.listen), v(ib.port), s(&ib.protocol),
                s(&ib.settings), s(&ib.stream_settings), s(&ib.sniffing), s(&ib.tag),
                ib.node_id.map(v).unwrap_or(Value::Null), v(ib.sub_sort_index),
                v(ib.exclude_from_sub as i64), s(&ib.origin_node_guid), v(t),
            ],
        )
        .await?;
        self.last_id().await
    }

    async fn inbound_update(&self, ib: &Inbound) -> Result<(), ApiError> {
        self.exec(
            "UPDATE inbounds SET remark=?1,enable=?2,expiry_time=?3,listen=?4,port=?5,\
             protocol=?6,settings=?7,stream_settings=?8,sniffing=?9,tag=?10,node_id=?11,\
             sub_sort_index=?12,exclude_from_sub=?13,updated_at=?14 WHERE id=?15 AND tenant_id=?16",
            vec![
                s(&ib.remark), v(ib.enable as i64), v(ib.expiry_time), s(&ib.listen),
                v(ib.port), s(&ib.protocol), s(&ib.settings), s(&ib.stream_settings),
                s(&ib.sniffing), s(&ib.tag), ib.node_id.map(v).unwrap_or(Value::Null),
                v(ib.sub_sort_index), v(ib.exclude_from_sub as i64), v(now()), v(ib.id),
                v(ib.tenant_id),
            ],
        )
        .await
    }

    async fn inbound_delete(&self, id: i64) -> Result<(), ApiError> {
        self.exec("DELETE FROM inbounds WHERE id = ?", vec![v(id)]).await
    }

    async fn inbound_set_enable(&self, id: i64, enable: bool) -> Result<(), ApiError> {
        self.exec(
            "UPDATE inbounds SET enable=?1, updated_at=?2 WHERE id=?3",
            vec![v(enable as i64), v(now()), v(id)],
        )
        .await
    }

    async fn clients(
        &self,
        tenant_id: i64,
        search: &str,
        offset: i64,
        limit: i64,
    ) -> Result<(Vec<Client>, i64), ApiError> {
        let like = format!("%{}%", search);
        let rows = self
            .all(
                "SELECT * FROM clients WHERE tenant_id=?1 AND email LIKE ?2 ORDER BY email LIMIT ?3 OFFSET ?4",
                vec![v(tenant_id), s(&like), v(limit), v(offset)],
            )
            .await?;
        let total = self
            .all(
                "SELECT COUNT(*) AS n FROM clients WHERE tenant_id=?1 AND email LIKE ?2",
                vec![v(tenant_id), s(&like)],
            )
            .await?
            .first()
            .map(|r| i64v(r, "n"))
            .unwrap_or(0);
        Ok((rows.iter().map(client_from_payload).collect(), total))
    }

    async fn client(&self, tenant_id: i64, email: &str) -> Result<Option<Client>, ApiError> {
        Ok(self
            .all(
                "SELECT * FROM clients WHERE tenant_id=?1 AND email=?2",
                vec![v(tenant_id), s(email)],
            )
            .await?
            .first()
            .map(client_from_payload))
    }

    async fn client_by_sub_id(
        &self,
        tenant_id: i64,
        sub_id: &str,
    ) -> Result<Option<Client>, ApiError> {
        Ok(self
            .all(
                "SELECT * FROM clients WHERE tenant_id=?1 AND json_extract(payload,'$.subId')=?2",
                vec![v(tenant_id), s(sub_id)],
            )
            .await?
            .first()
            .map(client_from_payload))
    }

    async fn client_create(&self, tenant_id: i64, c: &Client) -> Result<(), ApiError> {
        let payload = serde_json::to_string(c).unwrap_or_else(|_| "{}".into());
        self.exec(
            "INSERT INTO clients (tenant_id,email,payload,group_name,enable,created_at,updated_at) \
             VALUES (?1,?2,?3,?4,?5,?6,?6)",
            vec![
                v(tenant_id), s(&c.email), s(&payload),
                c.group.clone().map(|g| s(&g)).unwrap_or(Value::Null),
                v(c.enable as i64), v(now()),
            ],
        )
        .await
    }

    async fn client_update(&self, tenant_id: i64, c: &Client) -> Result<(), ApiError> {
        let payload = serde_json::to_string(c).unwrap_or_else(|_| "{}".into());
        self.exec(
            "UPDATE clients SET payload=?1, group_name=?2, enable=?3, updated_at=?4 \
             WHERE tenant_id=?5 AND email=?6",
            vec![
                s(&payload),
                c.group.clone().map(|g| s(&g)).unwrap_or(Value::Null),
                v(c.enable as i64), v(now()), v(tenant_id), s(&c.email),
            ],
        )
        .await
    }

    async fn client_delete(&self, tenant_id: i64, email: &str) -> Result<(), ApiError> {
        self.exec(
            "DELETE FROM clients WHERE tenant_id=?1 AND email=?2",
            vec![v(tenant_id), s(email)],
        )
        .await
    }

    async fn client_attach(
        &self,
        tenant_id: i64,
        email: &str,
        inbound_id: i64,
    ) -> Result<(), ApiError> {
        self.exec(
            "INSERT OR IGNORE INTO client_inbounds (tenant_id,email,inbound_id) VALUES (?1,?2,?3)",
            vec![v(tenant_id), s(email), v(inbound_id)],
        )
        .await
    }

    async fn client_detach(
        &self,
        tenant_id: i64,
        email: &str,
        inbound_id: i64,
    ) -> Result<(), ApiError> {
        self.exec(
            "DELETE FROM client_inbounds WHERE tenant_id=?1 AND email=?2 AND inbound_id=?3",
            vec![v(tenant_id), s(email), v(inbound_id)],
        )
        .await
    }

    async fn client_inbound_ids(
        &self,
        tenant_id: i64,
        email: &str,
    ) -> Result<Vec<i64>, ApiError> {
        Ok(self
            .all(
                "SELECT inbound_id FROM client_inbounds WHERE tenant_id=?1 AND email=?2",
                vec![v(tenant_id), s(email)],
            )
            .await?
            .iter()
            .map(|r| i64v(r, "inbound_id"))
            .collect())
    }

    async fn client_traffics(
        &self,
        tenant_id: i64,
        inbound_id: Option<i64>,
    ) -> Result<Vec<ClientTraffic>, ApiError> {
        let rows = match inbound_id {
            Some(id) => {
                self.all(
                    "SELECT * FROM client_traffics WHERE tenant_id=?1 AND inbound_id=?2",
                    vec![v(tenant_id), v(id)],
                )
                .await?
            }
            None => {
                self.all(
                    "SELECT * FROM client_traffics WHERE tenant_id=?1",
                    vec![v(tenant_id)],
                )
                .await?
            }
        };
        Ok(rows.iter().map(traffic_row).collect())
    }

    async fn client_traffic(
        &self,
        tenant_id: i64,
        email: &str,
    ) -> Result<Option<ClientTraffic>, ApiError> {
        Ok(self
            .all(
                "SELECT * FROM client_traffics WHERE tenant_id=?1 AND email=?2",
                vec![v(tenant_id), s(email)],
            )
            .await?
            .first()
            .map(traffic_row))
    }

    async fn client_traffic_put(&self, t: &ClientTraffic) -> Result<(), ApiError> {
        self.exec(
            "INSERT INTO client_traffics (tenant_id,inbound_id,enable,email,up,down,total,\
             expiry_time,reset,reset_day,reset_weekday,reset_max,reset_count,last_online) \
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14) \
             ON CONFLICT(email) DO UPDATE SET up=?5, down=?6, total=?7, expiry_time=?8, enable=?3",
            vec![
                v(t.tenant_id), v(t.inbound_id), v(t.enable as i64), s(&t.email), v(t.up),
                v(t.down), v(t.total), v(t.expiry_time), v(t.reset), v(t.reset_day),
                v(t.reset_weekday), v(t.reset_max), v(t.reset_count), v(t.last_online),
            ],
        )
        .await
    }

    async fn client_traffic_reset(&self, tenant_id: i64, email: &str) -> Result<(), ApiError> {
        self.exec(
            "UPDATE client_traffics SET up=0, down=0 WHERE tenant_id=?1 AND email=?2",
            vec![v(tenant_id), s(email)],
        )
        .await
    }

    async fn hosts(&self, tenant_id: i64) -> Result<Vec<Host>, ApiError> {
        Ok(self
            .all("SELECT * FROM hosts WHERE tenant_id=?1 ORDER BY id", vec![v(tenant_id)])
            .await?
            .iter()
            .map(host_row)
            .collect())
    }

    async fn host_create(&self, h: &Host) -> Result<i64, ApiError> {
        self.exec(
            "INSERT INTO hosts (tenant_id,remark,address,port,path,sni,host,security,tags,enable) \
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
            vec![
                v(h.tenant_id), s(&h.remark), s(&h.address), v(h.port), s(&h.path),
                s(&h.sni), s(&h.host), s(&h.security),
                s(&serde_json::to_string(&h.tags).unwrap_or_else(|_| "[]".into())),
                v(h.enable as i64),
            ],
        )
        .await?;
        self.last_id().await
    }

    async fn host_update(&self, h: &Host) -> Result<(), ApiError> {
        self.exec(
            "UPDATE hosts SET remark=?1,address=?2,port=?3,path=?4,sni=?5,host=?6,security=?7,\
             tags=?8,enable=?9 WHERE id=?10 AND tenant_id=?11",
            vec![
                s(&h.remark), s(&h.address), v(h.port), s(&h.path), s(&h.sni), s(&h.host),
                s(&h.security),
                s(&serde_json::to_string(&h.tags).unwrap_or_else(|_| "[]".into())),
                v(h.enable as i64), v(h.id), v(h.tenant_id),
            ],
        )
        .await
    }

    async fn host_delete(&self, id: i64) -> Result<(), ApiError> {
        self.exec("DELETE FROM hosts WHERE id = ?", vec![v(id)]).await
    }

    async fn groups(&self, tenant_id: i64) -> Result<Vec<ClientGroup>, ApiError> {
        Ok(self
            .all(
                "SELECT * FROM client_groups WHERE tenant_id=?1 ORDER BY name",
                vec![v(tenant_id)],
            )
            .await?
            .iter()
            .map(group_row)
            .collect())
    }

    async fn group_create(&self, g: &ClientGroup) -> Result<i64, ApiError> {
        self.exec(
            "INSERT INTO client_groups (tenant_id,name,remark) VALUES (?1,?2,?3)",
            vec![v(g.tenant_id), s(&g.name), s(&g.remark)],
        )
        .await?;
        self.last_id().await
    }

    async fn group_delete(&self, id: i64) -> Result<(), ApiError> {
        self.exec("DELETE FROM client_groups WHERE id = ?", vec![v(id)])
            .await
    }

    async fn group_update(&self, g: &ClientGroup) -> Result<(), ApiError> {
        self.exec(
            "UPDATE client_groups SET name=?1, remark=?2 WHERE id=?3 AND tenant_id=?4",
            vec![s(&g.name), s(&g.remark), v(g.id), v(g.tenant_id)],
        )
        .await
    }

    async fn setting(&self, key: &str) -> Result<Option<String>, ApiError> {
        Ok(self
            .all("SELECT value FROM settings WHERE key=?", vec![s(key)])
            .await?
            .first()
            .map(|r| strv(r, "value")))
    }

    async fn setting_put(&self, key: &str, value: &str) -> Result<(), ApiError> {
        self.exec(
            "INSERT INTO settings (key,value) VALUES (?1,?2) ON CONFLICT(key) DO UPDATE SET value=?2",
            vec![s(key), s(value)],
        )
        .await
    }

    async fn settings_all(&self) -> Result<Vec<(String, String)>, ApiError> {
        Ok(self
            .all("SELECT key, value FROM settings", vec![])
            .await?
            .iter()
            .map(|r| (strv(r, "key"), strv(r, "value")))
            .collect())
    }

    async fn user_by_name(&self, username: &str) -> Result<Option<UserRow>, ApiError> {
        Ok(self
            .all(
                "SELECT id, tenant_id, username, password, login_epoch FROM tenant_users WHERE username=?",
                vec![s(username)],
            )
            .await?
            .first()
            .map(|r| UserRow {
                id: i64v(r, "id"),
                tenant_id: i64v(r, "tenant_id"),
                username: strv(r, "username"),
                password: strv(r, "password"),
                login_epoch: i64v(r, "login_epoch"),
            }))
    }

    async fn user_count(&self) -> Result<i64, ApiError> {
        Ok(self
            .all("SELECT COUNT(*) AS n FROM tenant_users", vec![])
            .await?
            .first()
            .map(|r| i64v(r, "n"))
            .unwrap_or(0))
    }

    async fn api_tokens(&self, tenant_id: i64) -> Result<Vec<ApiToken>, ApiError> {
        Ok(self
            .all(
                "SELECT id, name, enabled, created_at FROM api_tokens WHERE tenant_id=?1",
                vec![v(tenant_id)],
            )
            .await?
            .iter()
            .map(|r| ApiToken {
                id: i64v(r, "id"),
                name: strv(r, "name"),
                enabled: boolv(r, "enabled"),
                created_at: i64v(r, "created_at"),
            })
            .collect())
    }

    async fn api_token_valid(&self, token: &str) -> Result<bool, ApiError> {
        Ok(!self
            .all(
                "SELECT id FROM api_tokens WHERE token=?1 AND enabled=1",
                vec![s(token)],
            )
            .await?
            .is_empty())
    }

    async fn api_token_create(
        &self,
        tenant_id: i64,
        name: &str,
        token: &str,
    ) -> Result<i64, ApiError> {
        self.exec(
            "INSERT INTO api_tokens (tenant_id,name,token,created_at) VALUES (?1,?2,?3,?4)",
            vec![v(tenant_id), s(name), s(token), v(now())],
        )
        .await?;
        self.last_id().await
    }

    async fn api_token_delete(&self, id: i64) -> Result<(), ApiError> {
        self.exec("DELETE FROM api_tokens WHERE id=?", vec![v(id)])
            .await
    }

    async fn api_token_set_enabled(&self, id: i64, enabled: bool) -> Result<(), ApiError> {
        self.exec(
            "UPDATE api_tokens SET enabled=?1 WHERE id=?2",
            vec![v(enabled as i64), v(id)],
        )
        .await
    }

    async fn totals(&self) -> Result<Totals, ApiError> {
        self.tenant_totals_impl(None).await
    }

    async fn tenant_totals(&self, tenant_id: i64) -> Result<Totals, ApiError> {
        self.tenant_totals_impl(Some(tenant_id)).await
    }

    async fn tenants(&self) -> Result<Vec<Tenant>, ApiError> {
        Ok(self
            .all("SELECT * FROM tenants ORDER BY name", vec![])
            .await?
            .iter()
            .map(tenant_row)
            .collect())
    }

    async fn tenant(&self, id: i64) -> Result<Option<Tenant>, ApiError> {
        Ok(self
            .all("SELECT * FROM tenants WHERE id=?", vec![v(id)])
            .await?
            .first()
            .map(tenant_row))
    }

    async fn tenant_create(&self, t: &Tenant) -> Result<i64, ApiError> {
        let ts = now();
        self.exec(
            "INSERT INTO tenants (name,slug,remark,enable,created_at,updated_at) \
             VALUES (?1,?2,?3,?4,?5,?5)",
            vec![s(&t.name), s(&t.slug), s(&t.remark), v(t.enable as i64), v(ts)],
        )
        .await?;
        self.last_id().await
    }

    async fn tenant_update(&self, t: &Tenant) -> Result<(), ApiError> {
        self.exec(
            "UPDATE tenants SET name=?1,slug=?2,remark=?3,enable=?4,updated_at=?5 WHERE id=?6",
            vec![s(&t.name), s(&t.slug), s(&t.remark), v(t.enable as i64), v(now()), v(t.id)],
        )
        .await
    }

    async fn plans(&self) -> Result<Vec<Plan>, ApiError> {
        Ok(self
            .all("SELECT * FROM plans ORDER BY price_cents", vec![])
            .await?
            .iter()
            .map(plan_row)
            .collect())
    }

    async fn plan(&self, id: i64) -> Result<Option<Plan>, ApiError> {
        Ok(self
            .all("SELECT * FROM plans WHERE id=?", vec![v(id)])
            .await?
            .first()
            .map(plan_row))
    }

    async fn subscription_for(&self, tenant_id: i64) -> Result<Option<Subscription>, ApiError> {
        Ok(self
            .all(
                "SELECT * FROM subscriptions WHERE tenant_id=?1 AND status='active' \
                 ORDER BY end_at DESC LIMIT 1",
                vec![v(tenant_id)],
            )
            .await?
            .first()
            .map(sub_row))
    }

    async fn subscription_create(&self, sub: &Subscription) -> Result<i64, ApiError> {
        self.exec(
            "INSERT INTO subscriptions (tenant_id,plan_id,status,start_at,end_at,auto_renew,created_at) \
             VALUES (?1,?2,?3,?4,?5,?6,?7)",
            vec![
                v(sub.tenant_id), v(sub.plan_id), s(&sub.status), v(sub.start_at),
                v(sub.end_at), v(sub.auto_renew as i64), v(now()),
            ],
        )
        .await?;
        self.last_id().await
    }

    async fn subscription_update(&self, sub: &Subscription) -> Result<(), ApiError> {
        self.exec(
            "UPDATE subscriptions SET plan_id=?1,status=?2,start_at=?3,end_at=?4,auto_renew=?5 \
             WHERE id=?6",
            vec![
                v(sub.plan_id), s(&sub.status), v(sub.start_at), v(sub.end_at),
                v(sub.auto_renew as i64), v(sub.id),
            ],
        )
        .await
    }

    async fn invoices(&self, tenant_id: Option<i64>) -> Result<Vec<Invoice>, ApiError> {
        let rows = match tenant_id {
            Some(t) => {
                self.all(
                    "SELECT * FROM invoices WHERE tenant_id=?1 ORDER BY created_at DESC",
                    vec![v(t)],
                )
                .await?
            }
            None => self.all("SELECT * FROM invoices ORDER BY created_at DESC", vec![]).await?,
        };
        Ok(rows.iter().map(invoice_row).collect())
    }

    async fn invoice_create(&self, inv: &Invoice) -> Result<i64, ApiError> {
        self.exec(
            "INSERT INTO invoices (tenant_id,subscription_id,amount_cents,currency,status,\
             period_start,period_end,created_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
            vec![
                v(inv.tenant_id), v(inv.subscription_id), v(inv.amount_cents),
                s(&inv.currency), s(&inv.status), v(inv.period_start), v(inv.period_end),
                v(now()),
            ],
        )
        .await?;
        self.last_id().await
    }

    async fn invoice_mark_paid(&self, id: i64, paid_at: i64) -> Result<(), ApiError> {
        self.exec(
            "UPDATE invoices SET status='paid', paid_at=?1 WHERE id=?2",
            vec![v(paid_at), v(id)],
        )
        .await
    }

    async fn usage_for(
        &self,
        tenant_id: i64,
        period_start: i64,
    ) -> Result<Option<UsageSnapshot>, ApiError> {
        Ok(self
            .all(
                "SELECT * FROM usage_snapshots WHERE tenant_id=?1 AND period_start=?2",
                vec![v(tenant_id), v(period_start)],
            )
            .await?
            .first()
            .map(usage_row))
    }

    async fn usage_put(&self, u: &UsageSnapshot) -> Result<(), ApiError> {
        self.exec(
            "INSERT INTO usage_snapshots (tenant_id,period_start,period_end,traffic_up,\
             traffic_down,clients,inbounds,nodes) VALUES (?1,?2,?3,?4,?5,?6,?7,?8) \
             ON CONFLICT(tenant_id,period_start) DO UPDATE SET period_end=?3,traffic_up=?4,\
             traffic_down=?5,clients=?6,inbounds=?7,nodes=?8",
            vec![
                v(u.tenant_id), v(u.period_start), v(u.period_end), v(u.traffic_up),
                v(u.traffic_down), v(u.clients), v(u.inbounds), v(u.nodes),
            ],
        )
        .await
    }

    async fn hwids(&self, tenant_id: i64, email: &str) -> Result<Vec<ClientHwid>, ApiError> {
        let rows = self
            .all(
                "SELECT email, hwid, blocked, created_at FROM client_hwids \
                 WHERE tenant_id=?1 AND email=?2 ORDER BY created_at",
                vec![v(tenant_id), s(email)],
            )
            .await?;
        Ok(rows
            .iter()
            .map(|r| ClientHwid {
                email: strv(r, "email"),
                hwid: strv(r, "hwid"),
                blocked: boolv(r, "blocked"),
                created_at: i64v(r, "created_at"),
            })
            .collect())
    }

    async fn hwid_add(&self, tenant_id: i64, email: &str, hwid: &str) -> Result<(), ApiError> {
        self.exec(
            "INSERT OR IGNORE INTO client_hwids (tenant_id,email,hwid,created_at) \
             VALUES (?1,?2,?3,?4)",
            vec![v(tenant_id), s(email), s(hwid), v(now())],
        )
        .await
    }

    async fn hwid_delete(&self, tenant_id: i64, email: &str, hwid: &str) -> Result<(), ApiError> {
        self.exec(
            "DELETE FROM client_hwids WHERE tenant_id=?1 AND email=?2 AND hwid=?3",
            vec![v(tenant_id), s(email), s(hwid)],
        )
        .await
    }

    async fn hwid_block(
        &self,
        tenant_id: i64,
        email: &str,
        hwid: &str,
        blocked: bool,
    ) -> Result<(), ApiError> {
        self.exec(
            "UPDATE client_hwids SET blocked=?1 WHERE tenant_id=?2 AND email=?3 AND hwid=?4",
            vec![v(blocked as i64), v(tenant_id), s(email), s(hwid)],
        )
        .await
    }

    async fn wireguard_devices(
        &self,
        tenant_id: i64,
        email: &str,
    ) -> Result<Vec<WireguardDevice>, ApiError> {
        let rows = self
            .all(
                "SELECT * FROM wireguard_devices WHERE tenant_id=?1 AND email=?2",
                vec![v(tenant_id), s(email)],
            )
            .await?;
        Ok(rows
            .iter()
            .map(|r| WireguardDevice {
                id: i64v(r, "id"),
                email: strv(r, "email"),
                public_key: strv(r, "public_key"),
                address: strv(r, "address"),
                inbound_id: i64v(r, "inbound_id"),
                last_handshake: i64v(r, "last_handshake"),
                created_at: i64v(r, "created_at"),
            })
            .collect())
    }

    async fn wireguard_device_delete(
        &self,
        tenant_id: i64,
        _email: &str,
        id: i64,
    ) -> Result<(), ApiError> {
        self.exec(
            "DELETE FROM wireguard_devices WHERE tenant_id=?1 AND id=?2",
            vec![v(tenant_id), v(id)],
        )
        .await
    }

    async fn client_ips(&self, tenant_id: i64, email: &str) -> Result<Vec<ClientIp>, ApiError> {
        let rows = self
            .all(
                "SELECT email, ip, last_seen FROM client_ips WHERE tenant_id=?1 AND email=?2 \
                 ORDER BY last_seen DESC",
                vec![v(tenant_id), s(email)],
            )
            .await?;
        Ok(rows
            .iter()
            .map(|r| ClientIp {
                email: strv(r, "email"),
                ip: strv(r, "ip"),
                last_seen: i64v(r, "last_seen"),
            })
            .collect())
    }

    async fn client_ips_put(
        &self,
        tenant_id: i64,
        email: &str,
        ip: &str,
        last_seen: i64,
    ) -> Result<(), ApiError> {
        self.exec(
            "INSERT INTO client_ips (tenant_id,email,ip,last_seen) VALUES (?1,?2,?3,?4) \
             ON CONFLICT(tenant_id,email,ip) DO UPDATE SET last_seen=?4",
            vec![v(tenant_id), s(email), s(ip), v(last_seen)],
        )
        .await
    }

    async fn client_ips_clear(&self, tenant_id: i64, email: &str) -> Result<(), ApiError> {
        self.exec(
            "DELETE FROM client_ips WHERE tenant_id=?1 AND email=?2",
            vec![v(tenant_id), s(email)],
        )
        .await
    }

    async fn reality_watchers(&self, tenant_id: i64) -> Result<Vec<RealityWatcher>, ApiError> {
        let rows = self
            .all(
                "SELECT inbound_id,target,enabled,status,last_check FROM reality_watchers \
                 WHERE tenant_id=?1",
                vec![v(tenant_id)],
            )
            .await?;
        Ok(rows
            .iter()
            .map(|r| RealityWatcher {
                inbound_id: i64v(r, "inbound_id"),
                target: strv(r, "target"),
                enabled: boolv(r, "enabled"),
                status: strv(r, "status"),
                last_check: i64v(r, "last_check"),
            })
            .collect())
    }

    async fn reality_put(&self, tenant_id: i64, w: &RealityWatcher) -> Result<(), ApiError> {
        self.exec(
            "INSERT INTO reality_watchers (tenant_id,inbound_id,target,enabled,status,last_check) \
             VALUES (?1,?2,?3,?4,?5,?6) ON CONFLICT(tenant_id,inbound_id) DO UPDATE SET \
             target=?3, enabled=?4, status=?5, last_check=?6",
            vec![
                v(tenant_id),
                v(w.inbound_id),
                s(&w.target),
                v(w.enabled as i64),
                s(&w.status),
                v(w.last_check),
            ],
        )
        .await
    }

    async fn sub_balancers(&self, tenant_id: i64) -> Result<Vec<SubBalancer>, ApiError> {
        let rows = self
            .all(
                "SELECT * FROM sub_balancers WHERE tenant_id=?1 ORDER BY tag",
                vec![v(tenant_id)],
            )
            .await?;
        Ok(rows
            .iter()
            .map(|r| SubBalancer {
                id: i64v(r, "id"),
                tag: strv(r, "tag"),
                strategy: strv(r, "strategy"),
                targets: serde_json::from_str(&strv(r, "targets")).unwrap_or_default(),
            })
            .collect())
    }

    async fn sub_balancer_put(
        &self,
        tenant_id: i64,
        b: &SubBalancer,
    ) -> Result<i64, ApiError> {
        self.exec(
            "INSERT INTO sub_balancers (tenant_id,tag,strategy,targets) VALUES (?1,?2,?3,?4) \
             ON CONFLICT(tenant_id,tag) DO UPDATE SET strategy=?3, targets=?4",
            vec![
                v(tenant_id),
                s(&b.tag),
                s(&b.strategy),
                s(&serde_json::to_string(&b.targets).unwrap_or_else(|_| "[]".into())),
            ],
        )
        .await?;
        Ok(self
            .all(
                "SELECT id FROM sub_balancers WHERE tenant_id=?1 AND tag=?2",
                vec![v(tenant_id), s(&b.tag)],
            )
            .await?
            .first()
            .map(|r| i64v(r, "id"))
            .unwrap_or(0))
    }

    async fn sub_balancer_delete(&self, tenant_id: i64, id: i64) -> Result<(), ApiError> {
        self.exec(
            "DELETE FROM sub_balancers WHERE tenant_id=?1 AND id=?2",
            vec![v(tenant_id), v(id)],
        )
        .await
    }

    async fn outbound_subs(&self, tenant_id: i64) -> Result<Vec<OutboundSub>, ApiError> {
        let rows = self
            .all(
                "SELECT * FROM outbound_subs WHERE tenant_id=?1 ORDER BY name",
                vec![v(tenant_id)],
            )
            .await?;
        Ok(rows
            .iter()
            .map(|r| OutboundSub {
                id: i64v(r, "id"),
                name: strv(r, "name"),
                url: strv(r, "url"),
                enabled: boolv(r, "enabled"),
                update_interval: i64v(r, "update_interval"),
                last_fetch: i64v(r, "last_fetch"),
                last_error: strv(r, "last_error"),
                outbounds: serde_json::from_str::<Value>(&strv(r, "outbounds"))
                    .unwrap_or(Value::Array(vec![])),
            })
            .collect())
    }

    async fn outbound_sub_put(&self, tenant_id: i64, sub: &OutboundSub) -> Result<i64, ApiError> {
        self.exec(
            "INSERT INTO outbound_subs (tenant_id,name,url,enabled,update_interval,outbounds) \
             VALUES (?1,?2,?3,?4,?5,?6) ON CONFLICT(tenant_id,name) DO UPDATE SET \
             url=?3, enabled=?4, update_interval=?5",
            vec![
                v(tenant_id),
                s(&sub.name),
                s(&sub.url),
                v(sub.enabled as i64),
                v(sub.update_interval),
                s(&sub.outbounds.to_string()),
            ],
        )
        .await?;
        Ok(self
            .all(
                "SELECT id FROM outbound_subs WHERE tenant_id=?1 AND name=?2",
                vec![v(tenant_id), s(&sub.name)],
            )
            .await?
            .first()
            .map(|r| i64v(r, "id"))
            .unwrap_or(0))
    }

    async fn outbound_sub_delete(&self, tenant_id: i64, id: i64) -> Result<(), ApiError> {
        self.exec(
            "DELETE FROM outbound_subs WHERE tenant_id=?1 AND id=?2",
            vec![v(tenant_id), v(id)],
        )
        .await
    }

    async fn client_external_links(
        &self,
        tenant_id: i64,
        email: &str,
    ) -> Result<Vec<ClientExternalLink>, ApiError> {
        let rows = self
            .all(
                "SELECT * FROM client_external_links WHERE tenant_id=?1 AND email=?2",
                vec![v(tenant_id), s(email)],
            )
            .await?;
        Ok(rows
            .iter()
            .map(|r| ClientExternalLink {
                id: i64v(r, "id"),
                email: strv(r, "email"),
                remark: strv(r, "remark"),
                url: strv(r, "url"),
            })
            .collect())
    }

    async fn client_external_link_put(
        &self,
        tenant_id: i64,
        email: &str,
        remark: &str,
        url: &str,
    ) -> Result<i64, ApiError> {
        self.exec(
            "INSERT INTO client_external_links (tenant_id,email,remark,url) VALUES (?1,?2,?3,?4) \
             ON CONFLICT(tenant_id,email,url) DO UPDATE SET remark=?3",
            vec![v(tenant_id), s(email), s(remark), s(url)],
        )
        .await?;
        Ok(self
            .all(
                "SELECT id FROM client_external_links WHERE tenant_id=?1 AND email=?2 AND url=?3",
                vec![v(tenant_id), s(email), s(url)],
            )
            .await?
            .first()
            .map(|r| i64v(r, "id"))
            .unwrap_or(0))
    }

    async fn provisions(&self, tenant_id: i64) -> Result<Vec<NodeProvision>, ApiError> {
        let rows = self
            .all("SELECT * FROM node_provisions WHERE tenant_id=?1", vec![v(tenant_id)])
            .await?;
        Ok(rows.iter().map(provision_row).collect())
    }

    async fn provision_for(
        &self,
        tenant_id: i64,
        node_id: i64,
    ) -> Result<Option<NodeProvision>, ApiError> {
        Ok(self
            .all(
                "SELECT * FROM node_provisions WHERE tenant_id=?1 AND node_id=?2",
                vec![v(tenant_id), v(node_id)],
            )
            .await?
            .first()
            .map(provision_row))
    }

    async fn provision_put(&self, p: &NodeProvision) -> Result<i64, ApiError> {
        let t = now();
        self.exec(
            "INSERT INTO node_provisions (tenant_id,node_id,provider,mode,template,region,\
             instance_id,state,last_active,last_scale,idle_seconds,max_runtime_seconds,\
             monthly_budget_cents,spent_cents,last_error,created_at,updated_at) \
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?16) \
             ON CONFLICT(tenant_id,node_id) DO UPDATE SET provider=?3, mode=?4, template=?5, \
             region=?6, idle_seconds=?11, max_runtime_seconds=?12, monthly_budget_cents=?13, \
             updated_at=?16",
            vec![
                v(p.tenant_id),
                p.node_id.map(v).unwrap_or(Value::Null),
                s(&p.provider),
                s(&p.mode),
                s(&p.template),
                s(&p.region),
                s(&p.instance_id),
                s(&p.state),
                v(p.last_active),
                v(p.last_scale),
                v(p.idle_seconds),
                v(p.max_runtime_seconds),
                v(p.monthly_budget_cents),
                v(p.spent_cents),
                s(&p.last_error),
                v(t),
            ],
        )
        .await?;
        Ok(self
            .all(
                "SELECT id FROM node_provisions WHERE tenant_id=?1 AND node_id=?2",
                vec![v(p.tenant_id), p.node_id.map(v).unwrap_or(Value::Null)],
            )
            .await?
            .first()
            .map(|r| i64v(r, "id"))
            .unwrap_or(0))
    }

    async fn provision_patch(
        &self,
        tenant_id: i64,
        node_id: i64,
        state: &str,
        instance_id: &str,
        last_active: i64,
        last_scale: i64,
        spent_cents: i64,
        last_error: &str,
    ) -> Result<(), ApiError> {
        self.exec(
            "UPDATE node_provisions SET state=?1, instance_id=?2, last_active=?3, \
             last_scale=?4, spent_cents=?5, last_error=?6, updated_at=?7 \
             WHERE tenant_id=?8 AND node_id=?9",
            vec![
                s(state),
                s(instance_id),
                v(last_active),
                v(last_scale),
                v(spent_cents),
                s(last_error),
                v(now()),
                v(tenant_id),
                v(node_id),
            ],
        )
        .await
    }

    async fn dynamic_provisions_due(&self) -> Result<Vec<NodeProvision>, ApiError> {
        let rows = self
            .all(
                "SELECT * FROM node_provisions WHERE mode='dynamic' AND state<>'disabled'",
                vec![],
            )
            .await?;
        Ok(rows.iter().map(provision_row).collect())
    }

    async fn outbound_proxies(&self, tenant_id: i64) -> Result<Vec<OutboundProxy>, ApiError> {
        let rows = self
            .all(
                "SELECT * FROM outbound_proxies WHERE tenant_id=?1 ORDER BY name",
                vec![v(tenant_id)],
            )
            .await?;
        Ok(rows.iter().map(outbound_row).collect())
    }

    async fn outbound_proxy_put(&self, p: &OutboundProxy) -> Result<i64, ApiError> {
        self.exec(
            "INSERT INTO outbound_proxies (tenant_id,name,kind,address,port,username,\
             password,settings,enable,created_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10) \
             ON CONFLICT(tenant_id,name) DO UPDATE SET kind=?3, address=?4, port=?5, \
             username=?6, password=?7, settings=?8, enable=?9",
            vec![
                v(p.tenant_id),
                s(&p.name),
                s(&p.kind),
                s(&p.address),
                v(p.port),
                s(&p.username),
                s(&p.password),
                s(&p.settings),
                v(p.enable as i64),
                v(now()),
            ],
        )
        .await?;
        Ok(self
            .all(
                "SELECT id FROM outbound_proxies WHERE tenant_id=?1 AND name=?2",
                vec![v(p.tenant_id), s(&p.name)],
            )
            .await?
            .first()
            .map(|r| i64v(r, "id"))
            .unwrap_or(0))
    }

    async fn outbound_proxy_delete(&self, tenant_id: i64, id: i64) -> Result<(), ApiError> {
        self.exec(
            "DELETE FROM outbound_proxies WHERE tenant_id=?1 AND id=?2",
            vec![v(tenant_id), v(id)],
        )
        .await
    }

    async fn routing_rules_for(
        &self,
        tenant_id: i64,
        node_id: i64,
    ) -> Result<Vec<RoutingRule>, ApiError> {
        let rows = self
            .all(
                "SELECT * FROM routing_rules WHERE tenant_id=?1 AND enable=1 \
                 AND (node_id IS NULL OR node_id=?2) ORDER BY priority, id",
                vec![v(tenant_id), v(node_id)],
            )
            .await?;
        Ok(rows.iter().map(routing_row).collect())
    }

    async fn routing_rule_put(&self, r: &RoutingRule) -> Result<i64, ApiError> {
        self.exec(
            "INSERT INTO routing_rules (tenant_id,node_id,name,priority,match_kind,match_value,\
             inbound_tags,targets,strategy,enable,created_at,updated_at) \
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?11)",
            vec![
                v(r.tenant_id),
                r.node_id.map(v).unwrap_or(Value::Null),
                s(&r.name),
                v(r.priority),
                s(&r.match_kind),
                s(&r.match_value),
                s(&serde_json::to_string(&r.inbound_tags).unwrap_or_else(|_| "[]".into())),
                s(&serde_json::to_string(&r.targets).unwrap_or_else(|_| "[]".into())),
                s(&r.strategy),
                v(r.enable as i64),
                v(now()),
            ],
        )
        .await?;
        Ok(self
            .all(
                "SELECT MAX(id) AS id FROM routing_rules WHERE tenant_id=?1",
                vec![v(r.tenant_id)],
            )
            .await?
            .first()
            .map(|r| i64v(r, "id"))
            .unwrap_or(0))
    }

    async fn routing_rule_delete(&self, tenant_id: i64, id: i64) -> Result<(), ApiError> {
        self.exec(
            "DELETE FROM routing_rules WHERE tenant_id=?1 AND id=?2",
            vec![v(tenant_id), v(id)],
        )
        .await
    }

    async fn api_keys(&self, tenant_id: i64) -> Result<Vec<ApiKey>, ApiError> {
        Ok(self
            .all(
                "SELECT id,tenant_id,name,prefix,scope,enabled,created_at,last_used_at \
                 FROM api_keys WHERE tenant_id=?1 ORDER BY id",
                vec![v(tenant_id)],
            )
            .await?
            .iter()
            .map(key_row)
            .collect())
    }

    async fn api_key_create(&self, k: &ApiKey, hash: &str) -> Result<i64, ApiError> {
        self.exec(
            "INSERT INTO api_keys (tenant_id,name,prefix,hash,scope,enabled,created_at) \
             VALUES (?1,?2,?3,?4,?5,?6,?7)",
            vec![
                v(k.tenant_id), s(&k.name), s(&k.prefix), s(hash), s(&k.scope),
                v(k.enabled as i64), v(now()),
            ],
        )
        .await?;
        self.last_id().await
    }

    async fn api_key_resolve(&self, hash: &str) -> Result<Option<ApiKey>, ApiError> {
        Ok(self
            .all(
                "SELECT id,tenant_id,name,prefix,scope,enabled,created_at,last_used_at \
                 FROM api_keys WHERE hash=?1 AND enabled=1",
                vec![s(hash)],
            )
            .await?
            .first()
            .map(key_row))
    }

    async fn api_key_revoke(&self, id: i64) -> Result<(), ApiError> {
        self.exec("DELETE FROM api_keys WHERE id=?", vec![v(id)]).await
    }

    async fn api_key_touch(&self, id: i64, at: i64) -> Result<(), ApiError> {
        self.exec(
            "UPDATE api_keys SET last_used_at=?1 WHERE id=?2",
            vec![v(at), v(id)],
        )
        .await
    }
}

impl D1Store {
    async fn tenant_totals_impl(&self, tenant_id: Option<i64>) -> Result<Totals, ApiError> {
        let (where_sql, binds) = match tenant_id {
            Some(t) => (" WHERE tenant_id = ?", vec![v(t)]),
            None => ("", vec![]),
        };
        let nodes = self
            .all(
                &format!("SELECT COUNT(*) AS n FROM nodes{where_sql}"),
                binds.clone(),
            )
            .await?
            .first()
            .map(|r| i64v(r, "n"))
            .unwrap_or(0);
        let inbounds = self
            .all(
                &format!("SELECT COUNT(*) AS n FROM inbounds{where_sql}"),
                binds.clone(),
            )
            .await?
            .first()
            .map(|r| i64v(r, "n"))
            .unwrap_or(0);
        let clients = self
            .all(
                &format!("SELECT COUNT(*) AS n, COALESCE(SUM(enable),0) AS active FROM clients{where_sql}"),
                binds.clone(),
            )
            .await?
            .first()
            .cloned()
            .unwrap_or(Value::Null);
        let traffic = self
            .all(
                &format!("SELECT COALESCE(SUM(up),0) AS up, COALESCE(SUM(down),0) AS down FROM client_traffics{where_sql}"),
                binds.clone(),
            )
            .await?
            .first()
            .cloned()
            .unwrap_or(Value::Null);
        let tenants = self
            .all("SELECT COUNT(*) AS n FROM tenants", vec![])
            .await?
            .first()
            .map(|r| i64v(r, "n"))
            .unwrap_or(0);
        Ok(Totals {
            nodes,
            tenants,
            inbound: inbounds,
            client: i64v(&clients, "n"),
            online: 0,
            active: i64v(&clients, "active"),
            disabled: i64v(&clients, "n") - i64v(&clients, "active"),
            depleted: 0,
            traffic_up: i64v(&traffic, "up"),
            traffic_down: i64v(&traffic, "down"),
        })
    }
}

fn v(n: i64) -> Value {
    Value::Number(n.into())
}
fn nf(f: f64) -> Value {
    serde_json::Number::from_f64(f)
        .map(Value::Number)
        .unwrap_or(Value::Null)
}
fn s(x: &str) -> Value {
    Value::String(x.to_string())
}
