# reBrowser Control Plane (`rebrowser-control`)

Edge control plane for reBrowser cross-device presence, `SharedHost` (`remocode-connect`) route brokering, and sanitized community skill contributions.

## Endpoints

- `GET /healthz`, `GET /v1/rebrowser/healthz` — health probe
- `POST /v1/ticket`, `POST /v1/rebrowser/ticket`, `POST /account/api/desktop/reroute/ticket` — verifies desktop account token via `ACCOUNT_CONTROL` service binding and signs short-lived Ed25519 presence tickets
- `GET /v1/tunnel`, `GET /v1/rebrowser/tunnel` — per-account WebSocket presence room (`BrowserAccountHub` Durable Object)
- `POST /v1/shared/{identity,attach,release,session,redeem}` — brokers `remocode-connect` host routes via `SHARED_HOSTS` service binding and issues single-use 30s MCP session passes
- `POST /v1/skills/contribute`, `POST /v1/rebrowser/skills/contribute`, `GET /v1/skills/candidates`, `GET /v1/rebrowser/skills/candidates` — community skill candidate gate and storage (`SkillCatalog` Durable Object)

## Required Secrets

- `RELAY_ED25519_SEED_HEX`: 64-hex-char (32-byte) Ed25519 signing seed
- `RELAY_INTERNAL_SECRET`: shared secret for internal service calls and catalog seeding
- `REBROWSER_SERVICE_SECRET`: bearer secret authorized for `X-Connect-Product: rebrowser` against `SHARED_HOSTS`

## Local Tests & Deploy

```bash
node --test src/control.test.js
npx wrangler deploy
```
