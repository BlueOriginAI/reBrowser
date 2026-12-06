# /// script
# requires-python = ">=3.11"
# dependencies = ["mcp>=1.9"]
# ///
"""Concurrency stress-test and baseline sampler for reBrowser MCP agents."""

from __future__ import annotations

import argparse
import asyncio
import csv
import inspect
import json
import os
import random
import re
import signal
import subprocess
import sys
import tempfile
import time
from collections import Counter, defaultdict
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from mcp import ClientSession
try:
    from mcp.client.streamable_http import streamable_http_client as _streamable_http_client
except ImportError:  # mcp 1.x
    from mcp.client.streamable_http import streamablehttp_client as _streamable_http_client
import mcp.types as mcp_types

DEFAULT_SITES = [
    "https://en.wikipedia.org/wiki/Special:Random",
    "https://news.ycombinator.com",
    "https://github.com/trending",
    "https://developer.mozilla.org/en-US/docs/Web/JavaScript",
    "https://www.bbc.com/news",
    "https://www.theverge.com",
    "https://www.youtube.com",
    "https://www.bilibili.com",
    "https://www.sina.com.cn",
]

DEFAULT_OUT_DIR = Path(tempfile.gettempdir()) / "rebrowser-bench"
RUNTIME_JSON_PATH = Path.home() / ".browserclaw" / "runtime.json"
APP_CMD_MARKER = "/Applications/reBrowser.app/"
CALL_TIMEOUT_SEC = 60.0

PROCESS_CLASSES = ("browser", "renderer", "gpu", "utility", "other", "sidecar")


@dataclass
class CallRecord:
    agent: int
    tool: str
    start_ts: float
    latency_ms: float
    ok: bool
    error_text: str


@dataclass
class SampleRecord:
    ts: float
    elapsed_sec: float
    counts: dict[str, int]
    rss_mb: dict[str, float]
    cpu_pct: dict[str, float]
    total_count: int
    total_rss_mb: float
    total_cpu_pct: float


def load_default_mcp_url() -> str:
    if not RUNTIME_JSON_PATH.exists():
        raise FileNotFoundError(
            f"Runtime file not found at {RUNTIME_JSON_PATH}; pass --mcp-url or launch reBrowser first."
        )
    data = json.loads(RUNTIME_JSON_PATH.read_text(encoding="utf-8"))
    base = str(data.get("url", "")).rstrip("/")
    if not base:
        raise ValueError(f"Missing 'url' in {RUNTIME_JSON_PATH}")
    return f"{base}/mcp"


def extract_text_blocks(result: mcp_types.CallToolResult) -> str:
    parts: list[str] = []
    for item in getattr(result, "content", []) or []:
        text = getattr(item, "text", None)
        if text is not None:
            parts.append(str(text))
        elif isinstance(item, dict) and "text" in item:
            parts.append(str(item["text"]))
        else:
            parts.append(str(item))
    return "\n".join(parts)


def parse_page_id(result: mcp_types.CallToolResult) -> int | None:
    structured = getattr(result, "structuredContent", None)
    if isinstance(structured, dict):
        for key in ("page", "pageId", "page_id", "id"):
            val = structured.get(key)
            if isinstance(val, int) and not isinstance(val, bool):
                return val
            if isinstance(val, str) and val.isdigit():
                return int(val)
        # Nested structures (e.g. {"tab": {"page": ...}})
        for v in structured.values():
            if isinstance(v, dict):
                for key in ("page", "pageId", "page_id", "id"):
                    val = v.get(key)
                    if isinstance(val, int) and not isinstance(val, bool):
                        return val
                    if isinstance(val, str) and val.isdigit():
                        return int(val)

    text = extract_text_blocks(result)
    # Try explicit JSON if tool returned JSON in text block
    stripped = text.strip()
    if stripped.startswith("{"):
        try:
            obj = json.loads(stripped)
            if isinstance(obj, dict):
                for key in ("page", "pageId", "page_id", "id"):
                    val = obj.get(key)
                    if isinstance(val, int) and not isinstance(val, bool):
                        return val
                    if isinstance(val, str) and val.isdigit():
                        return int(val)
        except Exception:
            pass

    patterns = [
        r"page[\s=:#\"']*(\d+)",
        r"\"page(?:Id|_id)?\"\s*:\s*(\d+)",
        r"created\s+tab\s+(?:page\s+)?(\d+)",
        r"\[(\d+)\]",
    ]
    for pat in patterns:
        m = re.search(pat, text, flags=re.IGNORECASE)
        if m:
            return int(m.group(1))
    return None


