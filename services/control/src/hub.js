import {
  bytesToHex,
  importKeysFromSeedHex,
  importPublicKeyFromHex,
  isProTicket,
  verifyTicket,
} from "./ticket.js";

export const MAX_DEVICES_PER_ACCOUNT = 10;
export const BINARY_FILE_CHUNK_MARKER = 0x01;
const MAX_PASSES = 4096;
const PASS_TTL_MS = 30_000;
const MAX_SHARED_BODY_BYTES = 8192;

const encoder = new TextEncoder();
const decoder = new TextDecoder();

function json(value, status = 200) {
  return new Response(JSON.stringify(value), {
    status,
    headers: {
      "content-type": "application/json; charset=utf-8",
      "cache-control": "no-store",
    },
  });
}

function pickField(obj, lower, upper) {
  if (!obj || typeof obj !== "object") return undefined;
  return obj[lower] !== undefined ? obj[lower] : obj[upper];
}

async function sha256Hex(text) {
  const digest = new Uint8Array(await crypto.subtle.digest("SHA-256", encoder.encode(text)));
  return bytesToHex(digest);
}

export class BrowserAccountHub {
  constructor(state, env) {
    this.state = state;
    this.env = env;
    this.devices = new Map(); // iid -> { ws, ticket, allowIncoming, rttMs }
    this.routes = new Map(); // iid -> { hostname, group, lease }
    this.passes = new Map(); // sha256Hex(pass) -> { source, target, account, lease, expires }
    this.pubKeyPromise = null;
  }

  async getPublicKey() {
    if (this.pubKeyPromise) return this.pubKeyPromise;
    this.pubKeyPromise = (async () => {
      if (this.env?.RELAY_ED25519_SEED_HEX) {
        const { publicKey } = await importKeysFromSeedHex(this.env.RELAY_ED25519_SEED_HEX);
        return publicKey;
      }
      if (this.env?.RELAY_ED25519_PUBLIC_KEY_HEX) {
        return importPublicKeyFromHex(this.env.RELAY_ED25519_PUBLIC_KEY_HEX);
      }
      throw new Error("missing Ed25519 verification key");
    })();
    return this.pubKeyPromise;
  }

  snapshotDevices() {
    const out = [];
    for (const dev of this.devices.values()) {
      out.push({
        installationId: dev.ticket.iid,
        deviceName: dev.ticket.device_name || "",
        os: dev.ticket.os || "",
        appVersion: dev.ticket.app_version || "",
        online: true,
        allowIncoming: dev.allowIncoming,
        ...(dev.rttMs !== undefined && dev.rttMs !== null ? { rttMs: dev.rttMs } : {}),
      });
    }
    return out;
  }

  broadcastPresence() {
    const payload = JSON.stringify({
      type: "presence_snapshot",
      devices: this.snapshotDevices(),
    });
    for (const [iid, dev] of this.devices.entries()) {
      try {
        dev.ws.send(payload);
      } catch {
        this.devices.delete(iid);
      }
    }
  }

  sendJSON(dev, obj) {
    try {
      dev.ws.send(JSON.stringify(obj));
    } catch {
      // Ignore closed socket writes; close listener cleans up.
    }
  }

  allowed(iid, nowMs = Date.now()) {
    const dev = this.devices.get(iid);
    if (!dev) return false;
    return Boolean(dev.allowIncoming && dev.ticket.exp > nowMs && isProTicket(dev.ticket, nowMs));
  }

  async registryCall(op, input) {
    const secret = (this.env?.REBROWSER_SERVICE_SECRET || "").trim();
    if (!secret) {
      throw new Error("registry unavailable");
    }
    const headers = {
      "content-type": "application/json",
      authorization: `Bearer ${secret}`,
      "x-connect-product": "rebrowser",
    };
    const body = JSON.stringify(input);
    let resp;
    if (this.env?.SHARED_HOSTS && typeof this.env.SHARED_HOSTS.fetch === "function") {
      resp = await this.env.SHARED_HOSTS.fetch(
        new Request(`https://shared/v2/shared-hosts/${op}`, {
          method: "POST",
          headers,
          body,
        }),
      );
    } else {
      const base = (this.env?.SHARED_HOSTS_URL || "").trim().replace(/\/+$/, "");
      if (!base) {
        throw new Error("registry unavailable");
      }
      resp = await fetch(`${base}/${op}`, {
        method: "POST",
        headers,
        body,
        redirect: "manual",
      });
    }
    if (resp.status !== 200) {
      throw new Error(`registry rejected operation (${resp.status})`);
    }
    return resp.json();
  }

