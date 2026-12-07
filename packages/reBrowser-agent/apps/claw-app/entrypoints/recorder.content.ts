/**
 * @license
 * Copyright 2025 BrowserOS
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

import * as rrweb from 'rrweb'
import { defineContentScript } from 'wxt/utils/define-content-script'
import {
  createRecorderBuffer,
  installRecorderFlushListeners,
  type RecorderBuffer,
  type RecorderMessage,
} from '@/modules/recorder'

/**
 * Installs a lightweight opt-in recorder listener on each main-frame document.
 * `rrweb.record` only runs when the background confirms this tab is claimed by
 * a live agent session, sparing user tabs all DOM serialization overhead.
 */
export default defineContentScript({
  matches: ['<all_urls>'],
  runAt: 'document_start',
  allFrames: false,
  main() {
    type Marked = typeof window & { __browserosClawReplayInstalled?: boolean }
    if ((window as Marked).__browserosClawReplayInstalled) return
    ;(window as Marked).__browserosClawReplayInstalled = true

    let recorderActive = false
    let stopRecording: (() => void) | null = null
    let activeBuffer: RecorderBuffer | null = null

    installRecorderFlushListeners({
      page: window,
      document,
      flush: () => activeBuffer?.flushNow(),
    })

    function stopCurrentRecording(): void {
      recorderActive = false
      if (stopRecording) {
        try {
          stopRecording()
        } catch (error) {
          console.warn('[browseros-claw replay] stop failed', error)
        }
        stopRecording = null
      }
      if (activeBuffer) {
        activeBuffer.close()
        activeBuffer = null
      }
    }

    function startRecording(): void {
      if (recorderActive) return
      const buffer = createRecorderBuffer({
        send(ndjson, hasGap) {
          try {
            void chrome.runtime
              .sendMessage({
                type: 'recorder-events',
                ndjson,
                hasGap,
              } satisfies RecorderMessage)
              .catch((error) => {
                console.warn(
                  '[browseros-claw replay] sendMessage to background failed',
                  error,
                )
              })
          } catch (error) {
            console.warn('[browseros-claw replay] send threw', error)
          }
        },
        warnDropped(count) {
          console.warn(
            '[browseros-claw replay] dropped',
            count,
            'events under buffer pressure',
          )
        },
      })
      activeBuffer = buffer
      try {
        const stop = rrweb.record({
          maskInputOptions: { password: true },
          slimDOMOptions: {
            script: true,
            comment: true,
            headFavicon: true,
            headWhitespace: true,
            headMetaDescKeywords: true,
            headMetaSocial: true,
            headMetaRobots: true,
            headMetaHttpEquiv: true,
            headMetaAuthorship: true,
            headMetaVerification: true,
          },
          inlineImages: false,
          collectFonts: false,
          sampling: {
            mousemove: false,
            scroll: 250,
            media: 500,
            input: 'last',
          },
          recordCanvas: false,
          emit: buffer.emit,
        })
        stopRecording = typeof stop === 'function' ? stop : null
        recorderActive = stopRecording !== null
        if (!recorderActive) buffer.close()
      } catch (error) {
        console.warn('[browseros-claw replay] rrweb.record threw', error)
        buffer.close()
        activeBuffer = null
      }
    }

    chrome.runtime.onMessage.addListener((message) => {
      const recorderMessage = message as { type?: unknown }
      if (recorderMessage.type === 'recorder-start') {
        startRecording()
        return false
      }
      if (recorderMessage.type === 'recorder-resnapshot') {
        if (recorderActive) {
          try {
            rrweb.record.takeFullSnapshot()
          } catch (error) {
            console.warn('[browseros-claw replay] resnapshot failed', error)
          }
        }
        return false
      }
      if (recorderMessage.type === 'recorder-stop') {
        stopCurrentRecording()
        return false
      }
      return false
    })

    try {
      void chrome.runtime
        .sendMessage({ type: 'recorder-ready' } satisfies RecorderMessage)
        .then((response: unknown) => {
          const reply = response as { record?: unknown } | undefined
          if (reply?.record === true) startRecording()
        })
        .catch(() => {})
    } catch {}
  },
})
