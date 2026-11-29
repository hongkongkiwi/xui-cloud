//! SQLite implementation of `xui_core::store::Store` for the Docker target.

use async_trait::async_trait;
use sqlx::sqlite::{SqlitePool, SqlitePoolOptions, SqliteRow};
use sqlx::Row;
use xui_core::error::ApiError;
use xui_core::models::*;
use xui_core::store::{Store, UserRow};
use xui_core::tenant::*;

pub struct SqliteStore {
    pool: SqlitePool,
}

impl SqliteStore {
    pub async fn connect(url: &str) -> Result<Self, ApiError> {
        let pool = SqlitePoolOptions::new()
            .max_connections(8)
            .connect(url)
            .await
            .map_err(|e| ApiError::storage(e.to_string()))?;
        Ok(Self { pool })
    }

    /// Apply `*.sql` migrations in order, using sqlx's embedded migrator.
    pub async fn migrate(&self, dir: Option<&str>) -> Result<(), ApiError> {
        let path = dir
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::PathBuf::from("crates/server/migrations"));
        let m = sqlx::migrate::Migrator::new(path)
            .await
            .map_err(|e| ApiError::storage(e.to_string()))?;
        m.run(&self.pool)
            .await
            .map_err(|e| ApiError::storage(e.to_string()))
    }

    async fn rows(&self, sql: &str) -> Result<Vec<SqliteRow>, ApiError> {
        sqlx::query(sqlx::AssertSqlSafe(sql.to_string()))
            .fetch_all(&self.pool)
            .await
            .map_err(|e| ApiError::storage(e.to_string()))
    }

    async fn exec(&self, sql: &str) -> Result<(), ApiError> {
        sqlx::query(sqlx::AssertSqlSafe(sql.to_string()))
            .execute(&self.pool)
            .await
            .map_err(|e| ApiError::storage(e.to_string()))?;
        Ok(())
    }

    async fn count(&self, sql: &str) -> Result<i64, ApiError> {
        let rows = self.rows(sql).await?;
        Ok(rows.first().map(|r| i64c(r, "n")).unwrap_or(0))
    }
}

fn i64c(r: &SqliteRow, name: &str) -> i64 {
    r.try_get::<i64, _>(name).unwrap_or(0)
}
fn i64n(r: &SqliteRow, name: &str) -> Option<i64> {
    r.try_get::<Option<i64>, _>(name).ok().flatten()
}
fn sc(r: &SqliteRow, name: &str) -> String {
    r.try_get::<String, _>(name).unwrap_or_default()
}
fn f64c(r: &SqliteRow, name: &str) -> f64 {
    r.try_get::<f64, _>(name).unwrap_or(0.0)
}
fn bc(r: &SqliteRow, name: &str) -> bool {
    i64c(r, name) != 0
}

fn node_of(r: &SqliteRow) -> Node {
    Node {
        id: i64c(r, "id"),
        tenant_id: i64c(r, "tenant_id"),
        name: sc(r, "name"),
        remark: sc(r, "remark"),
        scheme: sc(r, "scheme"),
        address: sc(r, "address"),
        port: i64c(r, "port"),
        base_path: sc(r, "base_path"),
        api_token: sc(r, "api_token"),
        enable: bc(r, "enable"),
        allow_private_address: bc(r, "allow_private_address"),
        tls_verify_mode: sc(r, "tls_verify_mode"),
        pinned_cert_sha256: sc(r, "pinned_cert_sha256"),
        inbound_sync_mode: sc(r, "inbound_sync_mode"),
        inbound_tags: serde_json::from_str(&sc(r, "inbound_tags")).unwrap_or_default(),
        outbound_tag: sc(r, "outbound_tag"),
        guid: sc(r, "guid"),
        status: sc(r, "status"),
        last_heartbeat: i64c(r, "last_heartbeat"),
        latency_ms: i64c(r, "latency_ms"),
        xray_version: sc(r, "xray_version"),
        panel_version: sc(r, "panel_version"),
        cpu_pct: f64c(r, "cpu_pct"),
        mem_pct: f64c(r, "mem_pct"),
        uptime_secs: i64c(r, "uptime_secs"),
        net_up: i64c(r, "net_up"),
        net_down: i64c(r, "net_down"),
        last_error: sc(r, "last_error"),
        xray_state: sc(r, "xray_state"),
        xray_error: sc(r, "xray_error"),
        created_at: i64c(r, "created_at"),
        updated_at: i64c(r, "updated_at"),
    }
}

fn inbound_of(r: &SqliteRow) -> Inbound {
    Inbound {
        id: i64c(r, "id"),
        tenant_id: i64c(r, "tenant_id"),
        user_id: i64c(r, "user_id"),
        up: i64c(r, "up"),
        down: i64c(r, "down"),
        total: i64c(r, "total"),
        remark: sc(r, "remark"),
        enable: bc(r, "enable"),
        expiry_time: i64c(r, "expiry_time"),
        traffic_reset: sc(r, "traffic_reset"),
        traffic_reset_day: i64c(r, "traffic_reset_day"),
        last_traffic_reset_time: i64c(r, "last_traffic_reset_time"),
        listen: sc(r, "listen"),
        port: i64c(r, "port"),
        protocol: sc(r, "protocol"),
        settings: sc(r, "settings"),
        stream_settings: sc(r, "stream_settings"),
        tag: sc(r, "tag"),
        sniffing: sc(r, "sniffing"),
        node_id: i64n(r, "node_id"),
        sub_sort_index: i64c(r, "sub_sort_index"),
        exclude_from_sub: bc(r, "exclude_from_sub"),
        origin_node_guid: sc(r, "origin_node_guid"),
        created_at: i64c(r, "created_at"),
        updated_at: i64c(r, "updated_at"),
    }
}