def classify_process(cmd: str) -> tuple[str, str]:
    # Extract executable path (up to first space or end; macOS path has no spaces in reBrowser.app)
    # Handle possible spaces before --flags by finding Contents/MacOS/ or executable before " --"
    exe_part = cmd.split(" --", 1)[0].strip()
    basename = os.path.basename(exe_part) if exe_part else "unknown"

    m = re.search(r"--type=([^\s]+)", cmd)
    if m:
        ptype = m.group(1)
        if ptype == "renderer":
            return "renderer", basename
        if ptype == "gpu-process":
            return "gpu", basename
        if ptype == "utility":
            return "utility", basename
        return "other", basename
    if "Contents/MacOS/" in cmd:
        return "browser", basename
    return "sidecar", basename


def sample_processes_sync() -> tuple[dict[str, int], dict[str, float], dict[str, float], set[tuple[str, str]]]:
    proc = subprocess.run(
        ["ps", "-axo", "pid=,ppid=,rss=,%cpu=,command="],
        capture_output=True,
        text=True,
        check=True,
    )
    counts = {c: 0 for c in PROCESS_CLASSES}
    rss_kb = {c: 0.0 for c in PROCESS_CLASSES}
    cpu_pct = {c: 0.0 for c in PROCESS_CLASSES}
    seen_pairs: set[tuple[str, str]] = set()

    for line in proc.stdout.splitlines():
        if APP_CMD_MARKER not in line:
            continue
        parts = line.strip().split(None, 4)
        if len(parts) < 5:
            continue
        _pid_s, _ppid_s, rss_s, cpu_s, cmd = parts
        try:
            rss = float(rss_s)
            cpu = float(cpu_s)
        except ValueError:
            continue
        cls, basename = classify_process(cmd)
        counts[cls] += 1
        rss_kb[cls] += rss
        cpu_pct[cls] += cpu
        seen_pairs.add((cls, basename))

    rss_mb = {c: rss_kb[c] / 1024.0 for c in PROCESS_CLASSES}
    return counts, rss_mb, cpu_pct, seen_pairs


def build_client_session(read: Any, write: Any, agent_idx: int) -> ClientSession:
    sig = inspect.signature(ClientSession.__init__)
    if "client_info" in sig.parameters:
        info = mcp_types.Implementation(name=f"bench-agent-{agent_idx}", version="0.1")
        return ClientSession(read, write, client_info=info)
    return ClientSession(read, write)


def format_error(err: BaseException | str) -> str:
    text = str(err).replace("\n", " ").replace("\r", " ").strip()
    return text[:120]


async def call_tool_timed(
    session: ClientSession,
    agent_idx: int,
    tool_name: str,
    arguments: dict[str, Any],
    records: list[CallRecord],
) -> tuple[bool, mcp_types.CallToolResult | None]:
    start_ts = time.time()
    t0 = time.monotonic()
    try:
        res = await asyncio.wait_for(
            session.call_tool(tool_name, arguments),
            timeout=CALL_TIMEOUT_SEC,
        )
        latency_ms = (time.monotonic() - t0) * 1000.0
        if getattr(res, "isError", False):
            err_msg = format_error(extract_text_blocks(res) or "isError=true")
            records.append(CallRecord(agent_idx, tool_name, start_ts, latency_ms, False, err_msg))
            return False, res
        records.append(CallRecord(agent_idx, tool_name, start_ts, latency_ms, True, ""))
        return True, res
    except Exception as exc:
        latency_ms = (time.monotonic() - t0) * 1000.0
        records.append(
            CallRecord(agent_idx, tool_name, start_ts, latency_ms, False, format_error(exc))
        )
        return False, None


