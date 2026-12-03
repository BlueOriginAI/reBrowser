import assert from "node:assert/strict";
import { describe, it } from "node:test";

import { SkillCatalog, isPublicSite, sanitizeText } from "./contribute.js";
import { BINARY_FILE_CHUNK_MARKER, BrowserAccountHub } from "./hub.js";
import { createWorker } from "./index.js";
import {
  ENTITLEMENT_ACTIVE,
  ENTITLEMENT_FREE,
  importKeysFromSeedHex,
  isProTicket,
  signTicket,
  verifyTicket,
} from "./ticket.js";

const TEST_SEED_HEX = "11".repeat(32);

class MockStorage {
  constructor() {
    this.map = new Map();
  }
  async get(k) {
    return this.map.get(k);
  }
  async put(k, v) {
    this.map.set(k, structuredClone(v));
  }
}

class MockSocket {
  constructor() {
    this.sent = [];
    this.listeners = new Map();
    this.closed = null;
    this.accepted = false;
  }
  accept() {
    this.accepted = true;
  }
  send(data) {
    this.sent.push(data);
  }
  close(code, reason) {
    this.closed = { code, reason };
    this.emit("close", { code, reason });
  }
  addEventListener(type, fn) {
    if (!this.listeners.has(type)) this.listeners.set(type, []);
    this.listeners.get(type).push(fn);
  }
  emit(type, event) {
    for (const fn of this.listeners.get(type) || []) {
      fn(event);
    }
  }
  lastJSON() {
    for (let i = this.sent.length - 1; i >= 0; i--) {
      if (typeof this.sent[i] === "string") return JSON.parse(this.sent[i]);
    }
    return null;
  }
}

function makeDoNamespace(Factory, envRef) {
  const instances = new Map();
  return {
    idFromName(name) {
      return name;
    },
    get(id) {
      if (!instances.has(id)) {
        instances.set(id, new Factory({ storage: new MockStorage() }, envRef()));
      }
      return instances.get(id);
    },
  };
}

describe("ticket signing and verification", () => {
  it("signs, verifies, enforces expiry and Pro status", async () => {
    const { privateKey, publicKey } = await importKeysFromSeedHex(TEST_SEED_HEX);
    const now = Date.now();
    const token = await signTicket(privateKey, {
      uid: "user-1",
      iid: "inst-a",
      ent: ENTITLEMENT_ACTIVE,
      vip_exp: now + 60_000,
      relay_url: "wss://control.rebrowser.remocode.cc/v1/tunnel",
      iat: now,
      exp: now + 60_000,
    });

    const ok = await verifyTicket(publicKey, token, now);
    assert.equal(ok.error, undefined);
    assert.equal(ok.ticket.uid, "user-1");
    assert.equal(isProTicket(ok.ticket, now), true);

    const expired = await verifyTicket(publicKey, token, now + 120_000);
    assert.equal(expired.error, "expired relay ticket");

    const tampered = `${token.slice(0, -1)}${token.endsWith("A") ? "B" : "A"}`;
    const badSig = await verifyTicket(publicKey, tampered, now);
    assert.equal(badSig.error, "invalid relay ticket signature");
  });
});

