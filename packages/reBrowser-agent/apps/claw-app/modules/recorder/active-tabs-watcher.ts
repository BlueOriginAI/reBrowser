/**
 * @license
 * Copyright 2025 BrowserOS
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

export type ActiveTabsFetcher = (
  input: Parameters<typeof globalThis.fetch>[0],
  init?: Parameters<typeof globalThis.fetch>[1],
) => ReturnType<typeof globalThis.fetch>

type TimerHandle = ReturnType<typeof globalThis.setTimeout>

export interface ActiveTabsWatcherOptions {
  resolveServerBaseUrl: () => Promise<string>
  onStart: (tabId: number) => void
  onStop: (tabId: number) => void
  fetch?: ActiveTabsFetcher
  now?: () => number
  warn?: (...args: unknown[]) => void
  setTimeout?: (callback: () => void, delayMs: number) => TimerHandle
  clearTimeout?: (handle: TimerHandle) => void
}

export interface ActiveTabsWatcher {
  start: () => void
  isTabActive: (tabId: number) => Promise<boolean>
  syncNow: () => Promise<void>
  forgetTab: (tabId: number) => void
  stop: () => void
}

const INITIAL_BACKOFF_MS = 1_000
const MAX_BACKOFF_MS = 30_000
const STALE_SYNC_MS = 2_000

function isValidTabId(value: unknown): value is number {
  return typeof value === 'number' && Number.isInteger(value) && value > 0
}

function filterValidTabIds(values: unknown[]): number[] {
  const result: number[] = []
  for (const value of values) {
    if (isValidTabId(value)) result.push(value)
  }
  return result
}

function createSseLineParser(
  onEvent: (eventName: string, data: string) => void,
) {
  let buffer = ''
  let eventName = ''
  let dataLines: string[] = []

  const flushEvent = () => {
    if (dataLines.length > 0) {
      onEvent(eventName, dataLines.join('\n'))
    }
    eventName = ''
    dataLines = []
  }

  const processLine = (rawLine: string) => {
    const line = rawLine.endsWith('\r') ? rawLine.slice(0, -1) : rawLine
    if (line === '') {
      flushEvent()
      return
    }
    if (line.startsWith('event:')) {
      eventName = line.slice(6).trim()
    } else if (line.startsWith('data:')) {
      dataLines.push(line.slice(5).trimStart())
    }
  }

  return {
    feed(text: string): void {
      buffer += text
      let newlineIdx = buffer.indexOf('\n')
      while (newlineIdx !== -1) {
        processLine(buffer.slice(0, newlineIdx))
        buffer = buffer.slice(newlineIdx + 1)
        newlineIdx = buffer.indexOf('\n')
      }
    },
    finish(): void {
      if (buffer.length > 0) {
        processLine(buffer)
        buffer = ''
      }
      flushEvent()
    },
  }
}

/**
 * Tracks agent-owned tabs from the sidecar so `rrweb` only starts in tabs an
 * agent actually owns and stops as soon as ownership ends.
 */
