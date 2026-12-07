/**
 * @license
 * Copyright 2025 BrowserOS
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

export interface RecorderReadyMessage {
  type: 'recorder-ready'
}

export interface RecorderStartMessage {
  type: 'recorder-start'
}

export interface RecorderEventsMessage {
  type: 'recorder-events'
  ndjson: string
  hasGap: boolean
}

export interface RecorderResnapshotMessage {
  type: 'recorder-resnapshot'
}

export interface RecorderStopMessage {
  type: 'recorder-stop'
}

export type RecorderMessage =
  | RecorderReadyMessage
  | RecorderStartMessage
  | RecorderEventsMessage
  | RecorderResnapshotMessage
  | RecorderStopMessage
