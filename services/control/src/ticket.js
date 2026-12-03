export const ENTITLEMENT_FREE = "free";
export const ENTITLEMENT_ACTIVE = "active";
export const DEFAULT_TICKET_TTL_MS = 60 * 60 * 1000;

// RFC 8410 DER prefix for an Ed25519 PKCS#8 private key (followed by 32-byte raw seed).
const ED25519_PKCS8_PREFIX = Uint8Array.from([
  0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06,
  0x03, 0x2b, 0x65, 0x70, 0x04, 0x22, 0x04, 0x20,
]);

const encoder = new TextEncoder();
const decoder = new TextDecoder();

export function bytesToBase64Url(bytes) {
  let binary = "";
  for (let i = 0; i < bytes.length; i++) {
    binary += String.fromCharCode(bytes[i]);
  }
  return btoa(binary).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/g, "");
}

export function base64UrlToBytes(input) {
  if (typeof input !== "string" || !/^[A-Za-z0-9_-]+$/.test(input)) {
    return null;
  }
  const padLen = (4 - (input.length % 4)) % 4;
  const padded = input.replace(/-/g, "+").replace(/_/g, "/") + "=".repeat(padLen);
  try {
    const binary = atob(padded);
    const out = new Uint8Array(binary.length);
    for (let i = 0; i < binary.length; i++) {
      out[i] = binary.charCodeAt(i);
    }
    return out;
  } catch {
    return null;
  }
}

export function hexToBytes(hex) {
  if (typeof hex !== "string") return null;
  const trimmed = hex.trim();
  if (trimmed.length === 0 || trimmed.length % 2 !== 0 || !/^[0-9a-fA-F]+$/.test(trimmed)) {
    return null;
  }
  const out = new Uint8Array(trimmed.length / 2);
  for (let i = 0; i < out.length; i++) {
    out[i] = Number.parseInt(trimmed.slice(i * 2, i * 2 + 2), 16);
  }
  return out;
}

export function bytesToHex(bytes) {
  let out = "";
  for (let i = 0; i < bytes.length; i++) {
    out += bytes[i].toString(16).padStart(2, "0");
  }
  return out;
}

export async function importKeysFromSeedHex(seedHex) {
  const seed = hexToBytes(seedHex);
  if (!seed || seed.length !== 32) {
    throw new Error("invalid RELAY_ED25519_SEED_HEX (expected 64 hex chars)");
  }
  const pkcs8 = new Uint8Array(ED25519_PKCS8_PREFIX.length + seed.length);
  pkcs8.set(ED25519_PKCS8_PREFIX, 0);
  pkcs8.set(seed, ED25519_PKCS8_PREFIX.length);
  const privateKey = await crypto.subtle.importKey("pkcs8", pkcs8, { name: "Ed25519" }, true, ["sign"]);
  const jwk = await crypto.subtle.exportKey("jwk", privateKey);
  const publicKey = await crypto.subtle.importKey(
    "jwk",
    { kty: "OKP", crv: "Ed25519", x: jwk.x },
    { name: "Ed25519" },
    false,
    ["verify"],
  );
  return { privateKey, publicKey };
}

export async function importPublicKeyFromHex(pubHex) {
  const raw = hexToBytes(pubHex);
  if (!raw || raw.length !== 32) {
    throw new Error("invalid RELAY_ED25519_PUBLIC_KEY_HEX (expected 64 hex chars)");
  }
  return crypto.subtle.importKey("raw", raw, { name: "Ed25519" }, false, ["verify"]);
}

export function isProTicket(ticket, nowMs = Date.now()) {
  if (!ticket || ticket.ent !== ENTITLEMENT_ACTIVE) {
    return false;
  }
  if (ticket.vip_exp > 0 && nowMs >= ticket.vip_exp) {
    return false;
  }
  return true;
}

export async function signTicket(privateKey, ticket) {
  if (!ticket || !ticket.uid || !ticket.iid) {
    throw new Error("ticket requires uid and iid");
  }
  const clean = {
    uid: ticket.uid,
    iid: ticket.iid,
    ...(ticket.device_name ? { device_name: ticket.device_name } : {}),
    ...(ticket.os ? { os: ticket.os } : {}),
    ...(ticket.app_version ? { app_version: ticket.app_version } : {}),
    ent: ticket.ent,
    ...(ticket.vip_exp ? { vip_exp: ticket.vip_exp } : {}),
    relay_url: ticket.relay_url,
    iat: ticket.iat,
    exp: ticket.exp,
  };
  const payloadB64 = bytesToBase64Url(encoder.encode(JSON.stringify(clean)));
  const sig = new Uint8Array(await crypto.subtle.sign("Ed25519", privateKey, encoder.encode(payloadB64)));
  return `${payloadB64}.${bytesToBase64Url(sig)}`;
}

export async function verifyTicket(publicKey, token, nowMs = Date.now()) {
  if (typeof token !== "string") {
    return { error: "malformed relay ticket" };
  }
  const parts = token.split(".");
  if (parts.length !== 2 || !parts[0] || !parts[1]) {
    return { error: "malformed relay ticket" };
  }
  const sig = base64UrlToBytes(parts[1]);
  if (!sig || sig.length !== 64) {
    return { error: "malformed relay ticket" };
  }
  const valid = await crypto.subtle.verify("Ed25519", publicKey, sig, encoder.encode(parts[0]));
  if (!valid) {
    return { error: "invalid relay ticket signature" };
  }
  const payloadBytes = base64UrlToBytes(parts[0]);
  if (!payloadBytes) {
    return { error: "malformed relay ticket" };
  }
  let ticket;
  try {
    ticket = JSON.parse(decoder.decode(payloadBytes));
  } catch {
    return { error: "malformed relay ticket" };
  }
  if (!ticket || typeof ticket.uid !== "string" || !ticket.uid || typeof ticket.iid !== "string" || !ticket.iid || typeof ticket.exp !== "number" || ticket.exp <= 0) {
    return { error: "malformed relay ticket" };
  }
  if (nowMs > ticket.exp) {
    return { error: "expired relay ticket" };
  }
  return { ticket };
}
