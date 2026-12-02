/**
 * RED stub (94-10 Task 2): the signatures the suite is written against, with no behaviour yet.
 * Replaced by the converter in the GREEN commit.
 */
import type { LiteralToScan } from './literalScan'
import type { RecordedRequest } from './wireRecorder'

export interface HarExchange {
  id: number
  request: RecordedRequest
  response: {
    status: number
    headers: [string, string][]
    bodyFile?: string
  }
}

export interface HarDropped {
  otherHost: number
  otherKind: number
  pseudoHeaders: number
}

export interface HarCounts {
  libraryPosts: number
  orderPages: number
  chunks: number
}

export interface HarConversion {
  exchanges: HarExchange[]
  bodies: Record<string, Buffer>
  dropped: HarDropped
  counts: HarCounts
}

export interface WebviewWireKind {
  transport: 'webview'
  method: string
  target: string
  callerHeaders: Record<string, string>
  engineHeaderNames: string[]
  multipartFields?: string[]
  responseStatus: number
}

export const repoRoot = ''

export function convertHar(
  _har: unknown,
  _options: { literals: readonly LiteralToScan[] }
): HarConversion {
  return {
    exchanges: [],
    bodies: {},
    dropped: { otherHost: 0, otherKind: 0, pseudoHeaders: 0 },
    counts: { libraryPosts: 0, orderPages: 0, chunks: 0 }
  }
}

export function reduceDocumentBody(html: string): string {
  return html
}

export function normalizeSyncCase(_dir: string): {
  droppedPosts: number
  reducedDocuments: number
} {
  return { droppedPosts: 0, reducedDocuments: 0 }
}

export function deriveWebviewWireHeaders(
  _exchanges: readonly HarExchange[]
): Record<string, WebviewWireKind> {
  return {}
}

export function writeHarCase(_dir: string, _conversion: HarConversion): void {
  /* stub */
}

export function assertHarOutsideRepo(_harPath: string, _root?: string): void {
  /* stub */
}
