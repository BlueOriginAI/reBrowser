import { SkillCatalog } from "./contribute.js";
import { BrowserAccountHub } from "./hub.js";
import {
  DEFAULT_TICKET_TTL_MS,
  ENTITLEMENT_ACTIVE,
  ENTITLEMENT_FREE,
  importKeysFromSeedHex,
  importPublicKeyFromHex,
  signTicket,
  verifyTicket,
} from "./ticket.js";

export { BrowserAccountHub, SkillCatalog };

const MAX_TICKET_REQ_BYTES = 16 * 1024;
const encoder = new TextEncoder();

function json(value, status = 200) {
  return new Response(JSON.stringify(value), {
    status,
    headers: {
      "content-type": "application/json; charset=utf-8",
      "cache-control": "no-store",
    },
  });
}

function constantTimeEqual(left, right) {
  if (typeof left !== "string" || typeof right !== "string" || left.length !== right.length) {
    return false;
  }
  let diff = 0;
  for (let i = 0; i < left.length; i++) {
    diff |= left.charCodeAt(i) ^ right.charCodeAt(i);
  }
  return diff === 0;
}

function originForTarget(targetUrl) {
  try {
    const parsed = new URL(targetUrl);
    return parsed.origin;
  } catch {
    return "https://account.remocode.cc";
  }
}

function firstNonEmpty(...values) {
  for (const value of values) {
    if (typeof value === "string" && value.trim()) {
      return value.trim();
    }
  }
  return "";
}

async function fetchAccountJSON(targetUrl, token, env, fetcher) {
  const headers = {
    Authorization: `Bearer ${token}`,
    Origin: originForTarget(targetUrl),
    Accept: "application/json",
  };
  let resp;
  if (env?.ACCOUNT_CONTROL && typeof env.ACCOUNT_CONTROL.fetch === "function") {
    resp = await env.ACCOUNT_CONTROL.fetch(
      new Request(targetUrl, { method: "GET", headers, redirect: "manual" }),
    );
  } else {
    resp = await fetcher(targetUrl, { method: "GET", headers, redirect: "manual" });
  }
  if (resp.status !== 200) {
    throw new Error(`upstream authentication rejected (${resp.status})`);
  }
  return resp.json();
}

async function authenticateAccount(request, env, fetcher) {
  const authHeader = (request.headers.get("authorization") || "").trim();
  if (!authHeader.startsWith("Bearer ")) {
    throw new Error("missing bearer token");
  }
  const token = authHeader.slice(7).trim();
  if (!token) {
    throw new Error("empty bearer token");
  }

  const internalSecret = (env?.RELAY_INTERNAL_SECRET || "").trim();
  if (internalSecret && constantTimeEqual(token, internalSecret)) {
    const uid = (request.headers.get("x-remocode-uid") || "").trim();
    if (!uid) {
      throw new Error("X-Remocode-Uid header required");
    }
    const rawEnt = (request.headers.get("x-remocode-entitlement") || "").trim();
    const entitlement = rawEnt === ENTITLEMENT_ACTIVE ? ENTITLEMENT_ACTIVE : ENTITLEMENT_FREE;
    const rawExp = (request.headers.get("x-remocode-vip-exp") || "").trim();
    const parsedExp = rawExp ? Number.parseInt(rawExp, 10) : 0;
    const vipExpiresAt = Number.isFinite(parsedExp) && parsedExp > 0 ? parsedExp : 0;
    return { uid, entitlement, vipExpiresAt };
  }

  const meUrl = (env?.REBROWSER_ACCOUNT_ME_URL || "https://account.remocode.cc/account/api/desktop/me").trim();
  const statusUrl = (env?.REBROWSER_ACCOUNT_VERIFY_URL || "https://account.remocode.cc/account/api/desktop/sync/status").trim();
  if (!meUrl && !statusUrl) {
    throw new Error("unauthorized");
  }

  let uid = "";
  let statusPayload = {};
  if (meUrl && meUrl !== statusUrl) {
    const mePayload = await fetchAccountJSON(meUrl, token, env, fetcher);
    uid = firstNonEmpty(
      mePayload?.accountId,
      mePayload?.uid,
      mePayload?.userId,
      mePayload?.account?.email,
      mePayload?.email,
    );
  }
  if (statusUrl) {
    statusPayload = await fetchAccountJSON(statusUrl, token, env, fetcher);
    if (!uid) {
      uid = firstNonEmpty(
        statusPayload?.accountId,
        statusPayload?.uid,
        statusPayload?.userId,
        statusPayload?.account?.email,
        statusPayload?.email,
      );
    }
  }
  if (!uid) {
    throw new Error("upstream response missing identity");
  }
  const entitlement =
    statusPayload?.vip === ENTITLEMENT_ACTIVE || statusPayload?.entitlement === ENTITLEMENT_ACTIVE
      ? ENTITLEMENT_ACTIVE
      : ENTITLEMENT_FREE;
  const vipExpiresAt =
    typeof statusPayload?.vipExpiresAt === "number" && statusPayload.vipExpiresAt > 0
      ? statusPayload.vipExpiresAt
      : 0;
  return { uid, entitlement, vipExpiresAt };
}

