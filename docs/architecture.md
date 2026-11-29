# Architecture

`xui-cloud` is a **multi-tenant control panel** for Xray/3x-ui nodes. It is a
clean-room Rust implementation that keeps the `/panel/api/*` wire contract
compatible so existing 3x-ui dashboards and integrations keep working.

It hosts no proxy node itself. It is the control plane: it stores tenants,
nodes, inbounds and clients, drives nodes over HTTP, and bills for access.

## Deployment targets

| Target | Binary / artifact | Store | Transport | Can manage local Xray |
|---|---|---|---|---|
| Docker | `xui-server` (Axum) | SQLite | `reqwest` | yes (`Local`) |
| Cloudflare Workers | `xui-worker` (wasm) | D1 | `fetch` | no — **always needs a node server** |

Both share `crates/core`: models, `Store`, `HttpTransport`, and every route
handler. Platform code is limited to implementing those traits.

## Why this maps cleanly onto 3x-ui

3x-ui already separates the panel from the node behind `runtime.Runtime`:

- `Local` — gRPC to a co-located Xray core
- `Remote` — HTTPS + `Authorization: Bearer` to another panel's `/panel/api/*`

A Workers deployment keeps only `Remote`, so it *necessarily* needs at least
one reachable node. A Docker deployment adds `Local` so a single box can also
serve traffic. This is a scope reduction, not a reimplementation of Xray.

## Layers

```
crates/core
  models      Tenant, Plan, Subscription, Invoice, Node, Inbound, Client, ...
  store       trait Store      (D1 | SQLite)
  transport   trait HttpTransport (fetch | reqwest)
  routes      Ctx + shared handlers (login, node probe, heartbeat, push)
  handlers    one module per API area (inbounds, clients, hosts, ...)
  billing     plan limits, quota checks, proration
  auth        signed sessions, password hashing, API keys

crates/worker    Cloudflare Workers: D1Store, FetchTransport, crons
crates/server    Axum + SQLiteStore + ReqwestTransport, Docker image
crates/mcp       MCP server exposing panel operations to AI agents
```

## Multi-tenancy

Every mutable row carries `tenant_id`. A request resolves to a tenant through
one of:

- a panel **session** (user → tenant membership)
- an **API key** (`xux_live_...`, hashed at rest, scoped)
- an **MCP token** (same key type, MCP scope)

Tenant resolution happens once per request; handlers never see rows from
another tenant. Nodes are tenant-scoped too, so one deployment can resell
capacity to several hostels without them seeing each other.

## Plans and billing

`plans` describe billable capacity: price, interval, traffic, client, inbound,
node and tenant limits. A `subscription` binds a tenant to a plan for a period;
`invoices` record charges; `usage_snapshots` record metered traffic per period
so overage and renewals are auditable.

Quota enforcement is a single call in core, `billing::check_quota`, so every
mutating handler shares one rule. Billing itself is provider-agnostic: a
`PaymentProvider` trait with Stripe as the first implementation and a manual
"mark paid" path for cash/bank-transfer hostels.

## MCP

`crates/mcp` exposes read and bounded write tools (`list_nodes`, `node_status`,
`restart_xray`, `list_inbounds`, `create_client`, `reset_client_traffic`,
`subscription_status`, `usage`) so an AI agent can operate the panel with the
same tenant scoping and audit trail as the web UI. The MCP server is a thin
client over the `/panel/api/*` compatibility API — it holds no state.

## API compatibility

The contract is documented in [`docs/api.md`](api.md). Compatibility is the
deliberate design constraint: a 3x-ui frontend should render against this
backend unchanged. Where 3x-ui's behavior is node-local (Xray core control,
AmneziaWG interfaces, MTProto sidecars), this panel proxies to a node or
reports the capability as unavailable rather than faking it.
