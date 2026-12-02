/**
 * The reply of the install-time native-client gate (`steamsvc_ensure_client_ready`, Phase 90, 90-17). Rust owns the
 * check (Steam installed, `libraryfolders.vdf` present) and sends the guided-setup prompt itself; the two install paths
 * only act on the answer. A transport failure or a reply that is not this shape becomes a plain refusal carrying an
 * `error`, so an install ends as an error and never as a deferral to a setup prompt Rust did not send.
 *
 * Deleted with its two callers (`gameInstall.ts`, `gameInstallDepot.ts`) in Phase 90.1.
 */
export interface ClientReadyReply {
  status: 'ready' | 'needs-install' | 'needs-launch'
  /** Mirrors `status === 'ready'`. */
  ready: boolean
  /** A real error (a non-numeric appId, a failed check): not a deferral to the guided setup. */
  error?: string
}

const UNUSABLE_REPLY = 'The Steam client check returned an unusable reply'

/** Awaits the shim's reply and narrows it; never rejects. */
export async function readClientReady(
  reply: Promise<unknown>
): Promise<ClientReadyReply> {
  let raw: unknown
  try {
    raw = await reply
  } catch {
    return { status: 'needs-install', ready: false, error: UNUSABLE_REPLY }
  }
  if (typeof raw !== 'object' || raw === null) {
    return { status: 'needs-install', ready: false, error: UNUSABLE_REPLY }
  }
  const r = raw as Record<string, unknown>
  if (typeof r.ready !== 'boolean') {
    return { status: 'needs-install', ready: false, error: UNUSABLE_REPLY }
  }
  // A ready client needs no status word; a refused one must say which setup prompt Rust sent.
  if (r.ready) return { status: 'ready', ready: true }
  const status = r.status
  if (status !== 'needs-install' && status !== 'needs-launch') {
    return {
      status: 'needs-install',
      ready: false,
      error: typeof r.error === 'string' ? r.error : UNUSABLE_REPLY
    }
  }
  return {
    status,
    ready: false,
    ...(typeof r.error === 'string' ? { error: r.error } : {})
  }
}
