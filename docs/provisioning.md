# Provisioning and routing

Two features that only matter together: a node that exists, and where its
traffic leaves.

## Providers

A provider turns budget into a machine. The panel needs four verbs, so a new
provider is one small struct (`crates/core/src/providers/`):

```rust
async fn create(creds, template, name) -> Instance
async fn start(creds, id)
async fn stop(creds, id)      // must release the bill
async fn destroy(creds, id)
async fn instance(creds, id) -> Instance
```

`instabox` is the first adapter. It follows the published API:

| Concern | Detail |
|---|---|
| Base URL | `https://api.instabox.sh` |
| Auth | `X-API-Key: ibk_...` |
| Lifecycle writes | require `Idempotency-Key` |
| Deletes | require `X-Confirm-Delete` (id or exact name) or `409` |
| Errors | branch on `error.code`, honour `retryable` |

Idempotency keys are derived from the operation and name, so a retried create
cannot bill twice.

### Why microVMs matter here

InstaBox machines are Firecracker microVMs with **outbound egress** and a
private address, not a public listener. That is exactly what an egress node
needs for "route this traffic out a residential line", and it is why routing
targets `direct`/`interface` rather than expecting an inbound port. A provider
that only offers inbound public IPs would need a different node role.

Credentials come from the environment per provider
(`INSTABOX_API_KEY`, `INSTABOX_BASE_URL`, `INSTABOX_WORKSPACE`) and are never
stored in a node row, so they cannot leak through a node response.

## Dynamic nodes

A node is `static` (always available) or `dynamic` (spun up on demand). The
decision is a pure function:

```rust
decide(&Decision) -> (Action, Reason)
```

It returns `Stop` with a reason when any of these hold:

- no client seen for `idle_seconds` (floor 60s, so a bad config cannot thrash)
- running longer than `max_runtime_seconds`
- this month's `spent_cents` reached `monthly_budget_cents`
- the operator disabled the node

`reconcile` then trusts the **provider** over the stored row: a provision whose
machine is missing is recreated, one that is stopped but wanted is started.
Every transition records its reason, so a bill can be explained rather than
guessed at. The scheduler runs this every 60s on both targets.

A released microVM node is marked `offline`: it genuinely cannot carry traffic
any more, and pretending otherwise would route clients to a dead node.

## Routing

An outbound is where traffic may leave:

| kind | Xray mapping | typical use |
|---|---|---|
| `direct` | `freedom` | normal exit |
| `interface` | `freedom` + `sockopt.interface` | raw NIC, e.g. a residential uplink |
| `socks5` / `socks5h` | `socks` | upstream proxy |
| `http` / `https` | `http` | upstream proxy |
| `wireguard` | `wireguard` | tunnel |
| `blackhole` | `blackhole` | block |

A rule matches traffic and orders those egresses:

```json
{ "name": "all-egress", "matchKind": "all", "targets": ["res-line", "nic0"] }
```

Multiple targets generate a balancer:

```json
{
  "tag": "balancer-all-egress",
  "selector": ["res-line", "nic0"],
  "strategy": { "type": "leastPing" },
  "fallbackTag": "direct"
}
```

That `fallbackTag` is the failover: the first reachable target wins, and if
none is reachable traffic still leaves `direct` instead of being dropped.

`GET /panel/api/routing/preview/:nodeId` returns the whole fragment —
`outbounds`, `routing.rules`, `routing.balancers` — ready to merge into a
node's config.

### Safety properties

- An unknown outbound **kind** is rejected when the egress is created.
- An unknown outbound **name** in a rule is rejected when the rule is created,
  and again at config build time.
- Neither failure falls back to `direct`, because a rule that quietly sends
  proxied traffic out the local uplink is a leak, not a graceful degradation.
- Rules with a `nodeId` apply only to that node.

## API

| Method | Path | Purpose |
|---|---|---|
| GET | `providers` | providers this build can drive |
| GET/POST | `provisions` | list; attach a provision to a node |
| POST | `provisions/:nodeId/up` | create or start now |
| POST | `provisions/:nodeId/down` | release now |
| POST | `provisions/:nodeId/touch` | record activity |
| DELETE | `provisions/:nodeId` | destroy the machine |
| GET/POST | `outbounds` | egress definitions |
| DELETE | `outbounds/:id` | remove one |
| GET/POST | `routing` | rules |
| DELETE | `routing/:id` | remove one |
| GET | `routing/preview/:nodeId` | generated Xray config |

All are tenant-scoped and available as MCP tools (`node_up`, `node_down`,
`list_provisions`, `list_outbounds`, `routing_preview`).
