-- Outbound subscriptions: remote proxy list sources a tenant can refresh.

CREATE TABLE IF NOT EXISTS outbound_subs (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  tenant_id INTEGER NOT NULL REFERENCES tenants(id),
  name TEXT NOT NULL,
  url TEXT NOT NULL DEFAULT '',
  enabled INTEGER NOT NULL DEFAULT 1,
  update_interval INTEGER NOT NULL DEFAULT 0,
  last_fetch INTEGER NOT NULL DEFAULT 0,
  last_error TEXT NOT NULL DEFAULT '',
  outbounds TEXT NOT NULL DEFAULT '[]',
  UNIQUE (tenant_id, name)
);

CREATE TABLE IF NOT EXISTS client_external_links (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  tenant_id INTEGER NOT NULL REFERENCES tenants(id),
  email TEXT NOT NULL,
  remark TEXT NOT NULL DEFAULT '',
  url TEXT NOT NULL,
  UNIQUE (tenant_id, email, url)
);
