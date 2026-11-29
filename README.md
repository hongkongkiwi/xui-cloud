# xui-cloud

Multi-tenant **control panel** for Xray / 3x-ui nodes, written in Rust, that
runs on **Cloudflare Workers** or as a **Docker container**.

It hosts no proxy node of its own. It is the control plane: it stores tenants,
plans, nodes, inbounds and clients, drives nodes over HTTP, meters usage and
bills for access. A Workers deployment *always* needs at least one node; a
Docker deployment can additionally manage a co-located Xray core.

> Clean-room implementation. The `/panel/api/*` wire contract is kept
> compatible with 3x-ui as an interoperability target; no 3x-ui source is
> included. Licensed Apache-2.0 — see `NOTICE`.

## Two targets, one behavior

| Target | Artifact | Store | Transport | Local Xray |
|---|---|---|---|---|
| Cloudflare Workers | `xui-worker` (wasm) | D1 | `fetch` | no — node required |
| Docker | `xui-server` (Axum) | SQLite | `reqwest` | optional |

Both share `crates/core`: models, the `Store`/`HttpTransport` traits and the
route handlers. A request goes through one `dispatch`, so the targets cannot
drift apart.

```
crates/core    models, traits, handlers, billing, security, auth
crates/worker  D1 store, fetch transport, crons
crates/server  SQLite store, reqwest transport, Axum edge, Dockerfile
crates/mcp     MCP server over the compatibility API
```

## What works today

- **Auth**: Argon2id passwords, HMAC-SHA256 session tokens, HttpOnly cookies,
  hashed API keys (prefix-only readback), tenant-scoped bearer auth.
- **Nodes**: CRUD, enable, probe, heartbeat (cron on Workers, on demand on the
  server), remote inbound options, restart Xray.
- **Inbounds**: list/get/add/import/partial update/delete, enable, traffic
  reset, pushed to the owning node.
- **Clients**: list/search/get/add/update/delete, attach/detach, traffic
  read/reset, online list; pushes scoped to the inbounds a client is on.
- **Tenancy & billing**: tenants, plans, subscriptions, invoices, usage
  snapshots, API keys. Subscribing invoices the first period immediately;
  plan limits are enforced on node, inbound, client and tenant creation.
- **MCP**: 10 tools over stdio JSON-RPC for agents, scoped by API key.

- **Hosts & groups**: host rules with tags and bulk ops; groups with rename,
  member management and group-wide traffic reset.
- **Settings**: read/write with credential redaction; API tokens; local-panel
  actions declined explicitly rather than faked.
- **Subscriptions**: `panel/api/sub/:subId` renders vless/trojan/shadowsocks
  links plus the base64 payload, resolving the public host rule and never
  advertising a loopback listen.
- **Provider provisioning**: nodes are backed by a provider (InstaBox first),
  so customers spin instances up and down through the panel. See
  [docs/provisioning.md](docs/provisioning.md).
- **Dynamic nodes**: a node marked dynamic is released when no client has been
  seen for its idle window, when it exceeds max runtime, or when it hits its
  monthly budget. Every decision records its reason.
- **Outbound routing**: per-node egress through socks5/http/wireguard, the raw
  NIC, or `direct`, ordered into ordered rules with balancer failover.

- **Everything else in the upstream route table**: hardware IDs, WireGuard
  devices, observed IPs, bulk operations, export/import, maintenance sweeps,
  reality watchers, sub balancers, outbound subscriptions, external links,
  key/UUID generators, OpenAPI, settings metadata and regex validation.

Node-local actions (Xray install, logs, geodata, WARP/PIA/Nord, outbound
tests, panel restart, DB import) are **proxied** to a node and return that
node's own answer. With no reachable node they return an explicit conflict
rather than a fabricated success.

Coverage is measured, not claimed: a sweep of all 202 upstream controller
routes against a running panel returns 0 "not found".

Not ported: the 3x-ui dashboard UI itself (the API it calls is complete).

## Quick start (Docker)

```bash
SESSION_SECRET=$(openssl rand -hex 32) docker compose up --build
```

Serve the API at `http://localhost:2053/panel/api/...`. Seed a tenant and user
with `cargo run -p xui-server --example hashpw -- '<password>'`.

## Quick start (Cloudflare)

```bash
wrangler d1 create xui-cloud          # put the id in wrangler.toml
wrangler d1 migrations apply xui-cloud
wrangler secret put SESSION_SECRET
wrangler deploy
```

## Development

```bash
cargo build -p xui-server                                   # native binary
cargo build -p xui-worker --target wasm32-unknown-unknown    # wasm module
cargo test --workspace                                       # native tests
```

Docs: [architecture](docs/architecture.md), [API contract](docs/api.md),
[security](docs/security.md).

## License

Apache-2.0. See `NOTICE` for the compatibility and GPL boundary.
