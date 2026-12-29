/**
 * Compiled host proof of the forwarded Workshop (SteamUGC) query path: the
 * generated shim methods for UGC 016, 017 and 020 call the generated helper
 * dispatch, which calls a fake libsteam_api with the Mac flat signatures and
 * pack(4) structs (fixtures/ugc_query_*.c). It covers the parts text
 * assertions cannot: the SteamUGCDetails_t repack, element-counted arrays, the
 * SteamUGCQueryCompleted_t call result and the failed completion when the send
 * is refused. Real Mac Steam is not involved.
 *
 * Fake-HOME rule: compile and run use createFakeHomeProfile().childEnv().
 * Nothing here is profile-dependent, so there is no real-profile arm.
 */
import { spawn } from 'node:child_process'
import { readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'

import {
  createFakeHomeProfile,
  type FakeHomeProfile
} from '../testUtils/fakeHomeProfile'
import {
  generateCallbackRegistryC,
  generateDispatchHeader,
  generateShimC,
  WIRE_IN_STRING_MAX_BYTES,
  WIRE_OUT_BUFFER_MAX_BYTES,
  type InterfaceManifestV2
} from '../gen_vtables'

const REPO_ROOT = join(__dirname, '..', '..')
const FIXTURES = join(__dirname, 'fixtures')
const HELPER_DIR = join(REPO_ROOT, 'native', 'steam-bridge', 'helper')

const load = (v: string) =>
  JSON.parse(
    readFileSync(
      join(REPO_ROOT, 'meta', 'sdk', `isteamugc${v}.manifest.json`),
      'utf-8'
    )
  ) as InterfaceManifestV2
const WIRED = ['016', '017', '020'].map(load)

const CASES = [
  'create_user_query',
  'create_all_by_page',
  'create_all_by_cursor',
  'create_details_ids',
  'create_details_null_refused',
  'set_trend_days',
  'tag_group',
  'tag_group_null_refused',
  'tag_group_oversize_refused',
  'send_forwards_handle',
  'send_pending',
  'send_completes',
  'completed_struct',
  'send_io_failure',
  'details_020',
  'details_016',
  'details_017',
  'details_false_untouched',
  'num_tags',
  'tag_text',
  'tag_text_short_buffer',
  'metadata_5000',
  'children_count_is_elements',
  'content_descriptors',
  'statistic_u64',
  'additional_preview',
  'additional_preview_null_name',
  'key_value_tag',
  'release',
  'send_refused_completes',
  'send_transport_down_completes',
  'send_identity_only_completes',
  'refused_text_is_empty',
  'missing_symbol_fails',
  'lock_balanced'
]

type Result = { code: number | null; stdout: string; stderr: string }

function spawnArgv(
  command: string,
  args: string[],
  env: NodeJS.ProcessEnv
): Promise<Result> {
  return new Promise((resolve, reject) => {
    const child = spawn(command, args, {
      stdio: ['ignore', 'pipe', 'pipe'],
      env
    })
    let stdout = ''
    let stderr = ''
    child.stdout?.on('data', (d) => {
      stdout += d.toString()
    })
    child.stderr?.on('data', (d) => {
      stderr += d.toString()
    })
    child.on('error', reject)
    child.on('close', (code) => resolve({ code, stdout, stderr }))
  })
}

/** The generated wire methods of the three manifests, exactly as shipped. */
function shimWireMethods(): string {
  const c = generateShimC(WIRED)
  return WIRED.flatMap((m) =>
    m.methods
      .filter((method) => method.mode === 'wire')
      .map((method) => {
        const at = c.indexOf(`THISCALL vt_${m.interface}_${method.name}(`)
        if (at < 0) throw new Error(`${m.interface}.${method.name} not emitted`)
        return c.slice(
          c.lastIndexOf('\nstatic ', at) + 1,
          c.indexOf('\n}\n', at) + 3
        )
      })
  ).join('\n')
}

describe('Workshop query round trip, shim to helper', () => {
  let profile: FakeHomeProfile
  let skipReason: string | undefined
  let run: Result

  beforeAll(async () => {
    profile = createFakeHomeProfile({ prefix: 'gamelib-ugc-' })
    const { root } = profile
    writeFileSync(join(root, 'gl_ugc_shim.h'), shimWireMethods())
    writeFileSync(join(root, 'gl_ugc_registry.h'), generateCallbackRegistryC())
    writeFileSync(
      join(root, 'gl_ugc_dispatch.h'),
      generateDispatchHeader(WIRED)
    )
    const exe = join(root, 'ugc')
    const args = [
      '-std=gnu11',
      '-Wall',
      '-Werror',
      '-Wno-pointer-sign',
      '-Wno-unused-function',
      '-Wno-unused-variable',
      '-Wno-unused-but-set-variable',
      `-DWIRE_IN_STRING_MAX_BYTES=${WIRE_IN_STRING_MAX_BYTES}`,
      `-DWIRE_OUT_BUFFER_MAX_BYTES=${WIRE_OUT_BUFFER_MAX_BYTES}`,
      '-I',
      root,
      '-I',
      FIXTURES,
      '-I',
      HELPER_DIR,
      '-o',
      exe,
      join(FIXTURES, 'ugc_query_shim.c'),
      join(FIXTURES, 'ugc_query_helper.c')
    ]
    try {
      let cc = await spawnArgv(
        'clang',
        // The dispatch calls every dlsym'd function through a C type of its own.
        ['-fsanitize=address,undefined', '-fno-sanitize=function', ...args],
        profile.childEnv()
      )
      if (cc.code !== 0 && /sanitize|clang_rt/.test(cc.stderr)) {
        console.warn('ugcQueryRoundTrip: sanitizers unavailable')
        cc = await spawnArgv('clang', args, profile.childEnv())
      }
      if (cc.code !== 0) throw new Error(`compile failed:\n${cc.stderr}`)
      run = await spawnArgv(exe, [], profile.childEnv())
    } catch (e) {
      if ((e as NodeJS.ErrnoException).code !== 'ENOENT') throw e
      skipReason = 'clang not found on PATH'
      console.warn(`ugcQueryRoundTrip skipped: ${skipReason}`)
    }
  }, 120_000)

  afterAll(() => {
    profile?.dispose()
  })

  it.each(CASES)('PASS %s', (name) => {
    if (skipReason) return
    expect(run.stdout).toContain(`PASS ${name}\n`)
  })

  it('exits 0 with no FAIL line and no sanitizer report', () => {
    if (skipReason) return
    expect(run.stdout).not.toContain('FAIL')
    expect(run.stderr).toBe('')
    expect(run.code).toBe(0)
  })
})

describe('Workshop methods outside the query path stay stubbed', () => {
  const QUERY =
    /^(CreateQuery|SendQuery|GetQuery|ReleaseQuery|AddRequired|AddExcluded|SetReturn|Set(Language|AllowCachedResponse|AdminQuery|CloudFileNameFilter|MatchAnyTag|SearchText|RankedByTrendDays|TimeCreatedDateRange|TimeUpdatedDateRange)$|Get(NumSupportedGameVersions|SupportedGameVersionData)$)/

  it.each(WIRED)('$interface wires exactly the query methods', (m) => {
    expect(
      m.methods.filter((x) => x.mode === 'wire').map((x) => x.name)
    ).toEqual(m.methods.map((x) => x.name).filter((n) => QUERY.test(n)))
  })

  it.each(['007', '010', '013'])('UGC %s wires nothing', (v) => {
    expect(load(v).methods.filter((x) => x.mode === 'wire')).toEqual([])
  })
})