async def run_agent(
    agent_idx: int,
    mcp_url: str,
    deadline: float,
    sites: list[str],
    think_min: float,
    think_max: float,
    stop_event: asyncio.Event,
    records: list[CallRecord],
    iterations_counter: list[int],
    debug: bool,
) -> None:
    stagger = 0.5 * agent_idx
    if stagger > 0:
        try:
            await asyncio.wait_for(stop_event.wait(), timeout=stagger)
            return
        except asyncio.TimeoutError:
            pass

    if time.monotonic() >= deadline or stop_event.is_set():
        return

    rng = random.Random(1000 + agent_idx)
    page_id: int | None = None

    try:
        async with _streamable_http_client(mcp_url) as streams:
            read, write = streams[0], streams[1]
            async with build_client_session(read, write, agent_idx) as session:
                await asyncio.wait_for(session.initialize(), timeout=CALL_TIMEOUT_SEC)

                ok, new_res = await call_tool_timed(
                    session,
                    agent_idx,
                    "tabs",
                    {"action": "new", "url": "about:blank"},
                    records,
                )
                if debug and agent_idx == 0 and new_res is not None:
                    print(
                        f"[debug] tabs new raw result: isError={getattr(new_res, 'isError', None)}, "
                        f"structuredContent={getattr(new_res, 'structuredContent', None)}, "
                        f"content={extract_text_blocks(new_res)!r}",
                        flush=True,
                    )

                if not ok or new_res is None:
                    return

                page_id = parse_page_id(new_res)
                if page_id is None:
                    records.append(
                        CallRecord(
                            agent_idx,
                            "tabs_parse_page_id",
                            time.time(),
                            0.0,
                            False,
                            format_error(f"Could not parse page_id from: {extract_text_blocks(new_res)}"),
                        )
                    )
                    return

                try:
                    while time.monotonic() < deadline and not stop_event.is_set():
                        site = rng.choice(sites)
                        nav_ok, _ = await call_tool_timed(
                            session,
                            agent_idx,
                            "navigate",
                            {"page": page_id, "action": "url", "url": site},
                            records,
                        )
                        if stop_event.is_set() or time.monotonic() >= deadline:
                            break

                        snap_ok, _ = await call_tool_timed(
                            session,
                            agent_idx,
                            "snapshot",
                            {"page": page_id, "mode": "interactive"},
                            records,
                        )
                        if nav_ok and snap_ok:
                            iterations_counter[agent_idx] += 1

                        if stop_event.is_set() or time.monotonic() >= deadline:
                            break

                        think = rng.uniform(think_min, think_max)
                        remaining = deadline - time.monotonic()
                        sleep_for = min(think, max(0.0, remaining))
                        if sleep_for > 0:
                            try:
                                await asyncio.wait_for(stop_event.wait(), timeout=sleep_for)
                                break
                            except asyncio.TimeoutError:
                                pass
                finally:
                    if page_id is not None:
                        try:
                            await asyncio.wait_for(
                                session.call_tool("tabs", {"action": "close", "page": page_id}),
                                timeout=15.0,
                            )
                        except Exception as close_exc:
                            if debug:
                                print(
                                    f"[debug] agent {agent_idx} failed closing page {page_id}: {close_exc}",
                                    flush=True,
                                )
    except asyncio.CancelledError:
        raise
    except Exception as exc:
        records.append(
            CallRecord(
                agent_idx,
                "agent_session",
                time.time(),
                0.0,
                False,
                format_error(exc),
            )
        )


async def run_sampler(
    start_monotonic: float,
    deadline: float,
    sample_interval: float,
    stop_event: asyncio.Event,
    samples: list[SampleRecord],
) -> None:
    printed_classes = False
    while not stop_event.is_set():
        now_ts = time.time()
        elapsed = time.monotonic() - start_monotonic
        counts, rss_mb, cpu_pct, pairs = await asyncio.to_thread(sample_processes_sync)
        if not printed_classes:
            printed_classes = True
            sorted_pairs = sorted(pairs)
            print(f"[sampler] distinct (class, basename): {sorted_pairs}", flush=True)

        total_count = sum(counts.values())
        total_rss = sum(rss_mb.values())
        total_cpu = sum(cpu_pct.values())
        samples.append(
            SampleRecord(
                ts=now_ts,
                elapsed_sec=elapsed,
                counts=counts,
                rss_mb=rss_mb,
                cpu_pct=cpu_pct,
                total_count=total_count,
                total_rss_mb=total_rss,
                total_cpu_pct=total_cpu,
            )
        )

        if time.monotonic() >= deadline:
            break
        remaining = deadline - time.monotonic()
        wait_sec = min(sample_interval, max(0.0, remaining))
        if wait_sec <= 0:
            break
        try:
            await asyncio.wait_for(stop_event.wait(), timeout=wait_sec)
            break
        except asyncio.TimeoutError:
            pass


def percentile(values: list[float], pct: float) -> float:
    if not values:
        return 0.0
    s = sorted(values)
    if len(s) == 1:
        return s[0]
    k = (len(s) - 1) * (pct / 100.0)
    f = int(k)
    c = min(f + 1, len(s) - 1)
    return s[f] + (s[c] - s[f]) * (k - f)


