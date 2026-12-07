import { registerDiagnostics } from '@browseros/diagnostics/extension'
/**
 * @license
 * Copyright 2025 BrowserOS
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

import { defineBackground } from 'wxt/utils/define-background'
import { resolveBrowserOSServerBaseUrl } from '@/modules/api/browseros-ports'
import {
  createActiveTabsWatcher,
  createRecordingsRelay,
} from '@/modules/recorder'

/** Supplies Chrome's trusted tab/document identity to the durable recorder relay. */
export default defineBackground(() => {
  registerDiagnostics('browseros-neo', resolveBrowserOSServerBaseUrl)
  const relay = createRecordingsRelay({
    resolveServerBaseUrl: resolveBrowserOSServerBaseUrl,
  })
  const requestResnapshot = (tabId: number) => {
    // Tabs can disappear between recovery detection and message delivery.
    try {
      void chrome.tabs
        .sendMessage(tabId, { type: 'recorder-resnapshot' })
        .catch(() => {})
    } catch {}
  }
  const requestStart = (tabId: number) => {
    try {
      void chrome.tabs
        .sendMessage(tabId, { type: 'recorder-start' })
        .catch(() => {})
    } catch {}
  }
  const requestStop = (tabId: number) => {
    // The tab's session has ended; stop recording it through the cleanup grace.
    try {
      void chrome.tabs
        .sendMessage(tabId, { type: 'recorder-stop' })
        .catch(() => {})
    } catch {}
  }

  const watcher = createActiveTabsWatcher({
    resolveServerBaseUrl: resolveBrowserOSServerBaseUrl,
    onStart: requestStart,
    onStop: requestStop,
  })
  watcher.start()

  relay.onTabRecoveredAfterLoss(requestResnapshot)
  relay.onTabRecordingRetired(requestStop)
  void relay.start().catch((error) => {
    console.warn('[browseros-claw replay] durable outbox startup failed', error)
  })

  chrome.tabs.onRemoved.addListener((tabId) => {
    watcher.forgetTab(tabId)
  })
  chrome.tabs.onUpdated.addListener((_tabId, changeInfo) => {
    if (typeof changeInfo.groupId === 'number' && changeInfo.groupId !== -1) {
      void watcher.syncNow()
    }
  })

  chrome.runtime.onMessage.addListener((message, sender, sendResponse) => {
    const recorderMessage = message as {
      type?: unknown
      ndjson?: unknown
      hasGap?: unknown
    }
    const tabId = sender.tab?.id
    if (recorderMessage.type === 'recorder-ready') {
      if (typeof tabId !== 'number') {
        sendResponse({ record: false })
        return false
      }
      void watcher
        .isTabActive(tabId)
        .then((record) => sendResponse({ record }))
        .catch(() => sendResponse({ record: false }))
      return true
    }

    const documentId = sender.documentId
    if (
      recorderMessage.type !== 'recorder-events' ||
      typeof recorderMessage.ndjson !== 'string' ||
      typeof recorderMessage.hasGap !== 'boolean' ||
      typeof tabId !== 'number' ||
      typeof documentId !== 'string'
    ) {
      return false
    }
    void relay
      .post(tabId, documentId, recorderMessage.ndjson, recorderMessage.hasGap)
      .then(() => sendResponse({ persisted: true }))
      .catch(() => sendResponse({ persisted: false }))
    return true
  })
})
