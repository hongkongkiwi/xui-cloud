# Security

Threat model: a multi-tenant panel that stores **other people's proxy
credentials**. The worst-case outcomes are credential theft, cross-tenant
access, and abuse of the billing API. Every control below exists for one of
those. Tests for the primitives live in `crates/core/tests/security.rs`.

## Passwords

- **Argon2id** (`argon2` crate defaults, v19), per-password random salt,
  stored as a PHC string. Never SHA-256, never unsalted.
- `auth::password_policy` enforces ≥12 chars and ≥3 character classes.
- Verification is constant-time inside argon2.

## Sessions

- Token format `v1.<hex payload>.<hmac-sha256>`.
- Signed with **HMAC-SHA256** — not `SHA256(secret ‖ msg)`, which is
  length-extendable and is not a MAC.
- Signature check uses `subtle::ConstantTimeEq`; comparison never leaks a
  timing oracle.
- Explicit version prefix: an unknown version is rejected, never downgraded.
- `exp` verified server-side; TTL 8 hours.
- Cookies are `HttpOnly`, `Secure`, `SameSite=Lax`, `Path=/`.

## API keys and MCP tokens

- Minted from the platform CSPRNG; plaintext shown **once**.
- Stores only `sha256(key)`; lookups hash the presented value first, so a
  database dump yields no usable credential.
- Readback exposes the prefix only (`xux_live_` + 8 chars).
- Keys carry a `scope` (`api` | `mcp`) and `tenant_id`; revocation is a flag.

## Tenant isolation

- Every operational row carries `tenant_id`.
- Handlers resolve a tenant once per request (session or key) and never query
  across tenants. `Store` methods are tenant-scoped by argument, so a missing
  filter is a compile-visible parameter, not a silent default.

## Transport edge

Applied by the adapters so handlers cannot forget them
(`crates/core/src/security.rs`):

- CSP, HSTS, `nosniff`, `X-Frame-Options: DENY`, `Referrer-Policy`,
  COOP/CORP, Permissions-Policy, `Cache-Control: no-store`.
- Request body caps: 1 MiB default, 10 MiB only for import/restore routes.
- Token-bucket rate limits per key on login and mutations.

## Secrets hygiene

- `redact()` for anything logged.
- Secrets are never included in error messages; node API tokens are
  `skip_serializing` so they cannot leak through a response body.
- Missing `SESSION_SECRET` must be a startup failure, not a default value.

## Known gaps (honest list)

- No mTLS to nodes yet; `tlsVerifyMode=mtls` is stored but not enforced.
- Node certificates are pinned only by hash field; verification modes
  `pin` and `skip` are not yet implemented in the reqwest/fetch transports.
- No 2FA for panel users yet.
- Rate limiter is per-instance; on Workers it is per-isolate, so a globally
  coordinated limit needs KV or Durable Objects.
- No signed audit log for privileged actions yet.