function extractBearerOrQueryTicket(request, url) {
  const fromQuery = url.searchParams.get("ticket");
  if (fromQuery) return fromQuery;
  const auth = request.headers.get("authorization") || "";
  if (auth.startsWith("Bearer ")) {
    return auth.slice(7);
  }
  return "";
}

async function resolveKeys(env) {
  if (env?.RELAY_ED25519_SEED_HEX) {
    return importKeysFromSeedHex(env.RELAY_ED25519_SEED_HEX);
  }
  if (env?.RELAY_ED25519_PUBLIC_KEY_HEX) {
    return {
      privateKey: null,
      publicKey: await importPublicKeyFromHex(env.RELAY_ED25519_PUBLIC_KEY_HEX),
    };
  }
  return { privateKey: null, publicKey: null };
}

export function createWorker(deps = {}) {
  const fetcher = deps.fetch || ((...args) => fetch(...args));

  return {
    async fetch(request, env) {
      const url = new URL(request.url);
      const path = url.pathname;

      if (path === "/healthz" || path === "/v1/rebrowser/healthz") {
        return json({ status: "ok", service: "rebrowser-control" }, 200);
      }

      if (
        path === "/account/api/desktop/reroute/ticket" ||
        path === "/v1/rebrowser/ticket" ||
        path === "/v1/ticket"
      ) {
        if (request.method !== "POST") {
          return new Response("method not allowed", { status: 405 });
        }
        const keys = await resolveKeys(env);
        if (!keys.privateKey) {
          return new Response("ticket signing key not configured", { status: 503 });
        }
        let claims;
        try {
          claims = await authenticateAccount(request, env, fetcher);
        } catch {
          return new Response("unauthorized", { status: 401 });
        }
        const rawText = await request.text();
        if (encoder.encode(rawText).length > MAX_TICKET_REQ_BYTES) {
          return new Response("invalid request body", { status: 400 });
        }
        let body;
        try {
          body = JSON.parse(rawText);
        } catch {
          return new Response("invalid request body", { status: 400 });
        }
        const installationId =
          typeof body?.installationId === "string" ? body.installationId.trim() : "";
        if (!installationId) {
          return new Response("installationId required", { status: 400 });
        }
        const nowMs = Date.now();
        const expMs = nowMs + DEFAULT_TICKET_TTL_MS;
        const ent =
          claims.entitlement === ENTITLEMENT_ACTIVE &&
          (claims.vipExpiresAt === 0 || claims.vipExpiresAt > nowMs)
            ? ENTITLEMENT_ACTIVE
            : ENTITLEMENT_FREE;
        const relayUrl = (
          env?.RELAY_PUBLIC_WS_URL || "wss://control.rebrowser.remocode.cc/v1/tunnel"
        ).trim();
        const ticket = await signTicket(keys.privateKey, {
          uid: claims.uid,
          iid: installationId,
          device_name: typeof body.deviceName === "string" ? body.deviceName : "",
          os: typeof body.os === "string" ? body.os : "",
          app_version: typeof body.appVersion === "string" ? body.appVersion : "",
          ent,
          vip_exp: claims.vipExpiresAt,
          relay_url: relayUrl,
          iat: nowMs,
          exp: expMs,
        });
        return json({ relayUrl, ticket, expiresAt: expMs }, 200);
      }

      if (path === "/v1/tunnel" || path === "/v1/rebrowser/tunnel") {
        const keys = await resolveKeys(env);
        if (!keys.publicKey) {
          return new Response("verification key not configured", { status: 503 });
        }
        const token = extractBearerOrQueryTicket(request, url);
        const verified = await verifyTicket(keys.publicKey, token, Date.now());
        if (verified.error) {
          return new Response("invalid relay ticket", { status: 401 });
        }
        const stub = env.ACCOUNT_HUB.get(env.ACCOUNT_HUB.idFromName(verified.ticket.uid));
        const headers = new Headers(request.headers);
        headers.set("x-rebrowser-ticket", JSON.stringify(verified.ticket));
        return stub.fetch(new Request("https://hub/tunnel", { method: request.method, headers }));
      }

      if (path.startsWith("/v1/shared/") || path.startsWith("/v1/rebrowser/shared/")) {
        if (request.method !== "POST") {
          return new Response("method", { status: 405 });
        }
        const keys = await resolveKeys(env);
        if (!keys.publicKey) {
          return new Response("verification key not configured", { status: 503 });
        }
        const auth = request.headers.get("authorization") || "";
        const raw = auth.startsWith("Bearer ") ? auth.slice(7) : "";
        const verified = await verifyTicket(keys.publicKey, raw, Date.now());
        if (verified.error) {
          return new Response("invalid presence credential", { status: 401 });
        }
        const op = path.startsWith("/v1/shared/")
          ? path.slice("/v1/shared/".length)
          : path.slice("/v1/rebrowser/shared/".length);
        const stub = env.ACCOUNT_HUB.get(env.ACCOUNT_HUB.idFromName(verified.ticket.uid));
        const headers = new Headers(request.headers);
        headers.set("x-rebrowser-ticket", JSON.stringify(verified.ticket));
        return stub.fetch(
          new Request(`https://hub/shared/${op}`, {
            method: "POST",
            headers,
            body: request.body,
            duplex: "half",
          }),
        );
      }

      if (
        path === "/account/api/desktop/skills/contribute" ||
        path === "/v1/rebrowser/skills/contribute" ||
        path === "/v1/skills/contribute"
      ) {
        const stub = env.SKILL_CATALOG.get(env.SKILL_CATALOG.idFromName("global"));
        return stub.fetch(
          new Request("https://catalog/contribute", {
            method: request.method,
            headers: request.headers,
            body: request.method === "POST" ? request.body : undefined,
            ...(request.method === "POST" ? { duplex: "half" } : {}),
          }),
        );
      }

      if (path === "/v1/rebrowser/skills/candidates" || path === "/v1/skills/candidates") {
        const stub = env.SKILL_CATALOG.get(env.SKILL_CATALOG.idFromName("global"));
        return stub.fetch(new Request("https://catalog/candidates", { method: request.method }));
      }

      if (path === "/v1/internal/skills/seed") {
        const internalSecret = (env?.RELAY_INTERNAL_SECRET || "").trim();
        const auth = (request.headers.get("authorization") || "").trim();
        if (!internalSecret || !constantTimeEqual(auth, `Bearer ${internalSecret}`)) {
          return new Response("unauthorized", { status: 401 });
        }
        const stub = env.SKILL_CATALOG.get(env.SKILL_CATALOG.idFromName("global"));
        return stub.fetch(
          new Request("https://catalog/seed", {
            method: request.method,
            headers: request.headers,
            body: request.body,
            duplex: "half",
          }),
        );
      }

      return new Response("not found", { status: 404 });
    },
  };
}

export default createWorker();