fn client_of(r: &SqliteRow) -> Client {
    let email = sc(r, "email");
    serde_json::from_str::<Client>(&sc(r, "payload")).unwrap_or(Client {
        id: None,
        security: String::new(),
        password: None,
        flow: None,
        auth: None,
        email,
        limit_ip: 0,
        total_gb: 0,
        expiry_time: 0,
        enable: bc(r, "enable"),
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

fn traffic_of(r: &SqliteRow) -> ClientTraffic {
    ClientTraffic {
        id: i64c(r, "id"),
        tenant_id: i64c(r, "tenant_id"),
        inbound_id: i64c(r, "inbound_id"),
        enable: bc(r, "enable"),
        email: sc(r, "email"),
        up: i64c(r, "up"),
        down: i64c(r, "down"),
        total: i64c(r, "total"),
        expiry_time: i64c(r, "expiry_time"),
        reset: i64c(r, "reset"),
        reset_day: i64c(r, "reset_day"),
        reset_weekday: i64c(r, "reset_weekday"),
        reset_max: i64c(r, "reset_max"),
        reset_count: i64c(r, "reset_count"),
        last_online: i64c(r, "last_online"),
    }
}

fn host_of(r: &SqliteRow) -> Host {
    Host {
        id: i64c(r, "id"),
        tenant_id: i64c(r, "tenant_id"),
        remark: sc(r, "remark"),
        address: sc(r, "address"),
        port: i64c(r, "port"),
        path: sc(r, "path"),
        sni: sc(r, "sni"),
        host: sc(r, "host"),
        security: sc(r, "security"),
        tags: serde_json::from_str(&sc(r, "tags")).unwrap_or_default(),
        enable: bc(r, "enable"),
    }
}

fn group_of(r: &SqliteRow) -> ClientGroup {
    ClientGroup {
        id: i64c(r, "id"),
        tenant_id: i64c(r, "tenant_id"),
        name: sc(r, "name"),
        remark: sc(r, "remark"),
    }
}

fn provision_of(r: &SqliteRow) -> NodeProvision {
    NodeProvision {
        id: i64c(r, "id"),
        tenant_id: i64c(r, "tenant_id"),
        node_id: i64n(r, "node_id"),
        provider: sc(r, "provider"),
        mode: sc(r, "mode"),
        template: sc(r, "template"),
        region: sc(r, "region"),
        instance_id: sc(r, "instance_id"),
        state: sc(r, "state"),
        last_active: i64c(r, "last_active"),
        last_scale: i64c(r, "last_scale"),
        idle_seconds: i64c(r, "idle_seconds"),
        max_runtime_seconds: i64c(r, "max_runtime_seconds"),
        monthly_budget_cents: i64c(r, "monthly_budget_cents"),
        spent_cents: i64c(r, "spent_cents"),
        last_error: sc(r, "last_error"),
        created_at: i64c(r, "created_at"),
        updated_at: i64c(r, "updated_at"),
    }
}

fn outbound_of(r: &SqliteRow) -> OutboundProxy {
    OutboundProxy {
        id: i64c(r, "id"),
        tenant_id: i64c(r, "tenant_id"),
        name: sc(r, "name"),
        kind: sc(r, "kind"),
        address: sc(r, "address"),
        port: i64c(r, "port"),
        username: sc(r, "username"),
        password: sc(r, "password"),
        settings: sc(r, "settings"),
        enable: bc(r, "enable"),
        created_at: i64c(r, "created_at"),
    }
}

fn routing_of(r: &SqliteRow) -> RoutingRule {
    RoutingRule {
        id: i64c(r, "id"),
        tenant_id: i64c(r, "tenant_id"),
        node_id: i64n(r, "node_id"),
        name: sc(r, "name"),
        priority: i64c(r, "priority"),
        match_kind: sc(r, "match_kind"),
        match_value: sc(r, "match_value"),
        inbound_tags: serde_json::from_str(&sc(r, "inbound_tags")).unwrap_or_default(),
        targets: serde_json::from_str(&sc(r, "targets")).unwrap_or_default(),
        strategy: sc(r, "strategy"),
        enable: bc(r, "enable"),
        created_at: i64c(r, "created_at"),
        updated_at: i64c(r, "updated_at"),
    }
}

fn tenant_of(r: &SqliteRow) -> Tenant {
    Tenant {
        id: i64c(r, "id"),
        name: sc(r, "name"),
        slug: sc(r, "slug"),
        remark: sc(r, "remark"),
        enable: bc(r, "enable"),
        created_at: i64c(r, "created_at"),
        updated_at: i64c(r, "updated_at"),
    }
}

fn plan_of(r: &SqliteRow) -> Plan {
    Plan {
        id: i64c(r, "id"),
        name: sc(r, "name"),
        slug: sc(r, "slug"),
        price_cents: i64c(r, "price_cents"),
        currency: sc(r, "currency"),
        interval: sc(r, "interval"),
        traffic_bytes: i64c(r, "traffic_bytes"),
        client_limit: i64c(r, "client_limit"),
        inbound_limit: i64c(r, "inbound_limit"),
        node_limit: i64c(r, "node_limit"),
        tenant_limit: i64c(r, "tenant_limit"),
        enable: bc(r, "enable"),
        created_at: i64c(r, "created_at"),
    }
}

fn sub_of(r: &SqliteRow) -> Subscription {
    Subscription {
        id: i64c(r, "id"),
        tenant_id: i64c(r, "tenant_id"),
        plan_id: i64c(r, "plan_id"),
        status: sc(r, "status"),
        start_at: i64c(r, "start_at"),
        end_at: i64c(r, "end_at"),
        auto_renew: bc(r, "auto_renew"),
        created_at: i64c(r, "created_at"),
    }
}

fn invoice_of(r: &SqliteRow) -> Invoice {
    Invoice {
        id: i64c(r, "id"),
        tenant_id: i64c(r, "tenant_id"),
        subscription_id: i64c(r, "subscription_id"),
        amount_cents: i64c(r, "amount_cents"),
        currency: sc(r, "currency"),
        status: sc(r, "status"),
        period_start: i64c(r, "period_start"),
        period_end: i64c(r, "period_end"),
        paid_at: i64c(r, "paid_at"),
        created_at: i64c(r, "created_at"),
    }
}

fn usage_of(r: &SqliteRow) -> UsageSnapshot {
    UsageSnapshot {
        id: i64c(r, "id"),
        tenant_id: i64c(r, "tenant_id"),
        period_start: i64c(r, "period_start"),
        period_end: i64c(r, "period_end"),
        traffic_up: i64c(r, "traffic_up"),
        traffic_down: i64c(r, "traffic_down"),
        clients: i64c(r, "clients"),
        inbounds: i64c(r, "inbounds"),
        nodes: i64c(r, "nodes"),
    }
}

fn key_of(r: &SqliteRow) -> ApiKey {
    ApiKey {
        id: i64c(r, "id"),
        tenant_id: i64c(r, "tenant_id"),
        name: sc(r, "name"),
        prefix: sc(r, "prefix"),
        scope: sc(r, "scope"),
        enabled: bc(r, "enabled"),
        created_at: i64c(r, "created_at"),
        last_used_at: i64c(r, "last_used_at"),
    }
}

fn now() -> i64 {
    xui_core::auth::now_secs()
}

/// Escape a string for literal interpolation into SQLite.
///
/// Every interpolated string in this file goes through `esc`; numeric and
/// boolean fields are formatted from typed Rust values and cannot carry SQL.
/// sqlx 0.9 rejects dynamic SQL without `AssertSqlSafe`, so this is the single
/// audited escape hatch. `tests::esc_doubles_quotes` proves the behavior.
fn esc(v: &str) -> String {
    let mut out = String::with_capacity(v.len() + 8);
    for ch in v.chars() {
        match ch {
            '\'' => out.push_str("''"),
            '\0' => out.push_str(""),
            _ => out.push(ch),
        }
    }
    out
}

#[async_trait]
impl Store for SqliteStore {
    async fn ping(&self) -> Result<(), ApiError> {
        self.rows("SELECT 1 AS n").await.map(|_| ())
    }

    async fn nodes(&self) -> Result<Vec<Node>, ApiError> {
        Ok(self
            .rows("SELECT * FROM nodes ORDER BY name")
            .await?
            .iter()
            .map(node_of)
            .collect())
    }

    async fn nodes_for(&self, tenant_id: i64) -> Result<Vec<Node>, ApiError> {
        Ok(self
            .rows(&format!(
                "SELECT * FROM nodes WHERE tenant_id = {tenant_id} ORDER BY name"
            ))
            .await?
            .iter()
            .map(node_of)
            .collect())
    }

    async fn node(&self, id: i64) -> Result<Option<Node>, ApiError> {
        Ok(self
            .rows(&format!("SELECT * FROM nodes WHERE id = {id}"))
            .await?
            .first()
            .map(node_of))
    }

    async fn node_create(&self, n: &Node) -> Result<i64, ApiError> {
        let t = now();
        self.exec(&format!(
            "INSERT INTO nodes (tenant_id,name,remark,scheme,address,port,base_path,api_token,\
             enable,allow_private_address,tls_verify_mode,pinned_cert_sha256,inbound_sync_mode,\
             inbound_tags,outbound_tag,status,created_at,updated_at) VALUES \
             ({},'{}','{}','{}','{}',{},'{}','{}',{},{} ,'{}','{}','{}','{}','{}','unknown',{},{})",
            n.tenant_id,
            esc(&n.name),
            esc(&n.remark),
            esc(&n.scheme),
            esc(&n.address),
            n.port,
            esc(&n.base_path),
            esc(&n.api_token),
            n.enable as i64,
            n.allow_private_address as i64,
            esc(&n.tls_verify_mode),
            esc(&n.pinned_cert_sha256),
            esc(&n.inbound_sync_mode),
            esc(&serde_json::to_string(&n.inbound_tags).unwrap_or_else(|_| "[]".into())),
            esc(&n.outbound_tag),
            t,
            t
        ))
        .await?;
        Ok(self.count("SELECT MAX(id) AS n FROM nodes").await?)
    }

    async fn node_update(&self, n: &Node) -> Result<(), ApiError> {
        self.exec(&format!(
            "UPDATE nodes SET name='{}',remark='{}',scheme='{}',address='{}',port={},\
             base_path='{}',api_token='{}',enable={},allow_private_address={},\
             tls_verify_mode='{}',pinned_cert_sha256='{}',inbound_sync_mode='{}',\
             inbound_tags='{}',outbound_tag='{}',updated_at={} WHERE id={} AND tenant_id={}",
            esc(&n.name),
            esc(&n.remark),
            esc(&n.scheme),
            esc(&n.address),
            n.port,
            esc(&n.base_path),
            esc(&n.api_token),
            n.enable as i64,
            n.allow_private_address as i64,
            esc(&n.tls_verify_mode),
            esc(&n.pinned_cert_sha256),
            esc(&n.inbound_sync_mode),
            esc(&serde_json::to_string(&n.inbound_tags).unwrap_or_else(|_| "[]".into())),
            esc(&n.outbound_tag),
            now(),
            n.id,
            n.tenant_id
        ))
        .await
    }

    async fn node_delete(&self, id: i64) -> Result<(), ApiError> {
        self.exec(&format!("DELETE FROM nodes WHERE id = {id}")).await
    }

    async fn node_set_enable(&self, id: i64, enable: bool) -> Result<(), ApiError> {
        self.exec(&format!(
            "UPDATE nodes SET enable={}, updated_at={} WHERE id={}",
            enable as i64,
            now(),
            id
        ))
        .await
    }

    async fn node_apply_heartbeat(&self, id: i64, p: &HeartbeatPatch) -> Result<(), ApiError> {
        self.exec(&format!(
            "UPDATE nodes SET status='{}',last_heartbeat={},latency_ms={},xray_version='{}',\
             panel_version='{}',cpu_pct={},mem_pct={},uptime_secs={},net_up={},net_down={},\
             last_error='{}',xray_state='{}',xray_error='{}',guid='{}',updated_at={} WHERE id={}",
            esc(&p.status),
            now(),
            p.latency_ms,
            esc(&p.xray_version),
            esc(&p.panel_version),
            p.cpu_pct,
            p.mem_pct,
            p.uptime_secs,
            p.net_up,
            p.net_down,
            esc(&p.last_error),
            esc(&p.xray_state),
            esc(&p.xray_error),
            esc(&p.guid),
            now(),
            id
        ))
        .await
    }

    async fn node_mark_offline(&self, id: i64, err: &str) -> Result<(), ApiError> {
        self.exec(&format!(
            "UPDATE nodes SET status='offline', last_error='{}', updated_at={} WHERE id={}",
            esc(err),
            now(),
            id
        ))
        .await
    }

    async fn inbounds(
        &self,
        tenant_id: i64,
        node_id: Option<i64>,
        offset: i64,
        limit: i64,
    ) -> Result<(Vec<Inbound>, i64), ApiError> {
        let filter = match node_id {
            Some(n) => format!(" AND node_id = {n}"),
            None => String::new(),
        };
        let rows = self
            .rows(&format!(
                "SELECT * FROM inbounds WHERE tenant_id={tenant_id}{filter} \
                 ORDER BY id LIMIT {limit} OFFSET {offset}"
            ))
            .await?;
        let total = self
            .count(&format!(
                "SELECT COUNT(*) AS n FROM inbounds WHERE tenant_id={tenant_id}{filter}"
            ))
            .await?;
        Ok((rows.iter().map(inbound_of).collect(), total))
    }

    async fn inbound(&self, id: i64) -> Result<Option<Inbound>, ApiError> {
        Ok(self
            .rows(&format!("SELECT * FROM inbounds WHERE id={id}"))
            .await?
            .first()
            .map(inbound_of))
    }

    async fn inbound_create(&self, ib: &Inbound) -> Result<i64, ApiError> {
        let t = now();
        let node_id = ib
            .node_id
            .map(|n| n.to_string())
            .unwrap_or_else(|| "NULL".into());
        // 23 columns, 23 placeholders.
        self.exec(&format!(
            "INSERT INTO inbounds (tenant_id,user_id,up,down,total,remark,enable,expiry_time,\
             traffic_reset,traffic_reset_day,listen,port,protocol,settings,stream_settings,\
             sniffing,tag,node_id,sub_sort_index,exclude_from_sub,origin_node_guid,\
             created_at,updated_at) VALUES \
             ({},{},{},{},{} ,'{}',{},{},'{}',{},'{}',{},'{}','{}','{}','{}','{}',{},{},{},'{}',{},{})",
            ib.tenant_id,
            ib.user_id,
            ib.up,
            ib.down,
            ib.total,
            esc(&ib.remark),
            ib.enable as i64,
            ib.expiry_time,
            esc(&ib.traffic_reset),
            ib.traffic_reset_day,
            esc(&ib.listen),
            ib.port,
            esc(&ib.protocol),
            esc(&ib.settings),
            esc(&ib.stream_settings),
            esc(&ib.sniffing),
            esc(&ib.tag),
            node_id,
            ib.sub_sort_index,
            ib.exclude_from_sub as i64,
            esc(&ib.origin_node_guid),
            t,
            t
        ))
        .await?;
        Ok(self.count("SELECT MAX(id) AS n FROM inbounds").await?)
    }

    async fn inbound_update(&self, ib: &Inbound) -> Result<(), ApiError> {
        self.exec(&format!(
            "UPDATE inbounds SET remark='{}',enable={},expiry_time={},listen='{}',port={},\
             protocol='{}',settings='{}',stream_settings='{}',sniffing='{}',tag='{}',\
             node_id={},sub_sort_index={},exclude_from_sub={},updated_at={} \
             WHERE id={} AND tenant_id={}",
            esc(&ib.remark),
            ib.enable as i64,
            ib.expiry_time,
            esc(&ib.listen),
            ib.port,
            esc(&ib.protocol),
            esc(&ib.settings),
            esc(&ib.stream_settings),
            esc(&ib.sniffing),
            esc(&ib.tag),
            ib.node_id.map(|n| n.to_string()).unwrap_or_else(|| "NULL".into()),
            ib.sub_sort_index,
            ib.exclude_from_sub as i64,
            now(),
            ib.id,
            ib.tenant_id
        ))
        .await
    }

    async fn inbound_delete(&self, id: i64) -> Result<(), ApiError> {
        self.exec(&format!("DELETE FROM inbounds WHERE id={id}")).await
    }

    async fn inbound_set_enable(&self, id: i64, enable: bool) -> Result<(), ApiError> {
        self.exec(&format!(
            "UPDATE inbounds SET enable={}, updated_at={} WHERE id={}",
            enable as i64,
            now(),
            id
        ))
        .await
    }

    async fn clients(
        &self,
        tenant_id: i64,
        search: &str,
        offset: i64,
        limit: i64,
    ) -> Result<(Vec<Client>, i64), ApiError> {
        let like = esc(&format!("%{search}%"));
        let rows = self
            .rows(&format!(
                "SELECT * FROM clients WHERE tenant_id={tenant_id} AND email LIKE '{like}' \
                 ORDER BY email LIMIT {limit} OFFSET {offset}"
            ))
            .await?;
        let total = self
            .count(&format!(
                "SELECT COUNT(*) AS n FROM clients WHERE tenant_id={tenant_id} AND email LIKE '{like}'"
            ))
            .await?;
        Ok((rows.iter().map(client_of).collect(), total))
    }

    async fn client(&self, tenant_id: i64, email: &str) -> Result<Option<Client>, ApiError> {
        Ok(self
            .rows(&format!(
                "SELECT * FROM clients WHERE tenant_id={tenant_id} AND email='{}'",
                esc(email)
            ))
            .await?
            .first()
            .map(client_of))
    }

    async fn client_by_sub_id(
        &self,
        tenant_id: i64,
        sub_id: &str,
    ) -> Result<Option<Client>, ApiError> {
        Ok(self
            .rows(&format!(
                "SELECT * FROM clients WHERE tenant_id={tenant_id} \
                 AND json_extract(payload,'$.subId')='{}'",
                esc(sub_id)
            ))
            .await?
            .first()
            .map(client_of))
    }

    async fn client_create(&self, tenant_id: i64, c: &Client) -> Result<(), ApiError> {
        let payload = serde_json::to_string(c).unwrap_or_else(|_| "{}".into());
        let group = c
            .group
            .as_ref()
            .map(|g| format!("'{}'", esc(g)))
            .unwrap_or_else(|| "NULL".into());
        self.exec(&format!(
            "INSERT INTO clients (tenant_id,email,payload,group_name,enable,created_at,updated_at) \
             VALUES ({tenant_id},'{}','{}',{}, {},{},{})",
            esc(&c.email),
            esc(&payload),
            group,
            c.enable as i64,
            now(),
            now()
        ))
        .await
    }

    async fn client_update(&self, tenant_id: i64, c: &Client) -> Result<(), ApiError> {
        let payload = serde_json::to_string(c).unwrap_or_else(|_| "{}".into());
        let group = c
            .group
            .as_ref()
            .map(|g| format!("'{}'", esc(g)))
            .unwrap_or_else(|| "NULL".into());
        self.exec(&format!(
            "UPDATE clients SET payload='{}', group_name={}, enable={}, updated_at={} \
             WHERE tenant_id={tenant_id} AND email='{}'",
            esc(&payload),
            group,
            c.enable as i64,
            now(),
            esc(&c.email)
        ))
        .await
    }

    async fn client_delete(&self, tenant_id: i64, email: &str) -> Result<(), ApiError> {
        self.exec(&format!(
            "DELETE FROM clients WHERE tenant_id={tenant_id} AND email='{}'",
            esc(email)
        ))
        .await
    }

    async fn client_attach(
        &self,
        tenant_id: i64,
        email: &str,
        inbound_id: i64,
    ) -> Result<(), ApiError> {
        self.exec(&format!(
            "INSERT OR IGNORE INTO client_inbounds (tenant_id,email,inbound_id) \
             VALUES ({tenant_id},'{}',{inbound_id})",
            esc(email)
        ))
        .await
    }

    async fn client_detach(
        &self,
        tenant_id: i64,
        email: &str,
        inbound_id: i64,
    ) -> Result<(), ApiError> {
        self.exec(&format!(
            "DELETE FROM client_inbounds WHERE tenant_id={tenant_id} AND email='{}' \
             AND inbound_id={inbound_id}",
            esc(email)
        ))
        .await
    }

    async fn client_inbound_ids(
        &self,
        tenant_id: i64,
        email: &str,
    ) -> Result<Vec<i64>, ApiError> {
        Ok(self
            .rows(&format!(
                "SELECT inbound_id FROM client_inbounds WHERE tenant_id={tenant_id} \
                 AND email='{}'",
                esc(email)
            ))
            .await?
            .iter()
            .map(|r| i64c(r, "inbound_id"))
            .collect())
    }

    async fn client_traffics(
        &self,
        tenant_id: i64,
        inbound_id: Option<i64>,
    ) -> Result<Vec<ClientTraffic>, ApiError> {
        let filter = match inbound_id {
            Some(n) => format!(" AND inbound_id={n}"),
            None => String::new(),
        };
        Ok(self
            .rows(&format!(
                "SELECT * FROM client_traffics WHERE tenant_id={tenant_id}{filter}"
            ))
            .await?
            .iter()
            .map(traffic_of)
            .collect())
    }

    async fn client_traffic(
        &self,
        tenant_id: i64,
        email: &str,
    ) -> Result<Option<ClientTraffic>, ApiError> {
        Ok(self
            .rows(&format!(
                "SELECT * FROM client_traffics WHERE tenant_id={tenant_id} AND email='{}'",
                esc(email)
            ))
            .await?
            .first()
            .map(traffic_of))
    }

    async fn client_traffic_put(&self, t: &ClientTraffic) -> Result<(), ApiError> {
        self.exec(&format!(
            "INSERT INTO client_traffics (tenant_id,inbound_id,enable,email,up,down,total,\
             expiry_time,reset,reset_day,reset_weekday,reset_max,reset_count,last_online) \
             VALUES ({},{},{},'{}',{},{},{},{},{},{},{},{},{},{}) \
             ON CONFLICT(email) DO UPDATE SET up={}, down={}, total={}, expiry_time={}, enable={}",
            t.tenant_id,
            t.inbound_id,
            t.enable as i64,
            esc(&t.email),
            t.up,
            t.down,
            t.total,
            t.expiry_time,
            t.reset,
            t.reset_day,
            t.reset_weekday,
            t.reset_max,
            t.reset_count,
            t.last_online,
            t.up,
            t.down,
            t.total,
            t.expiry_time,
            t.enable as i64
        ))
        .await
    }

    async fn client_traffic_reset(&self, tenant_id: i64, email: &str) -> Result<(), ApiError> {
        self.exec(&format!(
            "UPDATE client_traffics SET up=0, down=0 WHERE tenant_id={tenant_id} \
             AND email='{}'",
            esc(email)
        ))
        .await
    }

    async fn hosts(&self, tenant_id: i64) -> Result<Vec<Host>, ApiError> {
        Ok(self
            .rows(&format!(
                "SELECT * FROM hosts WHERE tenant_id={tenant_id} ORDER BY id"
            ))
            .await?
            .iter()
            .map(host_of)
            .collect())
    }

    async fn host_create(&self, h: &Host) -> Result<i64, ApiError> {
        self.exec(&format!(
            "INSERT INTO hosts (tenant_id,remark,address,port,path,sni,host,security,tags,enable) \
             VALUES ({},'{}','{}',{},'{}','{}','{}','{}','{}',{})",
            h.tenant_id,
            esc(&h.remark),
            esc(&h.address),
            h.port,
            esc(&h.path),
            esc(&h.sni),
            esc(&h.host),
            esc(&h.security),
            esc(&serde_json::to_string(&h.tags).unwrap_or_else(|_| "[]".into())),
            h.enable as i64
        ))
        .await?;
        Ok(self.count("SELECT MAX(id) AS n FROM hosts").await?)
    }

    async fn host_update(&self, h: &Host) -> Result<(), ApiError> {
        self.exec(&format!(
            "UPDATE hosts SET remark='{}',address='{}',port={},path='{}',sni='{}',host='{}',\
             security='{}',tags='{}',enable={} WHERE id={} AND tenant_id={}",
            esc(&h.remark),
            esc(&h.address),
            h.port,
            esc(&h.path),
            esc(&h.sni),
            esc(&h.host),
            esc(&h.security),
            esc(&serde_json::to_string(&h.tags).unwrap_or_else(|_| "[]".into())),
            h.enable as i64,
            h.id,
            h.tenant_id
        ))
        .await
    }

    async fn host_delete(&self, id: i64) -> Result<(), ApiError> {
        self.exec(&format!("DELETE FROM hosts WHERE id={id}")).await
    }

    async fn groups(&self, tenant_id: i64) -> Result<Vec<ClientGroup>, ApiError> {
        Ok(self
            .rows(&format!(
                "SELECT * FROM client_groups WHERE tenant_id={tenant_id} ORDER BY name"
            ))
            .await?
            .iter()
            .map(group_of)
            .collect())
    }

    async fn group_create(&self, g: &ClientGroup) -> Result<i64, ApiError> {
        self.exec(&format!(
            "INSERT INTO client_groups (tenant_id,name,remark) VALUES ({},'{}','{}')",
            g.tenant_id,
            esc(&g.name),
            esc(&g.remark)
        ))
        .await?;
        Ok(self
            .count("SELECT MAX(id) AS n FROM client_groups")
            .await?)
    }

    async fn group_delete(&self, id: i64) -> Result<(), ApiError> {
        self.exec(&format!("DELETE FROM client_groups WHERE id={id}"))
            .await
    }

    async fn group_update(&self, g: &ClientGroup) -> Result<(), ApiError> {
        self.exec(&format!(
            "UPDATE client_groups SET name='{}', remark='{}' WHERE id={} AND tenant_id={}",
            esc(&g.name),
            esc(&g.remark),
            g.id,
            g.tenant_id
        ))
        .await
    }

    async fn setting(&self, key: &str) -> Result<Option<String>, ApiError> {
        Ok(self
            .rows(&format!(
                "SELECT value FROM settings WHERE key='{}'",
                esc(key)
            ))
            .await?
            .first()
            .map(|r| sc(r, "value")))
    }

    async fn setting_put(&self, key: &str, value: &str) -> Result<(), ApiError> {
        self.exec(&format!(
            "INSERT INTO settings (key,value) VALUES ('{}','{}') \
             ON CONFLICT(key) DO UPDATE SET value='{}'",
            esc(key),
            esc(value),
            esc(value)
        ))
        .await
    }

    async fn settings_all(&self) -> Result<Vec<(String, String)>, ApiError> {
        Ok(self
            .rows("SELECT key, value FROM settings")
            .await?
            .iter()
            .map(|r| (sc(r, "key"), sc(r, "value")))
            .collect())
    }

    async fn user_by_name(&self, username: &str) -> Result<Option<UserRow>, ApiError> {
        Ok(self
            .rows(&format!(
                "SELECT id, tenant_id, username, password, login_epoch FROM tenant_users \
                 WHERE username='{}'",
                esc(username)
            ))
            .await?
            .first()
            .map(|r| UserRow {
                id: i64c(r, "id"),
                tenant_id: i64c(r, "tenant_id"),
                username: sc(r, "username"),
                password: sc(r, "password"),
                login_epoch: i64c(r, "login_epoch"),
            }))
    }

    async fn user_count(&self) -> Result<i64, ApiError> {
        self.count("SELECT COUNT(*) AS n FROM tenant_users").await
    }

    async fn api_tokens(&self, tenant_id: i64) -> Result<Vec<ApiToken>, ApiError> {
        Ok(self
            .rows(&format!(
                "SELECT id, name, enabled, created_at FROM api_tokens WHERE tenant_id={tenant_id}"
            ))
            .await?
            .iter()
            .map(|r| ApiToken {
                id: i64c(r, "id"),
                name: sc(r, "name"),
                enabled: bc(r, "enabled"),
                created_at: i64c(r, "created_at"),
            })
            .collect())
    }

    async fn api_token_valid(&self, token: &str) -> Result<bool, ApiError> {
        Ok(!self
            .rows(&format!(
                "SELECT id FROM api_tokens WHERE token='{}' AND enabled=1",
                esc(token)
            ))
            .await?
            .is_empty())
    }

    async fn api_token_create(
        &self,
        tenant_id: i64,
        name: &str,
        token: &str,
    ) -> Result<i64, ApiError> {
        self.exec(&format!(
            "INSERT INTO api_tokens (tenant_id,name,token,created_at) \
             VALUES ({tenant_id},'{}','{}',{})",
            esc(name),
            esc(token),
            now()
        ))
        .await?;
        Ok(self.count("SELECT MAX(id) AS n FROM api_tokens").await?)
    }

    async fn api_token_delete(&self, id: i64) -> Result<(), ApiError> {
        self.exec(&format!("DELETE FROM api_tokens WHERE id={id}"))
            .await
    }

    async fn api_token_set_enabled(&self, id: i64, enabled: bool) -> Result<(), ApiError> {
        self.exec(&format!(
            "UPDATE api_tokens SET enabled={} WHERE id={id}",
            enabled as i64
        ))
        .await
    }

    async fn totals(&self) -> Result<Totals, ApiError> {
        self.totals_impl("").await
    }

    async fn tenant_totals(&self, tenant_id: i64) -> Result<Totals, ApiError> {
        self.totals_impl(&format!(" WHERE tenant_id={tenant_id}")).await
    }

    async fn tenants(&self) -> Result<Vec<Tenant>, ApiError> {
        Ok(self
            .rows("SELECT * FROM tenants ORDER BY name")
            .await?
            .iter()
            .map(tenant_of)
            .collect())
    }

    async fn tenant(&self, id: i64) -> Result<Option<Tenant>, ApiError> {
        Ok(self
            .rows(&format!("SELECT * FROM tenants WHERE id={id}"))
            .await?
            .first()
            .map(tenant_of))
    }

    async fn tenant_create(&self, t: &Tenant) -> Result<i64, ApiError> {
        self.exec(&format!(
            "INSERT INTO tenants (name,slug,remark,enable,created_at,updated_at) \
             VALUES ('{}','{}','{}',{},{},{})",
            esc(&t.name),
            esc(&t.slug),
            esc(&t.remark),
            t.enable as i64,
            now(),
            now()
        ))
        .await?;
        Ok(self.count("SELECT MAX(id) AS n FROM tenants").await?)
    }

    async fn tenant_update(&self, t: &Tenant) -> Result<(), ApiError> {
        self.exec(&format!(
            "UPDATE tenants SET name='{}',slug='{}',remark='{}',enable={},updated_at={} \
             WHERE id={}",
            esc(&t.name),
            esc(&t.slug),
            esc(&t.remark),
            t.enable as i64,
            now(),
            t.id
        ))
        .await
    }

    async fn plans(&self) -> Result<Vec<Plan>, ApiError> {
        Ok(self
            .rows("SELECT * FROM plans ORDER BY price_cents")
            .await?
            .iter()
            .map(plan_of)
            .collect())
    }

    async fn plan(&self, id: i64) -> Result<Option<Plan>, ApiError> {
        Ok(self
            .rows(&format!("SELECT * FROM plans WHERE id={id}"))
            .await?
            .first()
            .map(plan_of))
    }

    async fn subscription_for(&self, tenant_id: i64) -> Result<Option<Subscription>, ApiError> {
        Ok(self
            .rows(&format!(
                "SELECT * FROM subscriptions WHERE tenant_id={tenant_id} AND status='active' \
                 ORDER BY end_at DESC LIMIT 1"
            ))
            .await?
            .first()
            .map(sub_of))
    }

    async fn subscription_create(&self, sub: &Subscription) -> Result<i64, ApiError> {
        self.exec(&format!(
            "INSERT INTO subscriptions (tenant_id,plan_id,status,start_at,end_at,auto_renew,\
             created_at) VALUES ({},{},'{}',{},{},{},{})",
            sub.tenant_id,
            sub.plan_id,
            esc(&sub.status),
            sub.start_at,
            sub.end_at,
            sub.auto_renew as i64,
            now()
        ))
        .await?;
        Ok(self.count("SELECT MAX(id) AS n FROM subscriptions").await?)
    }

    async fn subscription_update(&self, sub: &Subscription) -> Result<(), ApiError> {
        self.exec(&format!(
            "UPDATE subscriptions SET plan_id={},status='{}',start_at={},end_at={},\
             auto_renew={} WHERE id={}",
            sub.plan_id,
            esc(&sub.status),
            sub.start_at,
            sub.end_at,
            sub.auto_renew as i64,
            sub.id
        ))
        .await
    }

    async fn invoices(&self, tenant_id: Option<i64>) -> Result<Vec<Invoice>, ApiError> {
        let filter = match tenant_id {
            Some(t) => format!(" WHERE tenant_id={t}"),
            None => String::new(),
        };
        Ok(self
            .rows(&format!(
                "SELECT * FROM invoices{filter} ORDER BY created_at DESC"
            ))
            .await?
            .iter()
            .map(invoice_of)
            .collect())
    }

    async fn invoice_create(&self, inv: &Invoice) -> Result<i64, ApiError> {
        self.exec(&format!(
            "INSERT INTO invoices (tenant_id,subscription_id,amount_cents,currency,status,\
             period_start,period_end,created_at) VALUES ({},{},{},'{}','{}',{},{},{})",
            inv.tenant_id,
            inv.subscription_id,
            inv.amount_cents,
            esc(&inv.currency),
            esc(&inv.status),
            inv.period_start,
            inv.period_end,
            now()
        ))
        .await?;
        Ok(self.count("SELECT MAX(id) AS n FROM invoices").await?)
    }

    async fn invoice_mark_paid(&self, id: i64, paid_at: i64) -> Result<(), ApiError> {
        self.exec(&format!(
            "UPDATE invoices SET status='paid', paid_at={paid_at} WHERE id={id}"
        ))
        .await
    }

    async fn usage_for(
        &self,
        tenant_id: i64,
        period_start: i64,
    ) -> Result<Option<UsageSnapshot>, ApiError> {
        Ok(self
            .rows(&format!(
                "SELECT * FROM usage_snapshots WHERE tenant_id={tenant_id} \
                 AND period_start={period_start}"
            ))
            .await?
            .first()
            .map(usage_of))
    }

    async fn usage_put(&self, u: &UsageSnapshot) -> Result<(), ApiError> {
        self.exec(&format!(
            "INSERT INTO usage_snapshots (tenant_id,period_start,period_end,traffic_up,\
             traffic_down,clients,inbounds,nodes) VALUES ({},{},{},{},{},{},{},{}) \
             ON CONFLICT(tenant_id,period_start) DO UPDATE SET period_end={},traffic_up={},\
             traffic_down={},clients={},inbounds={},nodes={}",
            u.tenant_id,
            u.period_start,
            u.period_end,
            u.traffic_up,
            u.traffic_down,
            u.clients,
            u.inbounds,
            u.nodes,
            u.period_end,
            u.traffic_up,
            u.traffic_down,
            u.clients,
            u.inbounds,
            u.nodes
        ))
        .await
    }

    async fn hwids(&self, tenant_id: i64, email: &str) -> Result<Vec<ClientHwid>, ApiError> {
        Ok(self
            .rows(&format!(
                "SELECT email, hwid, blocked, created_at FROM client_hwids \
                 WHERE tenant_id={tenant_id} AND email='{}' ORDER BY created_at",
                esc(email)
            ))
            .await?
            .iter()
            .map(|r| ClientHwid {
                email: sc(r, "email"),
                hwid: sc(r, "hwid"),
                blocked: bc(r, "blocked"),
                created_at: i64c(r, "created_at"),
            })
            .collect())
    }

    async fn hwid_add(&self, tenant_id: i64, email: &str, hwid: &str) -> Result<(), ApiError> {
        self.exec(&format!(
            "INSERT OR IGNORE INTO client_hwids (tenant_id,email,hwid,created_at) \
             VALUES ({tenant_id},'{}','{}',{})",
            esc(email),
            esc(hwid),
            now()
        ))
        .await
    }

    async fn hwid_delete(&self, tenant_id: i64, email: &str, hwid: &str) -> Result<(), ApiError> {
        self.exec(&format!(
            "DELETE FROM client_hwids WHERE tenant_id={tenant_id} AND email='{}' AND hwid='{}'",
            esc(email),
            esc(hwid)
        ))
        .await
    }

    async fn hwid_block(
        &self,
        tenant_id: i64,
        email: &str,
        hwid: &str,
        blocked: bool,
    ) -> Result<(), ApiError> {
        self.exec(&format!(
            "UPDATE client_hwids SET blocked={} WHERE tenant_id={tenant_id} AND email='{}' \
             AND hwid='{}'",
            blocked as i64,
            esc(email),
            esc(hwid)
        ))
        .await
    }

    async fn wireguard_devices(
        &self,
        tenant_id: i64,
        email: &str,
    ) -> Result<Vec<WireguardDevice>, ApiError> {
        Ok(self
            .rows(&format!(
                "SELECT * FROM wireguard_devices WHERE tenant_id={tenant_id} AND email='{}'",
                esc(email)
            ))
            .await?
            .iter()
            .map(|r| WireguardDevice {
                id: i64c(r, "id"),
                email: sc(r, "email"),
                public_key: sc(r, "public_key"),
                address: sc(r, "address"),
                inbound_id: i64c(r, "inbound_id"),
                last_handshake: i64c(r, "last_handshake"),
                created_at: i64c(r, "created_at"),
            })
            .collect())
    }

    async fn wireguard_device_delete(
        &self,
        tenant_id: i64,
        _email: &str,
        id: i64,
    ) -> Result<(), ApiError> {
        self.exec(&format!(
            "DELETE FROM wireguard_devices WHERE tenant_id={tenant_id} AND id={id}"
        ))
        .await
    }

    async fn client_ips(&self, tenant_id: i64, email: &str) -> Result<Vec<ClientIp>, ApiError> {
        Ok(self
            .rows(&format!(
                "SELECT email, ip, last_seen FROM client_ips WHERE tenant_id={tenant_id} \
                 AND email='{}' ORDER BY last_seen DESC",
                esc(email)
            ))
            .await?
            .iter()
            .map(|r| ClientIp {
                email: sc(r, "email"),
                ip: sc(r, "ip"),
                last_seen: i64c(r, "last_seen"),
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
        self.exec(&format!(
            "INSERT INTO client_ips (tenant_id,email,ip,last_seen) \
             VALUES ({tenant_id},'{}','{}',{last_seen}) \
             ON CONFLICT(tenant_id,email,ip) DO UPDATE SET last_seen={last_seen}",
            esc(email),
            esc(ip)
        ))
        .await
    }

    async fn client_ips_clear(&self, tenant_id: i64, email: &str) -> Result<(), ApiError> {
        self.exec(&format!(
            "DELETE FROM client_ips WHERE tenant_id={tenant_id} AND email='{}'",
            esc(email)
        ))
        .await
    }

    async fn reality_watchers(&self, tenant_id: i64) -> Result<Vec<RealityWatcher>, ApiError> {
        Ok(self
            .rows(&format!(
                "SELECT inbound_id,target,enabled,status,last_check FROM reality_watchers \
                 WHERE tenant_id={tenant_id}"
            ))
            .await?
            .iter()
            .map(|r| RealityWatcher {
                inbound_id: i64c(r, "inbound_id"),
                target: sc(r, "target"),
                enabled: bc(r, "enabled"),
                status: sc(r, "status"),
                last_check: i64c(r, "last_check"),
            })
            .collect())
    }

    async fn reality_put(&self, tenant_id: i64, w: &RealityWatcher) -> Result<(), ApiError> {
        self.exec(&format!(
            "INSERT INTO reality_watchers (tenant_id,inbound_id,target,enabled,status,last_check) \
             VALUES ({tenant_id},{},'{}',{},'{}',{}) \
             ON CONFLICT(tenant_id,inbound_id) DO UPDATE SET target='{}', enabled={}, \
             status='{}', last_check={}",
            w.inbound_id,
            esc(&w.target),
            w.enabled as i64,
            esc(&w.status),
            w.last_check,
            esc(&w.target),
            w.enabled as i64,
            esc(&w.status),
            w.last_check
        ))
        .await
    }

    async fn sub_balancers(&self, tenant_id: i64) -> Result<Vec<SubBalancer>, ApiError> {
        Ok(self
            .rows(&format!(
                "SELECT * FROM sub_balancers WHERE tenant_id={tenant_id} ORDER BY tag"
            ))
            .await?
            .iter()
            .map(|r| SubBalancer {
                id: i64c(r, "id"),
                tag: sc(r, "tag"),
                strategy: sc(r, "strategy"),
                targets: serde_json::from_str(&sc(r, "targets")).unwrap_or_default(),
            })
            .collect())
    }

    async fn sub_balancer_put(
        &self,
        tenant_id: i64,
        b: &SubBalancer,
    ) -> Result<i64, ApiError> {
        self.exec(&format!(
            "INSERT INTO sub_balancers (tenant_id,tag,strategy,targets) \
             VALUES ({tenant_id},'{}','{}','{}') \
             ON CONFLICT(tenant_id,tag) DO UPDATE SET strategy='{}', targets='{}'",
            esc(&b.tag),
            esc(&b.strategy),
            esc(&serde_json::to_string(&b.targets).unwrap_or_else(|_| "[]".into())),
            esc(&b.strategy),
            esc(&serde_json::to_string(&b.targets).unwrap_or_else(|_| "[]".into()))
        ))
        .await?;
        Ok(self
            .rows(&format!(
                "SELECT id FROM sub_balancers WHERE tenant_id={tenant_id} AND tag='{}'",
                esc(&b.tag)
            ))
            .await?
            .first()
            .map(|r| i64c(r, "id"))
            .unwrap_or(0))
    }

    async fn sub_balancer_delete(&self, tenant_id: i64, id: i64) -> Result<(), ApiError> {
        self.exec(&format!(
            "DELETE FROM sub_balancers WHERE tenant_id={tenant_id} AND id={id}"
        ))
        .await
    }

    async fn outbound_subs(&self, tenant_id: i64) -> Result<Vec<OutboundSub>, ApiError> {
        Ok(self
            .rows(&format!(
                "SELECT * FROM outbound_subs WHERE tenant_id={tenant_id} ORDER BY name"
            ))
            .await?
            .iter()
            .map(|r| OutboundSub {
                id: i64c(r, "id"),
                name: sc(r, "name"),
                url: sc(r, "url"),
                enabled: bc(r, "enabled"),
                update_interval: i64c(r, "update_interval"),
                last_fetch: i64c(r, "last_fetch"),
                last_error: sc(r, "last_error"),
                outbounds: serde_json::from_str(&sc(r, "outbounds"))
                    .unwrap_or(serde_json::Value::Array(vec![])),
            })
            .collect())
    }

    async fn outbound_sub_put(&self, tenant_id: i64, sub: &OutboundSub) -> Result<i64, ApiError> {
        self.exec(&format!(
            "INSERT INTO outbound_subs (tenant_id,name,url,enabled,update_interval,outbounds) \
             VALUES ({tenant_id},'{}','{}',{},{},'{}') \
             ON CONFLICT(tenant_id,name) DO UPDATE SET url='{}', enabled={}, update_interval={}",
            esc(&sub.name),
            esc(&sub.url),
            sub.enabled as i64,
            sub.update_interval,
            esc(&sub.outbounds.to_string()),
            esc(&sub.url),
            sub.enabled as i64,
            sub.update_interval
        ))
        .await?;
        Ok(self
            .rows(&format!(
                "SELECT id FROM outbound_subs WHERE tenant_id={tenant_id} AND name='{}'",
                esc(&sub.name)
            ))
            .await?
            .first()
            .map(|r| i64c(r, "id"))
            .unwrap_or(0))
    }

    async fn outbound_sub_delete(&self, tenant_id: i64, id: i64) -> Result<(), ApiError> {
        self.exec(&format!(
            "DELETE FROM outbound_subs WHERE tenant_id={tenant_id} AND id={id}"
        ))
        .await
    }

    async fn client_external_links(
        &self,
        tenant_id: i64,
        email: &str,
    ) -> Result<Vec<ClientExternalLink>, ApiError> {
        Ok(self
            .rows(&format!(
                "SELECT * FROM client_external_links WHERE tenant_id={tenant_id} AND email='{}'",
                esc(email)
            ))
            .await?
            .iter()
            .map(|r| ClientExternalLink {
                id: i64c(r, "id"),
                email: sc(r, "email"),
                remark: sc(r, "remark"),
                url: sc(r, "url"),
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
        self.exec(&format!(
            "INSERT INTO client_external_links (tenant_id,email,remark,url) \
             VALUES ({tenant_id},'{}','{}','{}') \
             ON CONFLICT(tenant_id,email,url) DO UPDATE SET remark='{}'",
            esc(email),
            esc(remark),
            esc(url),
            esc(remark)
        ))
        .await?;
        Ok(self
            .rows(&format!(
                "SELECT id FROM client_external_links WHERE tenant_id={tenant_id} \
                 AND email='{}' AND url='{}'",
                esc(email),
                esc(url)
            ))
            .await?
            .first()
            .map(|r| i64c(r, "id"))
            .unwrap_or(0))
    }

    async fn provisions(&self, tenant_id: i64) -> Result<Vec<NodeProvision>, ApiError> {
        Ok(self
            .rows(&format!("SELECT * FROM node_provisions WHERE tenant_id={tenant_id}"))
            .await?
            .iter()
            .map(provision_of)
            .collect())
    }

    async fn provision_for(
        &self,
        tenant_id: i64,
        node_id: i64,
    ) -> Result<Option<NodeProvision>, ApiError> {
        Ok(self
            .rows(&format!(
                "SELECT * FROM node_provisions WHERE tenant_id={tenant_id} AND node_id={node_id}"
            ))
            .await?
            .first()
            .map(provision_of))
    }

    async fn provision_put(&self, p: &NodeProvision) -> Result<i64, ApiError> {
        let nid = p.node_id.map(|n| n.to_string()).unwrap_or_else(|| "NULL".into());
        self.exec(&format!(
            "INSERT INTO node_provisions (tenant_id,node_id,provider,mode,template,region,\
             instance_id,state,last_active,last_scale,idle_seconds,max_runtime_seconds,\
             monthly_budget_cents,spent_cents,last_error,created_at,updated_at) \
             VALUES ({},{} ,'{}','{}','{}','{}','{}','{}',{},{},{},{},{},{} ,'{}',{},{}) \
             ON CONFLICT(tenant_id,node_id) DO UPDATE SET provider='{}', mode='{}', template='{}', \
             region='{}', idle_seconds={}, max_runtime_seconds={}, monthly_budget_cents={}, \
             updated_at={}",
            p.tenant_id,
            nid,
            esc(&p.provider),
            esc(&p.mode),
            esc(&p.template),
            esc(&p.region),
            esc(&p.instance_id),
            esc(&p.state),
            p.last_active,
            p.last_scale,
            p.idle_seconds,
            p.max_runtime_seconds,
            p.monthly_budget_cents,
            p.spent_cents,
            esc(&p.last_error),
            now(),
            now(),
            esc(&p.provider),
            esc(&p.mode),
            esc(&p.template),
            esc(&p.region),
            p.idle_seconds,
            p.max_runtime_seconds,
            p.monthly_budget_cents,
            now()
        ))
        .await?;
        Ok(self
            .rows(&format!(
                "SELECT id FROM node_provisions WHERE tenant_id={} AND node_id={}",
                p.tenant_id, nid
            ))
            .await?
            .first()
            .map(|r| i64c(r, "id"))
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
        self.exec(&format!(
            "UPDATE node_provisions SET state='{}', instance_id='{}', last_active={}, \
             last_scale={}, spent_cents={}, last_error='{}', updated_at={} \
             WHERE tenant_id={tenant_id} AND node_id={node_id}",
            esc(state),
            esc(instance_id),
            last_active,
            last_scale,
            spent_cents,
            esc(last_error),
            now()
        ))
        .await
    }

    async fn dynamic_provisions_due(&self) -> Result<Vec<NodeProvision>, ApiError> {
        Ok(self
            .rows(
                "SELECT * FROM node_provisions WHERE mode='dynamic' AND state<>'disabled'",
            )
            .await?
            .iter()
            .map(provision_of)
            .collect())
    }

    async fn outbound_proxies(&self, tenant_id: i64) -> Result<Vec<OutboundProxy>, ApiError> {
        Ok(self
            .rows(&format!(
                "SELECT * FROM outbound_proxies WHERE tenant_id={tenant_id} ORDER BY name"
            ))
            .await?
            .iter()
            .map(outbound_of)
            .collect())
    }

    async fn outbound_proxy_put(&self, p: &OutboundProxy) -> Result<i64, ApiError> {
        self.exec(&format!(
            "INSERT INTO outbound_proxies (tenant_id,name,kind,address,port,username,\
             password,settings,enable,created_at) VALUES ({},'{}','{}','{}',{},'{}','{}','{}',{},{}) \
             ON CONFLICT(tenant_id,name) DO UPDATE SET kind='{}', address='{}', port={}, \
             username='{}', password='{}', settings='{}', enable={}",
            p.tenant_id,
            esc(&p.name),
            esc(&p.kind),
            esc(&p.address),
            p.port,
            esc(&p.username),
            esc(&p.password),
            esc(&p.settings),
            p.enable as i64,
            now(),
            esc(&p.kind),
            esc(&p.address),
            p.port,
            esc(&p.username),
            esc(&p.password),
            esc(&p.settings),
            p.enable as i64
        ))
        .await?;
        Ok(self
            .rows(&format!(
                "SELECT id FROM outbound_proxies WHERE tenant_id={} AND name='{}'",
                p.tenant_id,
                esc(&p.name)
            ))
            .await?
            .first()
            .map(|r| i64c(r, "id"))
            .unwrap_or(0))
    }

    async fn outbound_proxy_delete(&self, tenant_id: i64, id: i64) -> Result<(), ApiError> {
        self.exec(&format!(
            "DELETE FROM outbound_proxies WHERE tenant_id={tenant_id} AND id={id}"
        ))
        .await
    }

    async fn routing_rules_for(
        &self,
        tenant_id: i64,
        node_id: i64,
    ) -> Result<Vec<RoutingRule>, ApiError> {
        Ok(self
            .rows(&format!(
                "SELECT * FROM routing_rules WHERE tenant_id={tenant_id} AND enable=1 \
                 AND (node_id IS NULL OR node_id={node_id}) ORDER BY priority, id"
            ))
            .await?
            .iter()
            .map(routing_of)
            .collect())
    }

    async fn routing_rule_put(&self, r: &RoutingRule) -> Result<i64, ApiError> {
        let nid = r.node_id.map(|n| n.to_string()).unwrap_or_else(|| "NULL".into());
        self.exec(&format!(
            "INSERT INTO routing_rules (tenant_id,node_id,name,priority,match_kind,match_value,\
             inbound_tags,targets,strategy,enable,created_at,updated_at) \
             VALUES ({},{} ,'{}',{},'{}','{}','{}','{}','{}',{},{},{})",
            r.tenant_id,
            nid,
            esc(&r.name),
            r.priority,
            esc(&r.match_kind),
            esc(&r.match_value),
            esc(&serde_json::to_string(&r.inbound_tags).unwrap_or_else(|_| "[]".into())),
            esc(&serde_json::to_string(&r.targets).unwrap_or_else(|_| "[]".into())),
            esc(&r.strategy),
            r.enable as i64,
            now(),
            now()
        ))
        .await?;
        Ok(self
            .count(&format!(
                "SELECT MAX(id) AS n FROM routing_rules WHERE tenant_id={}",
                r.tenant_id
            ))
            .await?)
    }

    async fn routing_rule_delete(&self, tenant_id: i64, id: i64) -> Result<(), ApiError> {
        self.exec(&format!(
            "DELETE FROM routing_rules WHERE tenant_id={tenant_id} AND id={id}"
        ))
        .await
    }

    async fn api_keys(&self, tenant_id: i64) -> Result<Vec<ApiKey>, ApiError> {
        Ok(self
            .rows(&format!(
                "SELECT id,tenant_id,name,prefix,scope,enabled,created_at,last_used_at \
                 FROM api_keys WHERE tenant_id={tenant_id} ORDER BY id"
            ))
            .await?
            .iter()
            .map(key_of)
            .collect())
    }

    async fn api_key_create(&self, k: &ApiKey, hash: &str) -> Result<i64, ApiError> {
        self.exec(&format!(
            "INSERT INTO api_keys (tenant_id,name,prefix,hash,scope,enabled,created_at) \
             VALUES ({},'{}','{}','{}','{}',{},{})",
            k.tenant_id,
            esc(&k.name),
            esc(&k.prefix),
            esc(hash),
            esc(&k.scope),
            k.enabled as i64,
            now()
        ))
        .await?;
        Ok(self.count("SELECT MAX(id) AS n FROM api_keys").await?)
    }

    async fn api_key_resolve(&self, hash: &str) -> Result<Option<ApiKey>, ApiError> {
        Ok(self
            .rows(&format!(
                "SELECT id,tenant_id,name,prefix,scope,enabled,created_at,last_used_at \
                 FROM api_keys WHERE hash='{}' AND enabled=1",
                esc(hash)
            ))
            .await?
            .first()
            .map(key_of))
    }

    async fn api_key_revoke(&self, id: i64) -> Result<(), ApiError> {
        self.exec(&format!("DELETE FROM api_keys WHERE id={id}"))
            .await
    }

    async fn api_key_touch(&self, id: i64, at: i64) -> Result<(), ApiError> {
        self.exec(&format!(
            "UPDATE api_keys SET last_used_at={at} WHERE id={id}"
        ))
        .await
    }
}

impl SqliteStore {
    async fn totals_impl(&self, filter: &str) -> Result<Totals, ApiError> {
        let nodes = self
            .count(&format!("SELECT COUNT(*) AS n FROM nodes{filter}"))
            .await?;
        let inbounds = self
            .count(&format!("SELECT COUNT(*) AS n FROM inbounds{filter}"))
            .await?;
        let client = self
            .count(&format!("SELECT COUNT(*) AS n FROM clients{filter}"))
            .await?;
        let active = self
            .count(&format!(
                "SELECT COUNT(*) AS n FROM clients{filter}{}",
                if filter.is_empty() {
                    " WHERE enable=1"
                } else {
                    " AND enable=1"
                }
            ))
            .await?;
        let rows = self
            .rows(&format!(
                "SELECT COALESCE(SUM(up),0) AS up, COALESCE(SUM(down),0) AS down \
                 FROM client_traffics{filter}"
            ))
            .await?;
        let traffic = rows.first();
        let tenants = self.count("SELECT COUNT(*) AS n FROM tenants").await?;
        Ok(Totals {
            nodes,
            tenants,
            inbound: inbounds,
            client,
            online: 0,
            active,
            disabled: client - active,
            depleted: 0,
            traffic_up: traffic.map(|r| i64c(r, "up")).unwrap_or(0),
            traffic_down: traffic.map(|r| i64c(r, "down")).unwrap_or(0),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::esc;

    #[test]
    fn esc_doubles_quotes() {
        assert_eq!(esc("it's"), "it''s");
        assert_eq!(esc("'; DROP TABLE nodes; --"), "''; DROP TABLE nodes; --");
    }

    #[test]
    fn esc_strips_nul() {
        assert_eq!(esc("a\0b"), "ab");
    }
}
