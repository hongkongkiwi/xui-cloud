# Interop with PandaCode — what to adopt

Survey of `/Users/andy/Development/hongkongkiwi/pandacode` (Tauri 2 + Rust +
SQLite desktop app), read against what this panel already has. Recorded so the
recommendations are traceable to files, not impressions.

## The uncomfortable headline

**PandaCode already has 22 provider adapters, and its InstaBox one is better
than ours was.** Comparing the two found four defects in ours that would have
failed against the live API (see `fix(providers)`); its adapter had all four
right. That is the most valuable thing this survey produced.

Its provider seam is `src-tauri/src/cloud/sandbox.rs:35` — a `Sandbox` trait
with `info / list / create / power / exec / keep_alive / spawn / upload /
download`, plus `Info { persistent, max_unattended_minutes }`. Ours is
`crates/core/src/providers/mod.rs` with `create / start / stop / destroy /
instance`. The two are close, and `persistent` is the flag that decides whether
a machine is re-created between runs — which is exactly our static/dynamic
distinction.

## Worth adopting, in order of value

### 1. More adapters, copied from a working implementation

Rather than guessing at APIs, the verified contracts to port are:

- **Cheap ephemeral machines** (`persistent: false`, best fit for a *dynamic*
  egress node): `runpod.rs`, `modal.rs`, `vercel_sandbox.rs`, `railway_sandbox.rs`.
- **Persistent VPS with real egress**: `digitalocean.rs`, `vultr.rs`,
  `hetzner.rs` — these are the good candidates for a residential-line exit,
  because they give a public interface we can bind `freedom` to.
- **Daytona** (`daytona.rs`) — REST, persistent, has a screen.
- **E2B** (`e2b.rs`) — REST, persistent.

Each file documents its base URL, secret name and the exact endpoints, so a port
is mechanical rather than speculative.

### 2. `keep_alive` semantics

`cloud/sandbox.rs:50` and `instabox.rs:224` show the pattern: extend an
activity lease, capped by `info().max_unattended_minutes`, called at run start
and with a *short* value after a run ends so idle machines stop. Ours has
`idle_seconds` on a provision but no lease extension — a node mid-transfer
would be released at the wrong moment. Port the lease.

### 3. Secret scrubbing on provider errors

`cloud/http.rs:42` `error_message` strips token-like words from 401/403 bodies.
Our `call()` puts the provider's message into `ApiError` verbatim. Worth
copying before a key leaks through an error string into a log or a UI.

### 4. Shell-quoted file transfer over `exec`

`cloud/sandbox.rs:57` `upload`/`download` are chunked (44 KiB), base64,
`umask 077` when private, and `download` is a `tail -c +N | head -c M | base64`
range read. Ours has no file transfer at all. If a node needs to receive a
config, this is the pattern that already works across 22 providers.

## Explicitly not worth adopting

- **The Connect relay** (`relay/`, Cloudflare Worker + Durable Object, E2E
  XChaCha20-Poly1305 frames, GitHub device-flow auth, grants `view < control <
  full`). It solves *one user reaching their own machines from a phone*. Our
  problem is *many tenants reaching shared nodes*. Different threat model; do
  not port.
- **`architect` / agent teams** (~4,000 lines). Solves parallel coding agents.
- **The local web server** (`web_server.rs`, port 47322) is a good pattern
  (bearer + `#token` fragment, `POST /api/invoke`, WS `/api/events`) but we
  already have a tenant-scoped HTTP API; nothing to gain.
- **Usage/plan reading** (`agent-usage.ts`, `account_pool.rs`) reads a *user's
  own* Claude/Codex subscription limits. Not our billing.

## Gaps this survey did not close

- PandaCode has **no resize API** anywhere (`grep resize` finds only UI code):
  size is fixed at create. Our `Patch /machines/{id}` for InstaBox *can* resize
  a stopped machine, so we are ahead there — but the provision model has no
  fields for it yet.
- `agentcore` and `railway` are `ready() == false`: no command API, so they
  cannot host anything. Do not add them.
