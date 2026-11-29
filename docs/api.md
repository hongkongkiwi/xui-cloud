# API contract

Compatibility target: 3x-ui `panel/api/*`. Envelope on every response:

```json
{ "success": true, "msg": "", "obj": { ... } }
```

`success: false` always carries a `msg`. Auth is either a panel session cookie
or `Authorization: Bearer <api-key>`.

## Auth

| Method | Path | Body | Result |
|---|---|---|---|
| POST | `panel/api/login` | `{username,password}` | session cookie + `{username}` |
| POST | `panel/api/logout` | — | clears cookie |
| GET | `panel/api/csrf-token` | — | `{token}` |

## Nodes

| Method | Path | Notes |
|---|---|---|
| GET | `panel/api/nodes/list` | credential replaced by `hasApiToken` |
| GET | `panel/api/nodes/get/:id` | |
| POST | `panel/api/nodes/add` | `apiToken` required unless `tlsVerifyMode=mtls` |
| POST | `panel/api/nodes/update/:id` | `apiToken` absent = keep |
| POST | `panel/api/nodes/del/:id` | |
| POST | `panel/api/nodes/setEnable/:id` | `{enable}` |
| POST | `panel/api/nodes/test` | `{id}` → probe |
| POST | `panel/api/nodes/probe/:id` | probe + persist heartbeat |
| POST | `panel/api/nodes/restartXray/:id` | |
| POST | `panel/api/nodes/restartPanel/:id` | |
| POST | `panel/api/nodes/inbounds` | remote inbound options |

## Inbounds

`list`, `list/slim`, `get/:id`, `add`, `update/:id`, `del/:id`,
`setEnable/:id`, `resetAllTraffics`, `:id/resetTraffic`, `import`,
`bulkDel`, `:id/fallbacks` (GET/POST), `:id/subSortIndex`,
`options`, `allLinks`, `amneziawgKernelReadiness`.

## Clients

`list`, `list/paged`, `get`, `get/:email`, `get/subId/:subId`,
`get/tgId/:tgId`, `add`, `update/:email`, `del/:email`, `del`,
`bulkCreate`, `bulkDel`, `bulkEnable`, `bulkDisable`, `bulkResetTraffic`,
`bulkAdjust`, `bulkAttach`, `bulkDetach`, `:email/attach`, `:email/detach`,
`resetTraffic/:email`, `resetAllTraffics`, `traffic/:email`,
`usageHistory/:email`, `onlines`, `lastOnline`, `ips/:email`,
`clearIps/:email`, `links/:email`, `subLinks/:subId`, `export`, `import`,
`delDepleted`, `delOrphans`, `renewalPreview`, `hwids/*`, `wireguardDevices/*`.

## Hosts, groups

`hosts/list`, `hosts/get/:groupId`, `hosts/add`, `hosts/update/:groupId`,
`hosts/del/:groupId`, `hosts/setEnable/:groupId`, `hosts/bulk/*`, `hosts/raw`,
`hosts/tags`, `hosts/reorder`, `hosts/byInbound/:inboundId`,
`groups`, `groups/create`, `groups/rename`, `groups/delete`,
`groups/:name/hosts`, `groups/:name/emails`, `groups/bulkAdd`,
`groups/bulkRemove`, `groups/resetTraffic`.

## Server & settings

`server/status`, `server/descendants`, `server/getConfigJson`,
`server/networkInterfaces`, `server/history/:metric/:bucket`,
`server/cpuHistory/:bucket`, `server/getXrayVersion`, `server/logs/:count`,
`server/xraylogs/:count`, `server/importDB`, `server/getDb`,
`server/restartXrayService`, `server/stopXrayService`,
`server/installXray/:version`, `server/updatePanel`,
`server/getPanelUpdateInfo`, `server/getUpdateStatus`,
`setting/all`, `setting/update`, `setting/updateUser`,
`setting/apiTokens`, `setting/apiTokens/create`,
`setting/apiTokens/delete/:id`, `setting/apiTokens/setEnabled/:id`,
`setting/restartPanel`, `setting/factoryDefaults`,
`setting/getDefaultJsonConfig`, `setting/testSmtp`, `setting/testTgBot`.

## Subscriptions (panel-only, compatible additions)

`panel/api/sub/:subId` resolves a client subscription to share links, as
3x-ui does.

Beyond compatibility, this panel adds first-class tenancy and billing. These
paths do not exist in 3x-ui and are additive:

| Method | Path | Notes |
|---|---|---|
| GET | `panel/api/tenants` | tenants visible to the caller |
| POST | `panel/api/tenants` | create a tenant (hostel/operator) |
| GET | `panel/api/plans` | billable plans |
| GET | `panel/api/subscriptions` | current subscription per tenant |
| POST | `panel/api/subscriptions` | subscribe a tenant to a plan |
| GET | `panel/api/invoices` | invoice list |
| POST | `panel/api/invoices/:id/pay` | manual/provider settle |
| GET | `panel/api/usage` | metered traffic/quota for a period |
| GET | `panel/api/apikeys` | list keys (prefix only) |
| POST | `panel/api/apikeys` | mint a key |
| DELETE | `panel/api/apikeys/:id` | revoke |

## MCP

`crates/mcp` speaks MCP over stdio and HTTP. Tools mirror the read/write
endpoints above and carry the same tenant scope as the key that authenticates
them.