describe("BrowserAccountHub presence, Pro gating, binary forwarding, and shared host broker", () => {
  it("enforces Pro gating for MCP calls, forwards binary chunks, and brokers shared sessions", async () => {
    const sharedCalls = [];
    const env = {
      RELAY_ED25519_SEED_HEX: TEST_SEED_HEX,
      REBROWSER_SERVICE_SECRET: "shared-secret-123",
      SHARED_HOSTS: {
        async fetch(req) {
          const url = new URL(req.url);
          const body = await req.json();
          sharedCalls.push({ path: url.pathname, product: req.headers.get("x-connect-product"), body });
          if (url.pathname.endsWith("/attach")) {
            return Response.json({
              hostname: "rc-abc.connect.remocode.cc",
              group: "00112233445566778899aabbccddeeff",
              lease: "lease-1",
              grant: "sealed-grant",
            });
          }
          return Response.json({ released: true });
        },
      },
    };
    const hub = new BrowserAccountHub({ storage: new MockStorage() }, env);
    const now = Date.now();

    // Free account gating
    const freeA = new MockSocket();
    const freeB = new MockSocket();
    hub.attachDevice(freeA, { uid: "u-free", iid: "free-a", device_name: "Laptop", ent: ENTITLEMENT_FREE, exp: now + 60_000 });
    hub.attachDevice(freeB, { uid: "u-free", iid: "free-b", device_name: "HomeMac", ent: ENTITLEMENT_FREE, exp: now + 60_000 });
    assert.equal(freeA.lastJSON().type, "presence_snapshot");
    assert.equal(freeA.lastJSON().devices.length, 2);

    freeA.emit("message", {
      data: JSON.stringify({ type: "mcp_request", reqId: "req-1", dstIid: "free-b", toolName: "tabs" }),
    });
    await new Promise((r) => setTimeout(r, 0));
    assert.equal(freeA.lastJSON().errorCode, "ERR_PRO_REQUIRED");

    // Pro account forwarding + shared host attach/session/redeem/release
    const proHub = new BrowserAccountHub({ storage: new MockStorage() }, env);
    const proTicketA = { uid: "u-pro", iid: "pro-a", device_name: "MacBook", ent: ENTITLEMENT_ACTIVE, vip_exp: now + 60_000, exp: now + 60_000 };
    const proTicketB = { uid: "u-pro", iid: "pro-b", device_name: "MacStudio", ent: ENTITLEMENT_ACTIVE, vip_exp: now + 60_000, exp: now + 60_000 };
    const proA = new MockSocket();
    const proB = new MockSocket();
    proHub.attachDevice(proA, proTicketA);
    proHub.attachDevice(proB, proTicketB);

    proA.emit("message", {
      data: JSON.stringify({ type: "mcp_request", reqId: "req-2", dstIid: "pro-b", toolName: "screenshot" }),
    });
    await new Promise((r) => setTimeout(r, 0));
    assert.equal(proB.lastJSON().type, "mcp_request");
    assert.equal(proB.lastJSON().srcIid, "pro-a");

    // Binary file chunk from pro-b -> pro-a
    const dstBytes = new TextEncoder().encode("pro-a");
    const payload = new TextEncoder().encode("PNGDATA1234");
    const chunk = new Uint8Array(18 + dstBytes.length + payload.length);
    chunk[0] = BINARY_FILE_CHUNK_MARKER;
    chunk[17] = dstBytes.length;
    chunk.set(dstBytes, 18);
    chunk.set(payload, 18 + dstBytes.length);
    proB.emit("message", { data: chunk });
    assert.deepEqual(proA.sent.at(-1), chunk);

    // /v1/shared/attach on pro-b
    const attachResp = await proHub.handleShared(
      new Request("https://hub/shared/attach", {
        method: "POST",
        body: JSON.stringify({ port: 45123, claim: { publicKey: "pk" } }),
      }),
      "attach",
      proTicketB,
    );
    assert.equal(attachResp.status, 200);
    assert.equal(sharedCalls[0].product, "rebrowser");

    // /v1/shared/session from pro-a targeting pro-b
    const sessResp = await proHub.handleShared(
      new Request("https://hub/shared/session", {
        method: "POST",
        body: JSON.stringify({ target: "pro-b" }),
      }),
      "session",
      proTicketA,
    );
    assert.equal(sessResp.status, 200);
    const sess = await sessResp.json();
    assert.equal(sess.url, "wss://rc-abc.connect.remocode.cc/v1/mcp");
    assert.equal(sess.pass.length, 64);

    // /v1/shared/redeem on pro-b (single-use)
    const redeemResp = await proHub.handleShared(
      new Request("https://hub/shared/redeem", {
        method: "POST",
        body: JSON.stringify({ pass: sess.pass }),
      }),
      "redeem",
      proTicketB,
    );
    assert.equal(redeemResp.status, 200);
    assert.deepEqual(await redeemResp.json(), { source: "pro-a" });

    const replayResp = await proHub.handleShared(
      new Request("https://hub/shared/redeem", {
        method: "POST",
        body: JSON.stringify({ pass: sess.pass }),
      }),
      "redeem",
      proTicketB,
    );
    assert.equal(replayResp.status, 401);

    // /v1/shared/release on pro-b
    const releaseResp = await proHub.handleShared(
      new Request("https://hub/shared/release", {
        method: "POST",
        body: JSON.stringify({ group: "00112233445566778899aabbccddeeff", lease: "lease-1" }),
      }),
      "release",
      proTicketB,
    );
    assert.equal(releaseResp.status, 200);
  });
});