def write_outputs(
    out_dir: Path,
    label: str,
    args: argparse.Namespace,
    samples: list[SampleRecord],
    calls: list[CallRecord],
    iterations_completed: int,
) -> dict[str, Any]:
    run_dir = out_dir / label
    run_dir.mkdir(parents=True, exist_ok=True)

    samples_csv = run_dir / "samples.csv"
    with samples_csv.open("w", newline="", encoding="utf-8") as f:
        writer = csv.writer(f)
        header = ["ts", "elapsed_sec"]
        for c in PROCESS_CLASSES:
            header.append(f"count_{c}")
        for c in PROCESS_CLASSES:
            header.append(f"rss_mb_{c}")
        for c in PROCESS_CLASSES:
            header.append(f"cpu_pct_{c}")
        header.extend(["total_count", "total_rss_mb", "total_cpu_pct"])
        writer.writerow(header)
        for s in samples:
            row: list[Any] = [f"{s.ts:.3f}", f"{s.elapsed_sec:.2f}"]
            row.extend(s.counts[c] for c in PROCESS_CLASSES)
            row.extend(f"{s.rss_mb[c]:.2f}" for c in PROCESS_CLASSES)
            row.extend(f"{s.cpu_pct[c]:.2f}" for c in PROCESS_CLASSES)
            row.extend([s.total_count, f"{s.total_rss_mb:.2f}", f"{s.total_cpu_pct:.2f}"])
            writer.writerow(row)

    calls_csv = run_dir / "calls.csv"
    with calls_csv.open("w", newline="", encoding="utf-8") as f:
        writer = csv.writer(f)
        writer.writerow(["agent", "tool", "start_ts", "latency_ms", "ok", "error_text"])
        for c in calls:
            writer.writerow(
                [c.agent, c.tool, f"{c.start_ts:.3f}", f"{c.latency_ms:.2f}", int(c.ok), c.error_text]
            )

    renderer_counts = [s.counts["renderer"] for s in samples]
    total_rss_vals = [s.total_rss_mb for s in samples]
    browser_gpu_rss_vals = [s.rss_mb["browser"] + s.rss_mb["gpu"] for s in samples]
    total_cpu_vals = [s.total_cpu_pct for s in samples]

    error_calls = [c for c in calls if not c.ok]
    err_counter = Counter(c.error_text for c in error_calls if c.error_text)
    top_errors = [{"message": msg, "count": cnt} for msg, cnt in err_counter.most_common(3)]

    lat_by_tool: dict[str, list[float]] = defaultdict(list)
    tool_counts: dict[str, dict[str, int]] = defaultdict(lambda: {"ok": 0, "err": 0})
    for c in calls:
        lat_by_tool[c.tool].append(c.latency_ms)
        if c.ok:
            tool_counts[c.tool]["ok"] += 1
        else:
            tool_counts[c.tool]["err"] += 1

    per_tool_stats = {}
    for tool, lats in sorted(lat_by_tool.items()):
        per_tool_stats[tool] = {
            "ok": tool_counts[tool]["ok"],
            "err": tool_counts[tool]["err"],
            "p50_ms": round(percentile(lats, 50), 1),
            "p95_ms": round(percentile(lats, 95), 1),
            "max_ms": round(max(lats) if lats else 0.0, 1),
        }

    summary = {
        "label": label,
        "agents": args.agents,
        "duration_sec": args.duration,
        "think_min_sec": args.think_min,
        "think_max_sec": args.think_max,
        "sample_interval_sec": args.sample_interval,
        "samples_count": len(samples),
        "iterations_completed": iterations_completed,
        "total_calls": len(calls),
        "error_count": len(error_calls),
        "top_errors": top_errors,
        "renderer_count_avg": round(sum(renderer_counts) / len(renderer_counts), 2)
        if renderer_counts
        else 0.0,
        "renderer_count_peak": max(renderer_counts) if renderer_counts else 0,
        "total_rss_mb_avg": round(sum(total_rss_vals) / len(total_rss_vals), 1)
        if total_rss_vals
        else 0.0,
        "total_rss_mb_peak": round(max(total_rss_vals), 1) if total_rss_vals else 0.0,
        "browser_gpu_rss_mb_avg": round(
            sum(browser_gpu_rss_vals) / len(browser_gpu_rss_vals), 1
        )
        if browser_gpu_rss_vals
        else 0.0,
        "total_cpu_pct_avg": round(sum(total_cpu_vals) / len(total_cpu_vals), 1)
        if total_cpu_vals
        else 0.0,
        "total_cpu_pct_peak": round(max(total_cpu_vals), 1) if total_cpu_vals else 0.0,
        "per_tool_latency": per_tool_stats,
    }

    summary_json = run_dir / "summary.json"
    summary_json.write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
    return summary


