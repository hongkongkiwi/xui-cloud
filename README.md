# xui-cloud

Serverless **Rust control panel** for [3x-ui](https://github.com/MHSanaei/3x-ui) / Xray nodes, running on **Cloudflare Workers + D1**.

> This panel hosts **no proxy node of its own**. It is the *control plane* only: it stores node definitions, credentials, inbounds and client records, and drives remote 3x-ui nodes over their HTTP API (`/panel/api/*`).

## Why

3x-ui is a Go binary that must run on each node. The panel — the part you actually operate daily — is a stateless CRUD + polling layer over a database and a set of remote node APIs. That layer fits a Worker perfectly: no server to keep alive, no node to patch, global edge latency.

## Status

Early foundation. What exists today:

- `worker` + `d1` toolchain building to `wasm32-unknown-unknown`
- D1 schema mirroring the 3x-ui control-plane tables (`nodes`, `inbounds`, `client_traffics`, `hosts`, `settings`, `api_tokens`, `users`)
- Cookie-session auth + API tokens (`/api/auth/*`)
- Node CRUD and node probing (`/api/nodes/*`)
- Node RPC client replacing 3x-ui's `runtime.Remote`: HTTPS + `Authorization: Bearer`, `{"success","msg","obj"}` envelope
- Scheduled heartbeat across enabled nodes

Routes for inbounds, clients, hosts, groups, server stats, settings and subscriptions are stubbed and being ported.

## Design

3x-ui already models this seam as `runtime.Runtime`: a `Local` implementation (gRPC to a co-located Xray) and a `Remote` implementation (HTTP to a node). A panel-only port **deletes `Local` entirely** and keeps only the remote transport, so the port is a strict subset, not a reimplementation of Xray.

## Security

Argon2id password hashing, HMAC-SHA256 sessions, hashed API keys, strict
CSP/HSTS headers, body caps and rate limits. See [docs/security.md](docs/security.md);
`crates/core/tests/security.rs` proves the primitives.

## License

GPL-3.0. This is a derivative work of [MHSanaei/3x-ui](https://github.com/MHSanaei/3x-ui) (GPL-3.0); the Rust implementation is a port of its control panel behavior.