export function createActiveTabsWatcher(
  options: ActiveTabsWatcherOptions,
): ActiveTabsWatcher {
  const fetcher = options.fetch ?? globalThis.fetch
  const now = options.now ?? Date.now
  const warn = options.warn ?? console.warn
  const setTimer = options.setTimeout ?? globalThis.setTimeout
  const clearTimer = options.clearTimeout ?? globalThis.clearTimeout

  const activeTabIds = new Set<number>()
  let started = false
  let stopped = false
  let syncedOnce = false
  let sseConnected = false
  let lastSyncAt = 0
  let backoffMs = INITIAL_BACKOFF_MS
  let inflightSync: Promise<void> | null = null
  let abortController: AbortController | null = null
  let reconnectTimer: TimerHandle | null = null

  function safeWarn(message: string, error: unknown): void {
    try {
      warn(message, error instanceof Error ? error.message : String(error))
    } catch {}
  }

  function safeNotify(callback: (tabId: number) => void, tabId: number): void {
    try {
      callback(tabId)
    } catch (error) {
      safeWarn('[browseros-claw replay] active-tab callback failed', error)
    }
  }

  function applySnapshot(nextIds: number[]): void {
    const nextSet = new Set(nextIds)
    for (const id of nextSet) {
      if (!activeTabIds.has(id)) {
        activeTabIds.add(id)
        safeNotify(options.onStart, id)
      }
    }
    for (const id of [...activeTabIds]) {
      if (!nextSet.has(id)) {
        activeTabIds.delete(id)
        safeNotify(options.onStop, id)
      }
    }
    syncedOnce = true
    lastSyncAt = now()
  }

  function handleSseEvent(eventName: string, data: string): void {
    if (!data) return
    let parsed: unknown
    try {
      parsed = JSON.parse(data)
    } catch {
      return
    }
    if (!parsed || typeof parsed !== 'object') return
    const record = parsed as { tabIds?: unknown; tabId?: unknown }
    if (eventName === 'snapshot' && Array.isArray(record.tabIds)) {
      applySnapshot(filterValidTabIds(record.tabIds))
      return
    }
    if (eventName === 'start' && isValidTabId(record.tabId)) {
      if (!activeTabIds.has(record.tabId)) {
        activeTabIds.add(record.tabId)
        safeNotify(options.onStart, record.tabId)
      }
      syncedOnce = true
      lastSyncAt = now()
      return
    }
    if (eventName === 'stop' && isValidTabId(record.tabId)) {
      if (activeTabIds.delete(record.tabId)) {
        safeNotify(options.onStop, record.tabId)
      }
      syncedOnce = true
      lastSyncAt = now()
    }
  }

  async function syncNow(): Promise<void> {
    if (stopped) return
    if (inflightSync) return inflightSync
    const run = async () => {
      try {
        const baseUrl = await options.resolveServerBaseUrl()
        const response = await fetcher(
          `${baseUrl}/api/v1/recordings/active-tabs`,
        )
        if (!response.ok) return
        const body = (await response.json()) as { tabIds?: unknown }
        if (Array.isArray(body.tabIds)) {
          applySnapshot(filterValidTabIds(body.tabIds))
        }
      } catch (error) {
        safeWarn('[browseros-claw replay] active-tabs sync failed', error)
      }
    }
    inflightSync = run().finally(() => {
      inflightSync = null
    })
    return inflightSync
  }

  async function consumeSseStream(
    body: ReadableStream<Uint8Array>,
  ): Promise<void> {
    const reader = body.getReader()
    const decoder = new TextDecoder()
    const parser = createSseLineParser(handleSseEvent)
    try {
      while (!stopped) {
        const { done, value } = await reader.read()
        if (done) break
        parser.feed(decoder.decode(value, { stream: true }))
      }
      parser.feed(decoder.decode())
      parser.finish()
    } finally {
      try {
        reader.releaseLock()
      } catch {}
    }
  }

  function waitBackoff(delayMs: number): Promise<void> {
    return new Promise((resolve) => {
      if (stopped) {
        resolve()
        return
      }
      reconnectTimer = setTimer(() => {
        reconnectTimer = null
        resolve()
      }, delayMs)
    })
  }

  async function watchLoop(): Promise<void> {
    while (!stopped) {
      const controller = new AbortController()
      abortController = controller
      try {
        const baseUrl = await options.resolveServerBaseUrl()
        if (stopped) break
        const response = await fetcher(`${baseUrl}/api/v1/recordings/watch`, {
          headers: { Accept: 'text/event-stream' },
          signal: controller.signal,
        })
        if (!response.ok || !response.body) {
          throw new Error(`watch status ${response.status}`)
        }
        backoffMs = INITIAL_BACKOFF_MS
        sseConnected = true
        await consumeSseStream(response.body)
        sseConnected = false
      } catch (error) {
        sseConnected = false
        if (stopped) break
        safeWarn('[browseros-claw replay] active-tabs watch error', error)
      } finally {
        if (abortController === controller) {
          abortController = null
        }
      }
      if (stopped) break
      const delay = backoffMs
      backoffMs = Math.min(backoffMs * 2, MAX_BACKOFF_MS)
      await waitBackoff(delay)
    }
  }

  function start(): void {
    if (started || stopped) return
    started = true
    void syncNow()
    void watchLoop()
  }

  async function isTabActive(tabId: number): Promise<boolean> {
    if (activeTabIds.has(tabId)) return true
    if (!syncedOnce || (!sseConnected && now() - lastSyncAt > STALE_SYNC_MS)) {
      await syncNow()
    }
    return activeTabIds.has(tabId)
  }

  function forgetTab(tabId: number): void {
    activeTabIds.delete(tabId)
  }

  function stop(): void {
    stopped = true
    sseConnected = false
    if (reconnectTimer !== null) {
      clearTimer(reconnectTimer)
      reconnectTimer = null
    }
    abortController?.abort()
    abortController = null
  }

  return {
    start,
    isTabActive,
    syncNow,
    forgetTab,
    stop,
  }
}