def print_summary_table(summary: dict[str, Any]) -> None:
    print("\n=== Benchmark Summary ===", flush=True)
    rows = [
        ("label", summary["label"]),
        ("agents", summary["agents"]),
        ("duration_sec", summary["duration_sec"]),
        ("iterations_completed", summary["iterations_completed"]),
        ("total_calls", summary["total_calls"]),
        ("errors", summary["error_count"]),
        (
            "renderer_count (avg / peak)",
            f"{summary['renderer_count_avg']} / {summary['renderer_count_peak']}",
        ),
        (
            "total_rss_mb (avg / peak)",
            f"{summary['total_rss_mb_avg']} / {summary['total_rss_mb_peak']}",
        ),
        ("browser+gpu_rss_mb (avg)", summary["browser_gpu_rss_mb_avg"]),
        (
            "total_cpu_pct (avg / peak)",
            f"{summary['total_cpu_pct_avg']} / {summary['total_cpu_pct_peak']}",
        ),
    ]
    for k, v in rows:
        print(f"  {k:<28} {v}", flush=True)

    if summary["top_errors"]:
        print("  top_errors:", flush=True)
        for item in summary["top_errors"]:
            print(f"    - [{item['count']}x] {item['message']}", flush=True)

    if summary["per_tool_latency"]:
        print("  per_tool_latency (ms):", flush=True)
        for tool, stats in summary["per_tool_latency"].items():
            print(
                f"    - {tool:<14} ok={stats['ok']} err={stats['err']} "
                f"p50={stats['p50_ms']} p95={stats['p95_ms']} max={stats['max_ms']}",
                flush=True,
            )


async def async_main(args: argparse.Namespace) -> int:
    mcp_url = args.mcp_url or load_default_mcp_url()
    sites = (
        [s.strip() for s in args.sites.split(",") if s.strip()]
        if args.sites
        else list(DEFAULT_SITES)
    )
    label = args.label or f"n{args.agents:02d}_{int(time.time())}"
    out_dir = Path(args.out)

    stop_event = asyncio.Event()
    loop = asyncio.get_running_loop()
    for sig in (signal.SIGINT, signal.SIGTERM):
        try:
            loop.add_signal_handler(sig, stop_event.set)
        except NotImplementedError:
            pass

    start_mono = time.monotonic()
    deadline = start_mono + args.duration
    samples: list[SampleRecord] = []
    calls: list[CallRecord] = []
    iterations_counter = [0] * max(0, args.agents)

    print(
        f"[bench] label={label} agents={args.agents} duration={args.duration}s "
        f"think={args.think_min}..{args.think_max}s mcp_url={mcp_url}",
        flush=True,
    )

    tasks: list[asyncio.Task[Any]] = [
        asyncio.create_task(
            run_sampler(start_mono, deadline, args.sample_interval, stop_event, samples)
        )
    ]
    for i in range(args.agents):
        tasks.append(
            asyncio.create_task(
                run_agent(
                    i,
                    mcp_url,
                    deadline,
                    sites,
                    args.think_min,
                    args.think_max,
                    stop_event,
                    calls,
                    iterations_counter,
                    args.debug,
                )
            )
        )

    await asyncio.gather(*tasks, return_exceptions=True)
    summary = write_outputs(
        out_dir, label, args, samples, calls, sum(iterations_counter)
    )
    print_summary_table(summary)
    print(f"[bench] wrote outputs to {out_dir / label}", flush=True)
    return 0


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="reBrowser multi-agent concurrency benchmark and resource sampler."
    )
    parser.add_argument("--agents", type=int, default=10, help="Concurrent agent count (0 = idle sample)")
    parser.add_argument("--duration", type=float, default=150.0, help="Run duration in seconds")
    parser.add_argument("--think-min", type=float, default=3.0, help="Min think sleep seconds")
    parser.add_argument("--think-max", type=float, default=12.0, help="Max think sleep seconds")
    parser.add_argument("--label", type=str, default=None, help="Output subdirectory label")
    parser.add_argument("--out", type=str, default=str(DEFAULT_OUT_DIR), help="Output base directory")
    parser.add_argument("--mcp-url", type=str, default=None, help="MCP endpoint URL")
    parser.add_argument("--sites", type=str, default=None, help="Comma-separated list of URLs")
    parser.add_argument("--sample-interval", type=float, default=2.0, help="Sampler interval in seconds")
    parser.add_argument("--debug", action="store_true", help="Print debug output")
    return parser.parse_args()


if __name__ == "__main__":
    sys.exit(asyncio.run(async_main(parse_args())))
