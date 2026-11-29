-- Node provisioning, dynamic lifecycle, and outbound routing.

-- A node can be created ahead of time (static) or spun up on demand by a
-- provisioner and released when idle (dynamic).
CREATE TABLE IF NOT EXISTS node_provisions (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  tenant_id INTEGER NOT NULL REFERENCES tenants(id),
  node_id INTEGER REFERENCES nodes(id),
  provider TEXT NOT NULL,
  mode TEXT NOT NULL DEFAULT 'static',
  template TEXT NOT NULL DEFAULT '',
  region TEXT NOT NULL DEFAULT '',
  -- Provider-side instance id; empty until the create call settles.
  instance_id TEXT NOT NULL DEFAULT '',
  state TEXT NOT NULL DEFAULT 'idle',
  -- Unix seconds; 0 means "not running".
  last_active INTEGER NOT NULL DEFAULT 0,
  last_scale INTEGER NOT NULL DEFAULT 0,
  idle_seconds INTEGER NOT NULL DEFAULT 600,
  max_runtime_seconds INTEGER NOT NULL DEFAULT 0,
  monthly_budget_cents INTEGER NOT NULL DEFAULT 0,
  spent_cents INTEGER NOT NULL DEFAULT 0,
  last_error TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL DEFAULT 0,
  updated_at INTEGER NOT NULL DEFAULT 0,
  UNIQUE (tenant_id, node_id)
);

-- An outbound transport a node can route traffic through.
CREATE TABLE IF NOT EXISTS outbound_proxies (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  tenant_id INTEGER NOT NULL REFERENCES tenants(id),
  name TEXT NOT NULL,
  kind TEXT NOT NULL,
  address TEXT NOT NULL DEFAULT '',
  port INTEGER NOT NULL DEFAULT 0,
  username TEXT NOT NULL DEFAULT '',
  password TEXT NOT NULL DEFAULT '',
  -- Interface name for `interface`, or extra protocol settings as JSON.
  settings TEXT NOT NULL DEFAULT '{}',
  enable INTEGER NOT NULL DEFAULT 1,
  created_at INTEGER NOT NULL DEFAULT 0,
  UNIQUE (tenant_id, name)
);

-- A routing rule: traffic matching `match` leaves through `targets` in order,
-- the first reachable one winning.
CREATE TABLE IF NOT EXISTS routing_rules (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  tenant_id INTEGER NOT NULL REFERENCES tenants(id),
  node_id INTEGER REFERENCES nodes(id),
  name TEXT NOT NULL,
  priority INTEGER NOT NULL DEFAULT 100,
  match_kind TEXT NOT NULL DEFAULT 'all',
  match_value TEXT NOT NULL DEFAULT '',
  inbound_tags TEXT NOT NULL DEFAULT '[]',
  targets TEXT NOT NULL DEFAULT '[]',
  strategy TEXT NOT NULL DEFAULT 'failover',
  enable INTEGER NOT NULL DEFAULT 1,
  created_at INTEGER NOT NULL DEFAULT 0,
  updated_at INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS idx_provisions_tenant ON node_provisions (tenant_id, state);
CREATE INDEX IF NOT EXISTS idx_routing_tenant ON routing_rules (tenant_id, node_id, priority);
CREATE INDEX IF NOT EXISTS idx_outproxies_tenant ON outbound_proxies (tenant_id, enable);
