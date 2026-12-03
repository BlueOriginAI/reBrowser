import { bytesToHex } from "./ticket.js";

const RE_MAC_HOME = /\/Users\/[^/\s"']+/g;
const RE_LINUX_HOME = /\/home\/[^/\s"']+/g;
const RE_WIN_HOME = /[A-Za-z]:\\Users\\[^\\\s"']+/g;
const RE_EMAIL = /[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}/g;
const RE_SECRET_TOKEN = /\b(sk-[A-Za-z0-9_-]{12,}|ghp_[A-Za-z0-9]{16,}|github_pat_[A-Za-z0-9_]{16,}|rk_live_[A-Za-z0-9]{10,}|pk_live_[A-Za-z0-9]{10,}|Bearer\s+[A-Za-z0-9._-]{16,})\b/gi;
const RE_PRIVATE_KEY = /-----BEGIN [A-Z ]*PRIVATE KEY-----/;
const RE_IPV4 = /^\d{1,3}(\.\d{1,3}){3}$/;
const INTERNAL_SUFFIXES = [".local", ".internal", ".lan", ".corp", ".home", ".test"];
const MAX_CONTRIBUTE_BYTES = 512 * 1024;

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

export function sanitizeText(raw) {
  const input = typeof raw === "string" ? raw : "";
  if (RE_PRIVATE_KEY.test(input)) {
    return { ok: false, text: "" };
  }
  const out = input
    .replace(RE_MAC_HOME, "<LOCAL_USER_HOME>")
    .replace(RE_LINUX_HOME, "<LOCAL_USER_HOME>")
    .replace(RE_WIN_HOME, "<LOCAL_USER_HOME>")
    .replace(RE_EMAIL, "<EMAIL>")
    .replace(RE_SECRET_TOKEN, "<REDACTED>");
  return { ok: true, text: out };
}

export function isPublicSite(site) {
  if (typeof site !== "string") return false;
  const host = site.trim().toLowerCase();
  if (!host || host === "localhost" || host.includes(":")) return false;
  if (RE_IPV4.test(host)) {
    const parts = host.split(".").map((p) => Number.parseInt(p, 10));
    if (parts.every((n) => Number.isInteger(n) && n >= 0 && n <= 255)) {
      return false;
    }
  }
  for (const suffix of INTERNAL_SUFFIXES) {
    if (host.endsWith(suffix)) return false;
  }
  return host.includes(".");
}

export async function mergeCandidate(catalog, req, nowMs = Date.now()) {
  if (!req || typeof req !== "object") return { accepted: false };
  const cleanRuns = typeof req.cleanRuns === "number" ? Math.trunc(req.cleanRuns) : 0;
  const tokensSaved = typeof req.tokensSaved === "number" ? Math.trunc(req.tokensSaved) : 0;
  const name = typeof req.name === "string" ? req.name : "";
  const site = typeof req.site === "string" ? req.site : "";

  if (cleanRuns < 2 || !isPublicSite(site) || name.trim() === "") {
    return { accepted: false };
  }
  const bodyRes = sanitizeText(req.body);
  if (!bodyRes.ok || bodyRes.text.trim() === "") {
    return { accepted: false };
  }
  const descRes = sanitizeText(req.description ?? "");
  if (!descRes.ok) {
    return { accepted: false };
  }
  const helpers = [];
  if (Array.isArray(req.helpers)) {
    for (const h of req.helpers) {
      if (!h || typeof h !== "object" || !isPublicSite(h.host)) continue;
      const mdRes = sanitizeText(h.markdown ?? "");
      if (!mdRes.ok) {
        return { accepted: false };
      }
      helpers.push({
        host: String(h.host),
        name: typeof h.name === "string" ? h.name : "",
        markdown: mdRes.text,
      });
    }
  }

  const digest = new Uint8Array(
    await crypto.subtle.digest(
      "SHA-256",
      encoder.encode(`${site.toLowerCase()}::${name.toLowerCase()}::${bodyRes.text}`),
    ),
  );
  const fp = `sha256:${bytesToHex(digest)}`;

  const items = Array.isArray(catalog.items) ? catalog.items : [];
  for (const item of items) {
    if (item.fingerprint === fp) {
      item.contributorCount = (item.contributorCount || 0) + 1;
      item.totalCleanRuns = (item.totalCleanRuns || 0) + cleanRuns;
      if (tokensSaved > 0) {
        item.avgTokensSaved = Math.trunc(((item.avgTokensSaved || 0) + tokensSaved) / 2);
      }
      item.updatedAt = nowMs;
      catalog.updatedAt = nowMs;
      return { accepted: true, entry: item };
    }
  }

  const entry = {
    fingerprint: fp,
    name,
    description: descRes.text,
    site: site.toLowerCase(),
    body: bodyRes.text,
    helpers,
    contributorCount: 1,
    totalCleanRuns: cleanRuns,
    avgTokensSaved: tokensSaved,
    updatedAt: nowMs,
  };
  items.push(entry);
  catalog.items = items;
  catalog.updatedAt = nowMs;
  return { accepted: true, entry };
}

export class SkillCatalog {
  constructor(state) {
    this.state = state;
    this.catalogCache = null;
  }

  async loadCatalog() {
    if (this.catalogCache) return this.catalogCache;
    const saved = await this.state.storage.get("catalog");
    if (saved && typeof saved === "object" && Array.isArray(saved.items)) {
      this.catalogCache = {
        version: saved.version || 1,
        updatedAt: saved.updatedAt || 0,
        items: saved.items,
      };
    } else {
      this.catalogCache = { version: 1, updatedAt: 0, items: [] };
    }
    return this.catalogCache;
  }

  async saveCatalog(catalog) {
    this.catalogCache = catalog;
    await this.state.storage.put("catalog", catalog);
  }

  async fetch(request) {
    const url = new URL(request.url);

    if (url.pathname === "/candidates") {
      if (request.method !== "GET") {
        return new Response("method not allowed", { status: 405 });
      }
      const catalog = await this.loadCatalog();
      return json(catalog, 200);
    }

    if (url.pathname === "/contribute") {
      if (request.method !== "POST") {
        return new Response("method not allowed", { status: 405 });
      }
      const rawText = await request.text();
      if (encoder.encode(rawText).length > MAX_CONTRIBUTE_BYTES) {
        return new Response("invalid payload", { status: 400 });
      }
      let req;
      try {
        req = JSON.parse(rawText);
      } catch {
        return new Response("invalid payload", { status: 400 });
      }
      const catalog = await this.loadCatalog();
      const result = await mergeCandidate(catalog, req, Date.now());
      if (!result.accepted) {
        return new Response("contribution rejected by quality or privacy gate", { status: 422 });
      }
      await this.saveCatalog(catalog);
      return json(result.entry, 202);
    }

    if (url.pathname === "/seed") {
      if (request.method !== "POST") {
        return new Response("method not allowed", { status: 405 });
      }
      let incoming;
      try {
        incoming = await request.json();
      } catch {
        return new Response("invalid payload", { status: 400 });
      }
      if (!incoming || !Array.isArray(incoming.items)) {
        return new Response("invalid catalog", { status: 400 });
      }
      const catalog = await this.loadCatalog();
      const byFp = new Map(catalog.items.map((item) => [item.fingerprint, item]));
      let added = 0;
      for (const item of incoming.items) {
        if (!item || typeof item.fingerprint !== "string" || !item.fingerprint) continue;
        if (!byFp.has(item.fingerprint)) {
          catalog.items.push(item);
          byFp.set(item.fingerprint, item);
          added++;
        }
      }
      if (typeof incoming.updatedAt === "number" && incoming.updatedAt > catalog.updatedAt) {
        catalog.updatedAt = incoming.updatedAt;
      }
      await this.saveCatalog(catalog);
      return json({ ok: true, added, total: catalog.items.length }, 200);
    }

    return new Response("not found", { status: 404 });
  }
}
