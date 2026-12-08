#!/usr/bin/env node
/**
 * Sign a notarized reBrowser macOS DMG with our Sparkle Ed25519 key (from macOS Keychain
 * or SPARKLE_PRIVATE_KEY), generate updates/browser/appcast-claw.xml, and optionally publish
 * it to the BlueOriginAI/reBrowser `feed-browserclaw` GitHub release.
 *
 * Usage:
 *   node scripts/publish-sparkle-appcast.mjs \
 *     --version 0.1.8 \
 *     --dmg .local-builds/release-0.1.8/reBrowser-0.1.8-macos-arm64.dmg \
 *     [--notes "Release notes text"] \
 *     [--publish]
 */
import crypto from "node:crypto";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const REPO = "BlueOriginAI/reBrowser";
const FEED_TAG = "feed-browserclaw";
const FEED_ASSET = "appcast-claw.xml";
const KEYCHAIN_SERVICE = "rebrowser-sparkle-eddsa-private-key";
const KEYCHAIN_ACCOUNT = process.env.USER || "ai";
const PKCS8_ED25519_PREFIX = Buffer.from("302e020100300506032b657004220420", "hex");

function parseArgs(argv) {
  const args = { publish: false, notes: "", skipPlistCheck: false };
  for (let i = 0; i < argv.length; i++) {
    const k = argv[i];
    if (k === "--version") args.version = argv[++i];
    else if (k === "--dmg") args.dmg = argv[++i];
    else if (k === "--notes") args.notes = argv[++i];
    else if (k === "--notes-file") args.notes = fs.readFileSync(argv[++i], "utf8").trim();
    else if (k === "--publish") args.publish = true;
    else if (k === "--skip-plist-check") args.skipPlistCheck = true;
    else if (k === "--arch") args.arch = argv[++i];
  }
  if (!args.version || !args.dmg) {
    console.error("Usage: publish-sparkle-appcast.mjs --version <x.y.z> --dmg <path> [--notes <text>] [--publish] [--skip-plist-check]");
    process.exit(1);
  }
  return args;
}

function verifyDmgBundleVersions(dmgPath, expectedBundleVersion, expectedShortVersion) {
  if (process.platform !== "darwin") {
    return;
  }
  const mountPoint = fs.mkdtempSync(path.join(os.tmpdir(), "rebrowser-appcast-check-"));
  let attached = false;
  try {
    execFileSync(
      "hdiutil",
      ["attach", "-readonly", "-nobrowse", "-mountpoint", mountPoint, dmgPath],
      { stdio: ["ignore", "ignore", "pipe"] },
    );
    attached = true;
    const plistPath = path.join(mountPoint, "reBrowser.app/Contents/Info.plist");
    const actualBundleVersion = execFileSync(
      "/usr/libexec/PlistBuddy",
      ["-c", "Print :CFBundleVersion", plistPath],
      { encoding: "utf8" },
    ).trim();
    const actualShortVersion = execFileSync(
      "/usr/libexec/PlistBuddy",
      ["-c", "Print :CFBundleShortVersionString", plistPath],
      { encoding: "utf8" },
    ).trim();
    if (actualBundleVersion !== expectedBundleVersion) {
      throw new Error(
        `DMG Info.plist CFBundleVersion mismatch: ${actualBundleVersion} != ${expectedBundleVersion}`,
      );
    }
    if (actualShortVersion !== expectedShortVersion) {
      throw new Error(
        `DMG Info.plist CFBundleShortVersionString mismatch: ${actualShortVersion} != ${expectedShortVersion}`,
      );
    }
  } finally {
    if (attached) {
      try {
        execFileSync("hdiutil", ["detach", mountPoint], { stdio: "ignore" });
      } catch {
        execFileSync("hdiutil", ["detach", "-force", mountPoint], { stdio: "ignore" });
      }
    }
    fs.rmSync(mountPoint, { recursive: true, force: true });
  }
}

