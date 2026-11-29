-- xui-cloud schema. Multi-tenant control plane for Xray/3x-ui nodes.
-- Every operational row carries tenant_id so one deployment can bill several
-- hostels without cross-tenant visibility.

CREATE TABLE IF NOT EXISTS tenants (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL,
  slug TEXT NOT NULL UNIQUE,
  remark TEXT NOT NULL DEFAULT '',
  enable INTEGER NOT NULL DEFAULT 1,
  created_at INTEGER NOT NULL DEFAULT 0,
  updated_at INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS tenant_users (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  tenant_id INTEGER NOT NULL REFERENCES tenants(id),
  username TEXT NOT NULL UNIQUE,
  password TEXT NOT NULL,
  role TEXT NOT NULL DEFAULT 'owner',
  login_epoch INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS plans (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL,
  slug TEXT NOT NULL UNIQUE,
  price_cents INTEGER NOT NULL DEFAULT 0,
  currency TEXT NOT NULL DEFAULT 'USD',
  interval TEXT NOT NULL DEFAULT 'monthly',
  traffic_bytes INTEGER NOT NULL DEFAULT 0,
  client_limit INTEGER NOT NULL DEFAULT 0,
  inbound_limit INTEGER NOT NULL DEFAULT 0,
  node_limit INTEGER NOT NULL DEFAULT 0,
  tenant_limit INTEGER NOT NULL DEFAULT 0,
  enable INTEGER NOT NULL DEFAULT 1,
  created_at INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS subscriptions (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  tenant_id INTEGER NOT NULL REFERENCES tenants(id),
  plan_id INTEGER NOT NULL REFERENCES plans(id),
  status TEXT NOT NULL DEFAULT 'active',
  start_at INTEGER NOT NULL DEFAULT 0,
  end_at INTEGER NOT NULL DEFAULT 0,
  auto_renew INTEGER NOT NULL DEFAULT 1,
  created_at INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS invoices (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  tenant_id INTEGER NOT NULL REFERENCES tenants(id),
  subscription_id INTEGER NOT NULL DEFAULT 0,
  amount_cents INTEGER NOT NULL DEFAULT 0,
  currency TEXT NOT NULL DEFAULT 'USD',
  status TEXT NOT NULL DEFAULT 'open',
  period_start INTEGER NOT NULL DEFAULT 0,
  period_end INTEGER NOT NULL DEFAULT 0,
  paid_at INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS usage_snapshots (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  tenant_id INTEGER NOT NULL REFERENCES tenants(id),
  period_start INTEGER NOT NULL,
  period_end INTEGER NOT NULL,
  traffic_up INTEGER NOT NULL DEFAULT 0,
  traffic_down INTEGER NOT NULL DEFAULT 0,
  clients INTEGER NOT NULL DEFAULT 0,
  inbounds INTEGER NOT NULL DEFAULT 0,
  nodes INTEGER NOT NULL DEFAULT 0,
  UNIQUE (tenant_id, period_start)
);

CREATE TABLE IF NOT EXISTS api_keys (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  tenant_id INTEGER NOT NULL REFERENCES tenants(id),
  name TEXT NOT NULL,
  prefix TEXT NOT NULL,
  hash TEXT NOT NULL UNIQUE,
  scope TEXT NOT NULL DEFAULT 'api',
  enabled INTEGER NOT NULL DEFAULT 1,
  created_at INTEGER NOT NULL DEFAULT 0,
  last_used_at INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS nodes (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  tenant_id INTEGER NOT NULL REFERENCES tenants(id),
  name TEXT NOT NULL,
  remark TEXT NOT NULL DEFAULT '',
  scheme TEXT NOT NULL DEFAULT 'https',
  address TEXT NOT NULL,
  port INTEGER NOT NULL,
  base_path TEXT NOT NULL DEFAULT '/',
  api_token TEXT NOT NULL DEFAULT '',
  enable INTEGER NOT NULL DEFAULT 1,
  allow_private_address INTEGER NOT NULL DEFAULT 0,
  tls_verify_mode TEXT NOT NULL DEFAULT 'verify',
  pinned_cert_sha256 TEXT NOT NULL DEFAULT '',
  inbound_sync_mode TEXT NOT NULL DEFAULT 'all',
  inbound_tags TEXT NOT NULL DEFAULT '[]',
  outbound_tag TEXT NOT NULL DEFAULT '',
  guid TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL DEFAULT 'unknown',
  last_heartbeat INTEGER NOT NULL DEFAULT 0,
  latency_ms INTEGER NOT NULL DEFAULT 0,
  xray_version TEXT NOT NULL DEFAULT '',
  panel_version TEXT NOT NULL DEFAULT '',
  cpu_pct REAL NOT NULL DEFAULT 0,
  mem_pct REAL NOT NULL DEFAULT 0,
  uptime_secs INTEGER NOT NULL DEFAULT 0,
  net_up INTEGER NOT NULL DEFAULT 0,
  net_down INTEGER NOT NULL DEFAULT 0,
  last_error TEXT NOT NULL DEFAULT '',
  xray_state TEXT NOT NULL DEFAULT '',
  xray_error TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL DEFAULT 0,
  updated_at INTEGER NOT NULL DEFAULT 0,
  UNIQUE (tenant_id, name)
);

CREATE TABLE IF NOT EXISTS inbounds (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  tenant_id INTEGER NOT NULL REFERENCES tenants(id),
  user_id INTEGER NOT NULL DEFAULT 0,
  up INTEGER NOT NULL DEFAULT 0,
  down INTEGER NOT NULL DEFAULT 0,
  total INTEGER NOT NULL DEFAULT 0,
  remark TEXT NOT NULL DEFAULT '',
  enable INTEGER NOT NULL DEFAULT 1,
  expiry_time INTEGER NOT NULL DEFAULT 0,
  traffic_reset TEXT NOT NULL DEFAULT 'never',
  traffic_reset_day INTEGER NOT NULL DEFAULT 1,
  last_traffic_reset_time INTEGER NOT NULL DEFAULT 0,
  listen TEXT NOT NULL DEFAULT '',
  port INTEGER NOT NULL DEFAULT 0,
  protocol TEXT NOT NULL,
  settings TEXT NOT NULL DEFAULT '{}',
  stream_settings TEXT NOT NULL DEFAULT '{}',
  sniffing TEXT NOT NULL DEFAULT '{}',
  tag TEXT NOT NULL UNIQUE,
  node_id INTEGER REFERENCES nodes(id),
  sub_sort_index INTEGER NOT NULL DEFAULT 1,
  exclude_from_sub INTEGER NOT NULL DEFAULT 0,
  origin_node_guid TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL DEFAULT 0,
  updated_at INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS clients (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  tenant_id INTEGER NOT NULL REFERENCES tenants(id),
  email TEXT NOT NULL UNIQUE,
  payload TEXT NOT NULL DEFAULT '{}',
  group_name TEXT,
  enable INTEGER NOT NULL DEFAULT 1,
  created_at INTEGER NOT NULL DEFAULT 0,
  updated_at INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS client_traffics (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  tenant_id INTEGER NOT NULL REFERENCES tenants(id),
  inbound_id INTEGER NOT NULL,
  enable INTEGER NOT NULL DEFAULT 1,
  email TEXT NOT NULL UNIQUE,
  up INTEGER NOT NULL DEFAULT 0,
  down INTEGER NOT NULL DEFAULT 0,
  total INTEGER NOT NULL DEFAULT 0,
  expiry_time INTEGER NOT NULL DEFAULT 0,
  reset INTEGER NOT NULL DEFAULT 0,
  reset_day INTEGER NOT NULL DEFAULT 0,
  reset_weekday INTEGER NOT NULL DEFAULT 0,
  reset_max INTEGER NOT NULL DEFAULT 0,
  reset_count INTEGER NOT NULL DEFAULT 0,
  last_online INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS client_groups (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  tenant_id INTEGER NOT NULL REFERENCES tenants(id),
  name TEXT NOT NULL,
  remark TEXT NOT NULL DEFAULT '',
  UNIQUE (tenant_id, name)
);

CREATE TABLE IF NOT EXISTS client_inbounds (
  tenant_id INTEGER NOT NULL,
  email TEXT NOT NULL,
  inbound_id INTEGER NOT NULL,
  UNIQUE (tenant_id, email, inbound_id)
);

CREATE TABLE IF NOT EXISTS hosts (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  tenant_id INTEGER NOT NULL REFERENCES tenants(id),
  remark TEXT NOT NULL DEFAULT '',
  address TEXT NOT NULL DEFAULT '',
  port INTEGER NOT NULL DEFAULT 443,
  path TEXT NOT NULL DEFAULT '',
  sni TEXT NOT NULL DEFAULT '',
  host TEXT NOT NULL DEFAULT '',
  security TEXT NOT NULL DEFAULT 'same',
  tags TEXT NOT NULL DEFAULT '[]',
  enable INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE IF NOT EXISTS settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL DEFAULT ''
);

CREATE TABLE IF NOT EXISTS api_tokens (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  tenant_id INTEGER NOT NULL DEFAULT 0,
  name TEXT NOT NULL,
  token TEXT NOT NULL UNIQUE,
  enabled INTEGER NOT NULL DEFAULT 1,
  created_at INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS idx_nodes_tenant ON nodes (tenant_id, enable);
CREATE INDEX IF NOT EXISTS idx_inbounds_tenant ON inbounds (tenant_id, node_id);
CREATE INDEX IF NOT EXISTS idx_clients_tenant ON clients (tenant_id, enable);
CREATE INDEX IF NOT EXISTS idx_client_traffics_tenant ON client_traffics (tenant_id, inbound_id);
CREATE INDEX IF NOT EXISTS idx_usage_tenant ON usage_snapshots (tenant_id, period_start);
CREATE INDEX IF NOT EXISTS idx_invoices_tenant ON invoices (tenant_id, status);
CREATE INDEX IF NOT EXISTS idx_apikeys_hash ON api_keys (hash);
