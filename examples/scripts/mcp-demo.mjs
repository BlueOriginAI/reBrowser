#!/usr/bin/env node
/**
 * Zero-dependency Streamable HTTP MCP walkthrough against local reBrowser (127.0.0.1:9200/mcp).
 *
 * Demonstrates:
 *   1. Health check (GET /health)
 *   2. MCP initialize & session header negotiation
 *   3. Listing available native MCP tools (tools/list)
 *   4. Naming the agent session (colored native sidebar Agent Tab Group)
 *   5. Opening a background tab in that group, reading its Markdown content, and closing it cleanly
 *   6. Terminating the MCP session (DELETE /mcp)
 *
 * Usage:
 *   node examples/scripts/mcp-demo.mjs
 */

const BASE_URL = (process.env.REBROWSER_URL || "http://127.0.0.1:9200").replace(/\/+$/, "");
const MCP_URL = `${BASE_URL}/mcp`;

let rpcId = 1;
let sessionId = null;

async function mcpRequest(method, params, { notification = false } = {}) {
  const body = notification
    ? { jsonrpc: "2.0", method, ...(params ? { params } : {}) }
    : { jsonrpc: "2.0", id: rpcId++, method, ...(params ? { params } : {}) };

  const headers = {
    "Content-Type": "application/json",
    Accept: "application/json, text/event-stream",
  };
  if (sessionId) {
    headers["mcp-session-id"] = sessionId;
  }

  const res = await fetch(MCP_URL, {
    method: "POST",
    headers,
    body: JSON.stringify(body),
  });

  const returnedSid = res.headers.get("mcp-session-id");
  if (returnedSid) {
    sessionId = returnedSid;
  }

  if (notification) {
    return null;
  }

  const payload = await res.json();
  if (payload.error) {
    throw new Error(`MCP ${method} failed (${payload.error.code}): ${payload.error.message}`);
  }
  return payload.result;
}

async function callTool(name, args) {
  const result = await mcpRequest("tools/call", { name, arguments: args });
  const text = (result?.content || [])
    .filter((c) => c.type === "text")
    .map((c) => c.text)
    .join("\n");
  try {
    return JSON.parse(text);
  } catch {
    return text;
  }
}

async function main() {
  // 1. Verify daemon is healthy
  const healthRes = await fetch(`${BASE_URL}/health`);
  if (!healthRes.ok) {
    throw new Error(`Daemon health check failed: HTTP ${healthRes.status}`);
  }
  const health = await healthRes.json();
  console.log("1) Daemon health:", health);

  // 2. Initialize MCP session
  const init = await mcpRequest("initialize", {
    protocolVersion: "2025-06-18",
    capabilities: {},
    clientInfo: { name: "rebrowser-demo", version: "1.0.0" },
  });
  await mcpRequest("notifications/initialized", {}, { notification: true });
  console.log(`2) Initialized MCP session ${sessionId} (${init.serverInfo?.name} ${init.serverInfo?.version})`);

  // 3. List available native tools
  const toolsList = await mcpRequest("tools/list", {});
  const toolNames = (toolsList.tools || []).map((t) => t.name);
  console.log(`3) Available tools (${toolNames.length}): ${toolNames.join(", ")}`);

  let createdTargetId = null;
  try {
    // 4. Name session -> sets colored native sidebar Agent Tab Group label & color
    const named = await callTool("name_session", {
      title: "quickstart",
      color: "orange",
    });
    console.log("4) Named session:", named);

    // 5. Open a clean background tab (auto-placed into the orange sidebar Agent Tab Group)
    const opened = await callTool("tabs", {
      action: "new",
      url: "https://example.com/",
      background: true,
    });
    createdTargetId = opened?.targetId || null;
    console.log("5) Opened grouped tab:", {
      pageId: opened?.pageId,
      groupTitle: opened?.groupTitle,
      groupColor: opened?.groupColor,
    });

    // 6. Wait briefly and read readable Markdown from the demo tab
    await callTool("wait", { ms: 1200, targetId: createdTargetId });
    const content = await callTool("read", {
      targetId: createdTargetId,
      format: "markdown",
      maxChars: 300,
    });
    const preview = typeof content === "string" ? content : JSON.stringify(content);
    console.log("6) Read preview:", preview.replace(/\s+/g, " ").slice(0, 140));
  } finally {
    // 7. Close only the demo tab we created and terminate the MCP session
    if (createdTargetId) {
      await callTool("tabs", { action: "close", targetId: createdTargetId });
      console.log("7) Closed temporary demo tab:", createdTargetId);
    }
    if (sessionId) {
      await fetch(MCP_URL, {
        method: "DELETE",
        headers: { "mcp-session-id": sessionId },
      });
      console.log("8) Closed MCP session:", sessionId);
    }
  }
}

main().catch((err) => {
  console.error("Demo failed:", err.message);
  process.exit(1);
});