function loadPrivateKey() {
  let rawB64 = process.env.SPARKLE_PRIVATE_KEY?.trim();
  if (!rawB64) {
    rawB64 = execFileSync(
      "security",
      ["find-generic-password", "-a", KEYCHAIN_ACCOUNT, "-s", KEYCHAIN_SERVICE, "-w"],
      { encoding: "utf8" },
    ).trim();
  }
  const raw = Buffer.from(rawB64, "base64");
  if (raw.length !== 32 && raw.length !== 64) {
    throw new Error(`Unexpected Sparkle private key length: ${raw.length}`);
  }
  const seed = raw.subarray(0, 32);
  const privKey = crypto.createPrivateKey({
    key: Buffer.concat([PKCS8_ED25519_PREFIX, seed]),
    format: "der",
    type: "pkcs8",
  });
  const pubKey = crypto.createPublicKey(privKey);
  const spki = pubKey.export({ format: "der", type: "spki" });
  const pubB64 = spki.subarray(spki.length - 32).toString("base64");
  return { privKey, pubKey, pubB64 };
}

function escapeXml(str) {
  return str
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
}

function renderAppcast({ version, dmgFilename, dmgLength, edSignature, notes, pubDate }) {
  const sparkleVersion = `10000.${version}.0`;
  const downloadUrl = `https://github.com/${REPO}/releases/download/v${version}/${dmgFilename}`;
  const feedUrl = `https://github.com/${REPO}/releases/download/${FEED_TAG}/${FEED_ASSET}`;
  return `<?xml version="1.0" encoding="utf-8"?>
<rss version="2.0" xmlns:sparkle="http://www.andymatuschak.org/xml-namespaces/sparkle">
  <channel>
    <title>reBrowser</title>
    <link>${feedUrl}</link>
    <description>Most recent changes with links to updates.</description>
    <language>en</language>

    <item>
      <title>reBrowser ${escapeXml(version)}</title>
      <description sparkle:format="plain-text">${escapeXml(notes)}</description>
      <sparkle:version>${escapeXml(sparkleVersion)}</sparkle:version>
      <sparkle:shortVersionString>${escapeXml(version)}</sparkle:shortVersionString>
      <pubDate>${pubDate}</pubDate>
      <link>https://rebrowser.remocode.cc/</link>
      <enclosure
        url="${escapeXml(downloadUrl)}"
        sparkle:edSignature="${edSignature}"
        length="${dmgLength}"
        type="application/octet-stream" />
      <sparkle:minimumSystemVersion>13.0</sparkle:minimumSystemVersion>
    </item>

  </channel>
</rss>
`;
}

const args = parseArgs(process.argv.slice(2));
const repoRoot = path.resolve(path.dirname(new URL(import.meta.url).pathname), "..");
const dmgPath = path.resolve(args.dmg);
const expectedBundleVersion = `10000.${args.version}.0`;
if (!args.skipPlistCheck) {
  verifyDmgBundleVersions(dmgPath, expectedBundleVersion, args.version);
}
const dmgData = fs.readFileSync(dmgPath);
const { privKey, pubKey, pubB64 } = loadPrivateKey();
const sig = crypto.sign(null, dmgData, privKey);
if (!crypto.verify(null, dmgData, pubKey, sig)) {
  throw new Error("Self-verification of Sparkle Ed25519 signature failed");
}
const edSignature = sig.toString("base64");
const pubDate = new Date().toUTCString().replace("GMT", "+0000");
const xml = renderAppcast({
  version: args.version,
  dmgFilename: path.basename(dmgPath),
  dmgLength: dmgData.length,
  edSignature,
  notes: args.notes,
  pubDate,
});

const outPath = path.join(repoRoot, "updates/browser", FEED_ASSET);
fs.writeFileSync(outPath, xml, "utf8");
console.log("Wrote:", outPath);
console.log("SUPublicEDKey:", pubB64);
console.log("DMG:", path.basename(dmgPath), "bytes:", dmgData.length);
console.log("edSignature:", edSignature);

if (args.publish) {
  let exists = true;
  try {
    execFileSync("gh", ["release", "view", FEED_TAG, "-R", REPO], { stdio: "ignore" });
  } catch {
    exists = false;
  }
  if (!exists) {
    execFileSync(
      "gh",
      [
        "release",
        "create",
        FEED_TAG,
        outPath,
        "-R",
        REPO,
        "--title",
        "reBrowser Sparkle Feed (macOS)",
        "--notes",
        "Auto-generated Sparkle appcast feed for reBrowser macOS updates.",
        "--prerelease",
      ],
      { stdio: "inherit" },
    );
  } else {
    execFileSync("gh", ["release", "upload", FEED_TAG, outPath, "-R", REPO, "--clobber"], {
      stdio: "inherit",
    });
  }
  console.log(`Published: https://github.com/${REPO}/releases/download/${FEED_TAG}/${FEED_ASSET}`);
}