  async handleShared(request, op, ticket) {
    if (request.method !== "POST") {
      return new Response("method", { status: 405 });
    }
    const rawText = await request.text();
    if (encoder.encode(rawText).length > MAX_SHARED_BODY_BYTES) {
      return new Response("bad request", { status: 400 });
    }
    let body;
    try {
      body = JSON.parse(rawText);
    } catch {
      return new Response("bad request", { status: 400 });
    }
    const now = Date.now();
    if (op !== "release" && !isProTicket(ticket, now)) {
      return new Response("Pro access required", { status: 403 });
    }

    const port = pickField(body, "port", "Port");
    const claim = pickField(body, "claim", "Claim");
    const group = pickField(body, "group", "Group");
    const lease = pickField(body, "lease", "Lease");
    const target = pickField(body, "target", "Target");
    const pass = pickField(body, "pass", "Pass");

    switch (op) {
      case "identity":
        return json({ account: ticket.uid });

      case "attach":
      case "release": {
        if (op === "attach" && !this.allowed(ticket.iid, now)) {
          return new Response("sharing disabled", { status: 403 });
        }
        const relayEligible =
          op === "attach" &&
          ticket.ent === "active" &&
          (!ticket.vip_exp || ticket.vip_exp > now);
        let out;
        try {
          out = await this.registryCall(op, {
            account: ticket.uid,
            instance: ticket.iid,
            ...(port !== undefined ? { port } : {}),
            ...(claim !== undefined ? { claim } : {}),
            ...(group !== undefined ? { group } : {}),
            ...(lease !== undefined ? { lease } : {}),
            ...(relayEligible ? { relayEligible: true } : {}),
          });
        } catch {
          return new Response("route unavailable", { status: 503 });
        }
        if (op === "attach") {
          this.routes.set(ticket.iid, {
            hostname: typeof out.hostname === "string" ? out.hostname : "",
            fallbackHostname: typeof out.relayHostname === "string" ? out.relayHostname : "",
            group: typeof out.group === "string" ? out.group : "",
            lease: typeof out.lease === "string" ? out.lease : "",
          });
        } else if (this.routes.get(ticket.iid)?.lease === lease) {
          this.routes.delete(ticket.iid);
        }
        return json(out);
      }

      case "session": {
        if (!target || target === ticket.iid || !this.allowed(target, now)) {
          return new Response("target unavailable", { status: 403 });
        }
        const dst = this.routes.get(target);
        if (!dst) {
          return new Response("target offline", { status: 409 });
        }
        for (const [k, v] of this.passes.entries()) {
          if (v.expires <= now) {
            this.passes.delete(k);
          }
        }
        if (this.passes.size >= MAX_PASSES) {
          return new Response("busy", { status: 429 });
        }
        const randomBytes = new Uint8Array(32);
        crypto.getRandomValues(randomBytes);
        const token = bytesToHex(randomBytes);
        const hashKey = await sha256Hex(token);
        this.passes.set(hashKey, {
          source: ticket.iid,
          target,
          account: ticket.uid,
          lease: dst.lease,
          expires: Math.min(now + PASS_TTL_MS, ticket.exp),
        });
        return json({
          url: `wss://${dst.hostname}/v1/mcp`,
          ...(dst.fallbackHostname ? { fallbackUrl: `wss://${dst.fallbackHostname}/v1/mcp` } : {}),
          pass: token,
        });
      }

      case "redeem": {
        if (!this.allowed(ticket.iid, now)) {
          return new Response("sharing disabled", { status: 403 });
        }
        if (typeof pass !== "string" || !pass) {
          return new Response("invalid session", { status: 401 });
        }
        const hashKey = await sha256Hex(pass);
        const p = this.passes.get(hashKey);
        const curRoute = this.routes.get(ticket.iid);
        if (
          !p ||
          p.expires <= now ||
          p.target !== ticket.iid ||
          p.account !== ticket.uid ||
          !curRoute ||
          curRoute.lease !== p.lease
        ) {
          return new Response("invalid session", { status: 401 });
        }
        this.passes.delete(hashKey);
        return json({ source: p.source });
      }

      default:
        return new Response("not found", { status: 404 });
    }
  }

  forwardBinaryChunk(payload) {
    const bytes = payload instanceof Uint8Array ? payload : new Uint8Array(payload);
    if (bytes.length < 19 || bytes[0] !== BINARY_FILE_CHUNK_MARKER) {
      return;
    }
    const dstLen = bytes[17];
    if (dstLen === 0 || bytes.length < 18 + dstLen) {
      return;
    }
    const dstIid = decoder.decode(bytes.subarray(18, 18 + dstLen));
    const target = this.devices.get(dstIid);
    if (!target) return;
    try {
      target.ws.send(bytes);
    } catch {
      // Ignore closed socket writes.
    }
  }

