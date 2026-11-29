-- Control-plane tables added for the remaining compatibility surface:
-- hardware ids, WireGuard devices, client IP snapshots, reality watchers.

CREATE TABLE IF NOT EXISTS client_hwids (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  tenant_id INTEGER NOT NULL REFERENCES tenants(id),
  email TEXT NOT NULL,
  hwid TEXT NOT NULL,
  blocked INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL DEFAULT 0,
  UNIQUE (tenant_id, email, hwid)
);

CREATE TABLE IF NOT EXISTS wireguard_devices (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  tenant_id INTEGER NOT NULL REFERENCES tenants(id),
  email TEXT NOT NULL,
  public_key TEXT NOT NULL DEFAULT '',
  address TEXT NOT NULL DEFAULT '',
  inbound_id INTEGER NOT NULL DEFAULT 0,
  last_handshake INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL DEFAULT 0,
  UNIQUE (tenant_id, email, public_key)
);

CREATE TABLE IF NOT EXISTS client_ips (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  tenant_id INTEGER NOT NULL REFERENCES tenants(id),
  email TEXT NOT NULL,
  ip TEXT NOT NULL,
  last_seen INTEGER NOT NULL DEFAULT 0,
  UNIQUE (tenant_id, email, ip)
);

CREATE TABLE IF NOT EXISTS reality_watchers (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  tenant_id INTEGER NOT NULL REFERENCES tenants(id),
  inbound_id INTEGER NOT NULL,
  target TEXT NOT NULL DEFAULT '',
  enabled INTEGER NOT NULL DEFAULT 0,
  status TEXT NOT NULL DEFAULT 'unknown',
  last_check INTEGER NOT NULL DEFAULT 0,
  UNIQUE (tenant_id, inbound_id)
);

CREATE TABLE IF NOT EXISTS sub_balancers (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  tenant_id INTEGER NOT NULL REFERENCES tenants(id),
  tag TEXT NOT NULL,
  strategy TEXT NOT NULL DEFAULT 'roundRobin',
  targets TEXT NOT NULL DEFAULT '[]',
  UNIQUE (tenant_id, tag)
);

CREATE INDEX IF NOT EXISTS idx_hwids ON client_hwids (tenant_id, email);
CREATE INDEX IF NOT EXISTS idx_wgdevices ON wireguard_devices (tenant_id, email);
CREATE INDEX IF NOT EXISTS idx_client_ips ON client_ips (tenant_id, email);