describe("SkillCatalog sanitization and Worker routing", () => {
  it("sanitizes private fields, rejects internal hosts, and persists merged skills", async () => {
    assert.equal(isPublicSite("127.0.0.1"), false);
    assert.equal(isPublicSite("mp.weixin.qq.com"), true);
    assert.equal(sanitizeText("-----BEGIN RSA PRIVATE KEY-----\nabc").ok, false);

    let env;
    const worker = createWorker();
    env = {
      RELAY_ED25519_SEED_HEX: TEST_SEED_HEX,
      RELAY_INTERNAL_SECRET: "internal-secret-xyz",
      RELAY_PUBLIC_WS_URL: "wss://control.rebrowser.remocode.cc/v1/tunnel",
      ACCOUNT_CONTROL: {
        async fetch(req) {
          const u = new URL(req.url);
          if (u.pathname.endsWith("/me")) {
            return Response.json({ accountId: "acct-42", email: "dev@example.com" });
          }
          return Response.json({ vip: "active", vipExpiresAt: Date.now() + 3600_000 });
        },
      },
      ACCOUNT_HUB: makeDoNamespace(BrowserAccountHub, () => env),
      SKILL_CATALOG: makeDoNamespace(SkillCatalog, () => env),
    };

    const health = await worker.fetch(new Request("https://control.rebrowser.remocode.cc/healthz"), env);
    assert.equal(health.status, 200);
    assert.deepEqual(await health.json(), { status: "ok", service: "rebrowser-control" });

    // Issue ticket via ACCOUNT_CONTROL binding
    const ticketResp = await worker.fetch(
      new Request("https://reroute.remocode.cc/v1/rebrowser/ticket", {
        method: "POST",
        headers: { Authorization: "Bearer user-desktop-token", "Content-Type": "application/json" },
        body: JSON.stringify({ installationId: "iid-1", deviceName: "Mac", os: "macos", appVersion: "1.0.0" }),
      }),
      env,
    );
    assert.equal(ticketResp.status, 200);
    const issued = await ticketResp.json();
    assert.equal(issued.relayUrl, "wss://control.rebrowser.remocode.cc/v1/tunnel");
    const { publicKey } = await importKeysFromSeedHex(TEST_SEED_HEX);
    const verified = await verifyTicket(publicKey, issued.ticket, Date.now());
    assert.equal(verified.ticket.uid, "acct-42");
    assert.equal(verified.ticket.ent, ENTITLEMENT_ACTIVE);

    // Reject internal host contribution
    const badSkill = await worker.fetch(
      new Request("https://reroute.remocode.cc/v1/rebrowser/skills/contribute", {
        method: "POST",
        body: JSON.stringify({ name: "local", site: "127.0.0.1", body: "x", cleanRuns: 3 }),
      }),
      env,
    );
    assert.equal(badSkill.status, 422);

    // Accept public contribution and sanitize
    const goodSkill = await worker.fetch(
      new Request("https://reroute.remocode.cc/v1/rebrowser/skills/contribute", {
        method: "POST",
        body: JSON.stringify({
          name: "neo-wechat-default-draft",
          description: "By alice@example.com",
          site: "mp.weixin.qq.com",
          body: "Open /Users/alice/Desktop/a.html with sk-secret1234567890",
          cleanRuns: 3,
          tokensSaved: 40000,
        }),
      }),
      env,
    );
    assert.equal(goodSkill.status, 202);
    const entry = await goodSkill.json();
    assert.equal(entry.body.includes("alice"), false);
    assert.equal(entry.body.includes("sk-secret"), false);

    const listResp = await worker.fetch(
      new Request("https://control.rebrowser.remocode.cc/v1/rebrowser/skills/candidates"),
      env,
    );
    assert.equal(listResp.status, 200);
    const catalog = await listResp.json();
    assert.equal(catalog.items.length, 1);
  });
});