  async handleControlFrame(sender, frame) {
    const nowMs = Date.now();
    switch (frame.type) {
      case "hello":
      case "set_preferences": {
        if (typeof frame.allowIncoming === "boolean") {
          sender.allowIncoming = frame.allowIncoming;
        }
        if (typeof frame.rttMs === "number") {
          sender.rttMs = frame.rttMs;
        }
        this.broadcastPresence();
        break;
      }

      case "update_ticket": {
        if (typeof frame.ticket !== "string") return;
        let pubKey;
        try {
          pubKey = await this.getPublicKey();
        } catch {
          return;
        }
        const verified = await verifyTicket(pubKey, frame.ticket, nowMs);
        if (verified.error) return;
        const next = verified.ticket;
        if (next.uid !== sender.ticket.uid || next.iid !== sender.ticket.iid) return;
        sender.ticket = next;
        this.broadcastPresence();
        break;
      }

      case "ping": {
        this.sendJSON(sender, {
          type: "pong",
          ...(frame.timestampMs ? { timestampMs: frame.timestampMs } : {}),
        });
        break;
      }

      case "mcp_request": {
        if (!isProTicket(sender.ticket, nowMs)) {
          this.sendJSON(sender, {
            type: "mcp_response",
            reqId: frame.reqId,
            srcIid: frame.dstIid,
            dstIid: sender.ticket.iid,
            isError: true,
            errorCode: "ERR_PRO_REQUIRED",
            errorMessage: "Upgrade to reBrowser Pro to reroute MCP calls across devices.",
          });
          return;
        }
        const target = this.devices.get(frame.dstIid);
        if (!target) {
          this.sendJSON(sender, {
            type: "mcp_response",
            reqId: frame.reqId,
            srcIid: frame.dstIid,
            dstIid: sender.ticket.iid,
            isError: true,
            errorCode: "ERR_DEVICE_OFFLINE",
            errorMessage: "Target device is currently offline.",
          });
          return;
        }
        if (!target.allowIncoming) {
          this.sendJSON(sender, {
            type: "mcp_response",
            reqId: frame.reqId,
            srcIid: frame.dstIid,
            dstIid: sender.ticket.iid,
            isError: true,
            errorCode: "ERR_INCOMING_DISABLED",
            errorMessage: "Target device has disabled incoming remote reroute.",
          });
          return;
        }
        this.sendJSON(target, { ...frame, srcIid: sender.ticket.iid });
        break;
      }

      case "mcp_cancel":
      case "mcp_response": {
        const target = this.devices.get(frame.dstIid);
        if (!target) return;
        this.sendJSON(target, { ...frame, srcIid: sender.ticket.iid });
        break;
      }

      default:
        break;
    }
  }

  attachDevice(ws, ticket) {
    ws.accept();
    const existing = this.devices.get(ticket.iid);
    if (!existing && this.devices.size >= MAX_DEVICES_PER_ACCOUNT) {
      try {
        ws.close(1008, "account device limit reached");
      } catch {}
      return;
    }
    const dev = {
      ws,
      ticket,
      allowIncoming: true,
      rttMs: null,
    };
    this.devices.set(ticket.iid, dev);
    if (existing && existing.ws !== ws) {
      try {
        existing.ws.close(1000, "replaced by newer connection");
      } catch {}
    }

    this.broadcastPresence();

    ws.addEventListener("message", async (event) => {
      if (this.devices.get(ticket.iid) !== dev) return;
      if (typeof event.data === "string") {
        let frame;
        try {
          frame = JSON.parse(event.data);
        } catch {
          return;
        }
        if (frame && typeof frame === "object") {
          await this.handleControlFrame(dev, frame);
        }
      } else if (event.data instanceof ArrayBuffer || ArrayBuffer.isView(event.data)) {
        this.forwardBinaryChunk(event.data);
      }
    });

    const cleanup = () => {
      if (this.devices.get(ticket.iid) === dev) {
        this.devices.delete(ticket.iid);
        this.broadcastPresence();
      }
    };
    ws.addEventListener("close", cleanup);
    ws.addEventListener("error", cleanup);
  }

  async fetch(request) {
    const url = new URL(request.url);
    const ticketHeader = request.headers.get("x-rebrowser-ticket");
    if (!ticketHeader) {
      return new Response("unauthorized", { status: 401 });
    }
    let ticket;
    try {
      ticket = JSON.parse(ticketHeader);
    } catch {
      return new Response("unauthorized", { status: 401 });
    }

    if (url.pathname === "/tunnel") {
      if (request.headers.get("upgrade")?.toLowerCase() !== "websocket") {
        return new Response("websocket upgrade required", { status: 426 });
      }
      const pair = new WebSocketPair();
      const [clientSock, serverSock] = Object.values(pair);
      this.attachDevice(serverSock, ticket);
      return new Response(null, { status: 101, webSocket: clientSock });
    }

    if (url.pathname.startsWith("/shared/")) {
      const op = url.pathname.slice("/shared/".length);
      return this.handleShared(request, op, ticket);
    }

    return new Response("not found", { status: 404 });
  }
}
