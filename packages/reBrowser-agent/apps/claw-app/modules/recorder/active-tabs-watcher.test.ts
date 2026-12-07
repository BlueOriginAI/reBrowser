/**
 * @license
 * Copyright 2025 BrowserOS
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

import { describe, expect, it } from 'bun:test'
import {
  type ActiveTabsFetcher,
  createActiveTabsWatcher,
} from './active-tabs-watcher'

function sseResponse(chunks: string[]): {
  response: Response
  close: () => void
} {
  const encoder = new TextEncoder()
  let controllerRef: ReadableStreamDefaultController<Uint8Array> | null = null
  const stream = new ReadableStream<Uint8Array>({
    start(controller) {
      controllerRef = controller
      for (const chunk of chunks) {
        controller.enqueue(encoder.encode(chunk))
      }
    },
  })
  return {
    response: new Response(stream, {
      status: 200,
      headers: { 'Content-Type': 'text/event-stream' },
    }),
    close: () => {
      try {
        controllerRef?.close()
      } catch {}
    },
  }
}

async function flushMicrotasks(): Promise<void> {
  await Promise.resolve()
  await Promise.resolve()
  await Promise.resolve()
}

describe('createActiveTabsWatcher', () => {
  it('syncs snapshot and dispatches start/stop transitions on SSE events', async () => {
    const started: number[] = []
    const stopped: number[] = []
    let closeSse = () => {}

    const fetcher: ActiveTabsFetcher = async (input) => {
      const url = String(input)
      if (url.endsWith('/api/v1/recordings/active-tabs')) {
        return new Response(JSON.stringify({ tabIds: [11] }), { status: 200 })
      }
      if (url.endsWith('/api/v1/recordings/watch')) {
        const { response, close } = sseResponse([
          'event: snapshot\ndata: {"tabIds":[11]}\n\n',
          'event: start\ndata: {"tabId":22}\n\n',
          'event: stop\ndata: {"tabId":11}\n\n',
        ])
        closeSse = close
        return response
      }
      return new Response(null, { status: 404 })
    }

    const watcher = createActiveTabsWatcher({
      resolveServerBaseUrl: async () => 'http://127.0.0.1:9210',
      fetch: fetcher,
      onStart: (tabId) => started.push(tabId),
      onStop: (tabId) => stopped.push(tabId),
    })

    watcher.start()
    await flushMicrotasks()
    await flushMicrotasks()

    expect(started).toEqual([11, 22])
    expect(stopped).toEqual([11])
    expect(await watcher.isTabActive(11)).toBe(false)
    expect(await watcher.isTabActive(22)).toBe(true)

    watcher.forgetTab(22)
    expect(await watcher.isTabActive(22)).toBe(false)

    closeSse()
    watcher.stop()
  })

  it('refreshes cold cache on isTabActive and removes stale tabs on syncNow', async () => {
    const started: number[] = []
    const stopped: number[] = []
    let serverTabs = [33, 44]

    const fetcher: ActiveTabsFetcher = async (input) => {
      const url = String(input)
      if (url.endsWith('/api/v1/recordings/active-tabs')) {
        return new Response(JSON.stringify({ tabIds: serverTabs }), {
          status: 200,
        })
      }
      return new Response(null, { status: 503 })
    }

    const watcher = createActiveTabsWatcher({
      resolveServerBaseUrl: async () => 'http://127.0.0.1:9210',
      fetch: fetcher,
      warn: () => undefined,
      onStart: (tabId) => started.push(tabId),
      onStop: (tabId) => stopped.push(tabId),
    })

    // Cold cache syncs before answering.
    expect(await watcher.isTabActive(33)).toBe(true)
    expect(await watcher.isTabActive(99)).toBe(false)
    expect(started).toEqual([33, 44])

    serverTabs = [44]
    await watcher.syncNow()
    expect(stopped).toEqual([33])
    expect(await watcher.isTabActive(33)).toBe(false)
    expect(await watcher.isTabActive(44)).toBe(true)

    watcher.stop()
  })
})
