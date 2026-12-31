import { readFileSync, readdirSync } from 'fs'
import { join } from 'path'

import {
  bareAccessorName,
  hasGameServerFlatStub,
  cfgFamilyName,
  computeRetN,
  computeWireTableHash,
  generateDefFile,
  generateDispatchHeader,
  HELPER_ACCESSOR_PROBE_HEADROOM,
  helperAccessorProbe,
  generateShimC,
  generateShimTablesRs,
  servedInterfaceRows,
  SHIM_TABLES_RS_PATH,
  emitX86NullObjects,
  emitFlatExports,
  flatMethodName,
  LIFECYCLE_NOOP_EXPORTS,
  MANUAL_DISPATCH_EXPORT_BODIES,
  LEGACY_CSTEAMWORKS_X64_EXPORTS,
  X86_SOURCE_ENGINE_EXPORTS,
  isSretReturn,
  isRaxStructSize,
  isHiddenPointerFlatReturn,
  isStringReturn,
  is64BitRegisterReturn,
  paramWidth,
  toVersionedAccessorSuffix,
  validateManifest,
  FLAT_EXPORTS_SUPERSET,
  generateCallbackRegistryC,
  CALLBACK_DRAIN_RESP_MAX_BYTES,
  CALLBACK_HELD_MAX_BYTES,
  CALLBACK_RELAY_TABLE,
  CALL_RESULT_TABLE,
  CALL_RESULT_DRAIN_RESP_MAX_BYTES,
  CALL_RESULT_REGISTRY_CAPACITY,
  CALL_RESULT_HELD_SLOTS,
  CALL_RESULT_HELD_EXPIRY_MS,
  GAMESERVER_FLAT_STUBS,
  MODERN_LOOKUP_FLAT_EXPORTS,
  STRING_RETURN_BUF_BYTES,
  STRING_RETURN_WIRE_BYTES,
  DISPATCH_STRING_RETURN_MAX_BYTES,
  emitStringReturnDecode,
  emitStringReturnEncodeLines,
  WIRE_LAYOUT_DOC,
  WIRE_LARGE_MAX_BYTES,
  WIRE_IN_BUFFER_MAX_BYTES,
  SHIM_LOCAL_BODIES,
  computeDispatchRespScratchBytes,
  BRIDGE_DISPATCH_RESP_SCRATCH_BYTES,
  X64_NULL_OBJECT_SLOTS,
  type MethodSignature,
  type ParamSignature,
  type InterfaceManifestV2,
  type NullSretInventory
} from '../gen_vtables'
import {
  CALLBACK_LAYOUTS,
  MSVC_CCALLBACKBASE_OFFSETS,
  MSVC_CCALLBACKBASE_VSLOT_RUN_1ARG,
  MSVC_CCALLBACKBASE_VSLOT_RUN_3ARG,
  USER_STATS_RECEIVED_LAYOUT
} from '../msvcCallbackLayout'
import { CONTROL_SLOT } from '../testUtils/steamBridgeHelperWire'
import { at, defined, group } from './fixtures/indexed'

const SDK_DIR = join(__dirname, '..', 'sdk')
const FIXTURE_DIR = join(__dirname, 'fixtures')

const isteamuser: InterfaceManifestV2 = JSON.parse(
  readFileSync(join(SDK_DIR, 'isteamuser.manifest.json'), 'utf-8')
)
const isteamfriends: InterfaceManifestV2 = JSON.parse(
  readFileSync(join(SDK_DIR, 'isteamfriends.manifest.json'), 'utf-8')
)
const abiExercise: InterfaceManifestV2 = JSON.parse(
  readFileSync(join(FIXTURE_DIR, 'abi-exercise.manifest.json'), 'utf-8')
)

function loadAllManifests(): InterfaceManifestV2[] {
  return readdirSync(SDK_DIR)
    .filter((f) => f.endsWith('.manifest.json'))
    .map((f) => JSON.parse(readFileSync(join(SDK_DIR, f), 'utf-8')))
    .filter((m) => m.schemaVersion === 2 && m.family)
}

const real = loadAllManifests()
const realInventory = JSON.parse(
  readFileSync(
    join(__dirname, '..', 'sdk', 'x64-null-sret-inventory.json'),
    'utf-8'
  )
) as NullSretInventory

// Names retired by D-20 (56-14). Built by concatenation so the repo-wide
// absence grep over src/meta/native finds only live code, not these pins.
const RETIRED_ENTRY = 'GameLibBridge_' + 'CreateInterface'
const RETIRED_FLAG = 'g_bridge_steamstub' + '_path_active'
const RETIRED_SLOT_DEFINE = 'BRIDGE_CONTROL_SLOT_' + 'CREATE_INTERFACE'

describe('gen_vtables', () => {
  describe('manifest inputs (D-09 -- never a vendored Valve .h)', () => {
    it('the generator source only references meta/sdk, never a .h include', () => {
      const generatorSource = readFileSync(
        join(__dirname, '..', 'gen_vtables.ts'),
        'utf-8'
      )
      expect(generatorSource).toContain("'meta', 'sdk'")
      expect(generatorSource).not.toMatch(/isteamuser\.h/)
      expect(generatorSource).not.toMatch(/isteamfriends\.h/)
      expect(generatorSource).not.toMatch(/#include\s+"[^"]+\.h"/)
    })

    it('loads every *.manifest.json in meta/sdk via a directory listing, not two literal loads', () => {
      const generatorSource = readFileSync(
        join(__dirname, '..', 'gen_vtables.ts'),
        'utf-8'
      )
      expect(generatorSource).not.toMatch(
        /loadManifest\(\s*['"]isteamuser\.manifest\.json['"]\s*\)/
      )
      expect(generatorSource).toContain('readdirSync')
    })

    it('no production manifest under meta/sdk/ contains a method whose name ends in _TESTONLY', () => {
      const manifestFiles = readdirSync(SDK_DIR).filter((f) =>
        f.endsWith('.manifest.json')
      )
      for (const file of manifestFiles) {
        const manifest: InterfaceManifestV2 = JSON.parse(
          readFileSync(join(SDK_DIR, file), 'utf-8')
        )
        const testonly = manifest.methods.filter((m) =>
          m.name.endsWith('_TESTONLY')
        )
        expect(testonly).toEqual([])
      }
    })
  })

  describe('computeRetN (Pattern 2 / Pitfall 2 -- per-slot stack cleanup), now returnKind-driven', () => {
    it('a zero-arg slot (GetHSteamUser) emits ret 0', () => {
      const method = isteamuser.methods.find((m) => m.name === 'GetHSteamUser')!
      expect(computeRetN(method)).toBe(0)
    })

    it('a two-int-param slot (fixture) emits ret 8', () => {
      const method = abiExercise.methods.find(
        (m) => m.name === 'SetTwoIntTest_TESTONLY'
      )!
      expect(computeRetN(method)).toBe(8)
    })

    it('a single-uint64-param slot (fixture) emits ret 8 (distinct mechanism from the two-int case)', () => {
      const method = abiExercise.methods.find(
        (m) => m.name === 'SetUint64Test_TESTONLY'
      )!
      expect(paramWidth('uint64')).toBe(8)
      expect(computeRetN(method)).toBe(8)
    })

    it('a class return (structSize > 8) adds 4 bytes for the hidden return pointer', () => {
      const method = abiExercise.methods.find(
        (m) => m.name === 'GetUserStatsSummary_TESTONLY'
      )!
      expect(isSretReturn(method)).toBe(true)
      expect(computeRetN(method)).toBe(4) // 0 real params + 4-byte hidden sret pointer
    })

    it('GetSteamID (CSteamID, returnKind class, structSize 8) computes ret 4 -- a hidden pointer, not an 8-byte register return', () => {
      const method = isteamuser.methods.find((m) => m.name === 'GetSteamID')!
      expect(isSretReturn(method)).toBe(true)
      expect(computeRetN(method)).toBe(4)
    })
  })

  describe('slot-order preservation (manifest declaration order 1:1)', () => {
    it('slot 2 in the ISteamUser manifest is GetSteamID', () => {
      const slot2 = isteamuser.methods.find((m) => m.slot === 2)
      expect(slot2?.name).toBe('GetSteamID')
    })

    it('the identity marker keepalive is a volatile POINTER object (survives -O2)', () => {
      // Regression found by quick 261023-tyf: at -O2 a pointer-to-volatile
      // local is dead and gets deleted, taking the GameLibSteamBridgeShim/2
      // string out of both DLLs (measured: 0 occurrences). A store to a
      // volatile pointer object has to be emitted.
      const c = generateShimC([isteamuser, isteamfriends])
      expect(c).toContain(
        'const char *volatile gamelib_marker_keepalive = g_gamelib_shim_marker;'
      )
      expect(c).not.toContain('volatile const char *gamelib_marker_keepalive')
    })

    it('the generated vtable array lists GetHSteamUser, BLoggedOn, GetSteamID in that order', () => {
      const c = generateShimC([isteamuser, isteamfriends])
      const arrayMatch = c.match(
        /static vfn g_steamuser023_vtbl\[\d+\] = \{([\s\S]*?)\};/
      )
      expect(arrayMatch).not.toBeNull()
      const arrayBody = group(arrayMatch, 1, 'vtable array')
      const idxHSteamUser = arrayBody.indexOf('vt_SteamUser023_GetHSteamUser')
      const idxLoggedOn = arrayBody.indexOf('vt_SteamUser023_BLoggedOn')
      const idxSteamID = arrayBody.indexOf('vt_SteamUser023_GetSteamID')
      expect(idxHSteamUser).toBeGreaterThanOrEqual(0)
      expect(idxLoggedOn).toBeGreaterThan(idxHSteamUser)
      expect(idxSteamID).toBeGreaterThan(idxLoggedOn)
    })
  })

  // Planner finding (2026-10-17, VERIFIED against Proton proton_9.0
  // lsteamclient/winISteamUser.c): `CSteamID * __thiscall
  // winISteamUser_SteamUser016_GetSteamID(struct w_steam_iface *_this,
  // CSteamID *_ret)` -- the hidden return pointer travels as the FIRST stack
  // argument after `this` (DEFINE_THISCALL_WRAPPER wrapper size 8, i.e. ret
  // 4 after accounting for the implicit `this`), and the callee RETURNS that
  // same pointer. The previous EDX:EAX register-return stub mis-handled this
  // convention entirely -- this describe block replaces that defect's test.
  describe('GetSteamID: MSVC class-return ABI fix (SRET, not EDX:EAX)', () => {
    it('is64BitRegisterReturn is FALSE for GetSteamID -- it is a class return, not a register return', () => {
      const method = isteamuser.methods.find((m) => m.name === 'GetSteamID')!
      expect(is64BitRegisterReturn(method)).toBe(false)
      expect(isSretReturn(method)).toBe(true)
    })

    it('the generated stub takes a hidden sretOut pointer, returns void *, and returns sretOut (Proton-verified convention)', () => {
      const c = generateShimC([isteamuser, isteamfriends])
      expect(c).toContain(
        'static void * THISCALL vt_SteamUser023_GetSteamID(void *self, void *sretOut) {'
      )
      expect(c).toContain('memcpy(sretOut, retbuf, 8);')
      expect(c).toContain('return sretOut;')
      // The old defect signature must be fully gone.
      expect(c).not.toMatch(
        /static uint64_t __attribute__\(\(thiscall\)\) vt_SteamUser023_GetSteamID/
      )
    })
  })

  describe('sret path is generated and distinct from the register-return path', () => {
    it('a sret stub (fixture) takes a hidden sretOut pointer, returns void *, and returns sretOut', () => {
      const c = generateShimC([abiExercise])
      expect(c).toContain(
        'static void * THISCALL vt_AbiExercise001_GetUserStatsSummary_TESTONLY(void *self, void *sretOut) {'
      )
      expect(c).toContain('memcpy(sretOut, retbuf, 16);')
      expect(c).toContain('return sretOut;')
    })

    it('a register-return stub (GetHSteamUser) has no sretOut parameter', () => {
      const c = generateShimC([isteamuser, isteamfriends])
      const stubMatch = c.match(/vt_SteamUser023_GetHSteamUser\(void \*self\)/)
      expect(stubMatch).not.toBeNull()
    })
  })

  describe('per-slot ret N annotations present in generated source (Pitfall 2 auditability)', () => {
    // 51-11: isteamuser.manifest.json is now Proton-extracted (complete,
    // all 33 real SteamUser023 slots) rather than hand-authored -- the
    // extractor's classifyProtonReturn() reports GetHSteamUser's real C
    // return type (`int32_t`) as "int32", not the old hand-picked semantic
    // label "HSteamUser". Both map to the same 4-byte register return
    // (cType('int32') -> int32_t, cType('HSteamUser') -> uint32_t); only
    // the display string in this generated comment changed.
    it('contains "ret 0" for the zero-arg slot', () => {
      const c = generateShimC([isteamuser, isteamfriends])
      expect(c).toMatch(/GetHSteamUser\([^)]*\) -> int32 \| __thiscall ret 0/)
    })

    it('contains "ret 4 (SRET" for GetSteamID', () => {
      const c = generateShimC([isteamuser, isteamfriends])
      expect(c).toMatch(
        /GetSteamID\([^)]*\) -> CSteamID \| __thiscall ret 4 \(SRET/
      )
    })

    it('contains "ret 8" for the two-int-param slot and the uint64-param slot (fixture)', () => {
      const c = generateShimC([abiExercise])
      expect(c).toMatch(
        /SetTwoIntTest_TESTONLY\([^)]*\) -> void \| __thiscall ret 8/
      )
      expect(c).toMatch(
        /SetUint64Test_TESTONLY\([^)]*\) -> void \| __thiscall ret 8/
      )
    })
  })

  describe('wire marshaling uses the Pattern 3 frame (interface ordinal + slot index)', () => {
    it('every bridge_transact call site is keyed by the manifest ordinal + slot, never a hand-different layout', () => {
      const c = generateShimC([isteamuser, isteamfriends])
      // ISteamUser ordinal=1: GetSteamID is slot 2
      expect(c).toContain('bridge_transact(1, 2, argbuf')
      // ISteamFriends ordinal=2: GetPersonaName is slot 0
      expect(c).toContain('bridge_transact(2, 0, argbuf')
    })

    it('the request frame packs [len][request_id][ordinal][slot][argblob] per 24-RESEARCH.md Pattern 3', () => {
      const c = generateShimC([isteamuser, isteamfriends])
      expect(c).toContain('uint32_t frameLen = 4 + 2 + 2 + argLen')
      expect(c).toContain('memcpy(header + 8, &ordinal, 2)')
      expect(c).toContain('memcpy(header + 10, &slot, 2)')
    })
  })

  describe('.def flat-export coverage (acceptance-set superset, R3 finding #9)', () => {
    it('exports SteamAPI_Init, SteamAPI_Shutdown, SteamAPI_RunCallbacks', () => {
      const def = generateDefFile([isteamuser, isteamfriends])
      expect(def).toContain('SteamAPI_Init')
      expect(def).toContain('SteamAPI_Shutdown')
      expect(def).toContain('SteamAPI_RunCallbacks')
    })

    it('exports the versioned flat accessors for both pinned interfaces', () => {
      const def = generateDefFile([isteamuser, isteamfriends])
      expect(def).toContain('SteamAPI_SteamUser_v023')
      expect(def).toContain('SteamAPI_SteamFriends_v018')
    })

    it('starts with the LIBRARY steam_api / EXPORTS header the PE linker expects', () => {
      const def = generateDefFile([isteamuser, isteamfriends])
      expect(def.startsWith('LIBRARY steam_api\nEXPORTS\n')).toBe(true)
    })
  })

  describe('toVersionedAccessorSuffix', () => {
    it('converts SteamUser023 -> SteamUser_v023', () => {
      expect(toVersionedAccessorSuffix('SteamUser023')).toBe('SteamUser_v023')
    })

    it('converts SteamFriends018 -> SteamFriends_v018', () => {
      expect(toVersionedAccessorSuffix('SteamFriends018')).toBe(
        'SteamFriends_v018'
      )
    })
  })

  describe('FLAT_EXPORTS_SUPERSET', () => {
    it('covers every symbol Avernum 4 (spike 007) and Hoard (spike 008) import', () => {
      const avernumImports = ['SteamAPI_Init', 'SteamAPI_Shutdown']
      const hoardImports = [
        'SteamAPI_Init',
        'SteamAPI_RestartAppIfNecessary',
        'SteamAPI_RunCallbacks',
        'SteamAPI_RegisterCallback',
        'SteamAPI_UnregisterCallback',
        'SteamAPI_RegisterCallResult',
        'SteamAPI_UnregisterCallResult'
      ]
      for (const symbol of [...avernumImports, ...hoardImports]) {
        expect(FLAT_EXPORTS_SUPERSET).toContain(symbol)
      }
    })
  })

  // 24-CR-01 (fixed in 1e744d204): the defect routed a `const char*` return
  // through the generic register-return path, which memcpy'd a 4-byte wire
  // value into a pointer and returned it -- a pointer into the bridge helper's
  // address space. These tests pin BOTH the generator and the committed
  // artifact, because the shim is compiled from the committed .c
  // (`buildShimCompileArgv`).
  describe('string-return marshaling (24-CR-01 -- GetPersonaName shim-owned buffer)', () => {
    const SHIM_C_PATH = join(
      __dirname,
      '..',
      '..',
      'native',
      'steam-bridge',
      'generated',
      'steam_api_shim.c'
    )

    // 51-11: isteamfriends.manifest.json is now Proton-extracted and
    // complete (78 real SteamFriends018 slots), so many OTHER methods
    // (GetFriendPersonaName, GetClanName, ...) are also genuinely
    // const-char*-returning -- the pin narrows to "GetPersonaName is
    // among them" rather than "is the only one", which was only ever true
    // of the old hand-authored 1-method partial manifest.
    it('24-CR-01: isStringReturn classifies GetPersonaName as a string return, across both pinned manifests', () => {
      const methods = [...isteamuser.methods, ...isteamfriends.methods]
      expect(methods.filter(isStringReturn).map((m) => m.name)).toContain(
        'GetPersonaName'
      )
    })

    it('24-CR-01 (fixture): a const char* PARAMETER is not a string return', () => {
      const setName = abiExercise.methods.find(
        (m) => m.name === 'SetPersonaNameTest_TESTONLY'
      )
      expect(setName).toBeDefined()
      expect(isStringReturn(setName!)).toBe(false)
    })

    it('24-CR-01: STRING_RETURN_BUF_BYTES leaves headroom over k_cchPersonaNameMax (128 incl. NUL) and is emitted verbatim as the shim #define', () => {
      expect(STRING_RETURN_BUF_BYTES).toBeGreaterThanOrEqual(128)
      const source = generateShimC([isteamuser, isteamfriends])
      expect(source).toContain(
        `#define STRING_RETURN_BUF_BYTES ${STRING_RETURN_BUF_BYTES}`
      )
    })

    it.each<[string, () => string]>([
      [
        'generateShimC output',
        () => generateShimC([isteamuser, isteamfriends])
      ],
      [
        'committed native/steam-bridge/generated/steam_api_shim.c',
        () => readFileSync(SHIM_C_PATH, 'utf-8')
      ]
    ])(
      '24-CR-01 (%s): GetPersonaName copies the wire bytes into a shim-owned static buffer and returns a pointer into it, never a wire-received pointer value',
      (_label, getSource) => {
        const source = getSource()
        const stub = source.match(
          /vt_SteamFriends018_GetPersonaName\(void \*self\) \{[\s\S]*?\n\}/
        )
        expect(stub).not.toBeNull()
        const body = stub![0]

        // The defect signature.
        expect(body).not.toContain('retbuf[4]')
        expect(body).not.toContain('memcpy(&ret, retbuf')

        // The shim-owned-buffer copy-and-return.
        expect(body).toContain('uint8_t retbuf[STRING_RETURN_WIRE_BYTES]')
        expect(body).toContain(
          "vt_SteamFriends018_GetPersonaName_buf[0] = '\\0';"
        )
        expect(body).toContain(
          emitStringReturnDecode('vt_SteamFriends018_GetPersonaName_buf')
        )
        expect(body).not.toContain('_buf, retbuf, retlen)')
        expect(body).toContain('return vt_SteamFriends018_GetPersonaName_buf;')

        expect(source).toContain(
          'static char vt_SteamFriends018_GetPersonaName_buf[STRING_RETURN_BUF_BYTES];'
        )
        const define = source.match(/^#define STRING_RETURN_BUF_BYTES (\d+)$/m)
        expect(define).not.toBeNull()
        expect(Number(define![1])).toBeGreaterThanOrEqual(128)
      }
    )
  })

  describe('quick 261026-qvc: GetFriendPersonaName wire (by-value CSteamID, shim-owned string buffer)', () => {
    const SHIM_C = join(
      __dirname,
      '..',
      '..',
      'native',
      'steam-bridge',
      'generated',
      'steam_api_shim.c'
    )
    const cases: Array<[string, number, number]> = [
      ['SteamFriends018', 2, 6],
      ['SteamFriends011', 4, 7],
      ['SteamFriends013', 8, 7],
      ['SteamFriends015', 18, 7],
      ['SteamFriends017', 28, 7]
    ]

    it.each<[string, () => string]>([
      ['generateShimC output', () => generateShimC(loadAllManifests())],
      ['committed steam_api_shim.c', () => readFileSync(SHIM_C, 'utf-8')]
    ])('(%s) every served SteamFriends version transacts', (_l, getSource) => {
      const source = getSource()
      for (const [iface, ordinal, slot] of cases) {
        const fn = `vt_${iface}_GetFriendPersonaName`
        const m = source.match(
          new RegExp(
            `${fn}\\(void \\*self, uint64_t steamIDFriend\\) \\{[\\s\\S]*?\\n\\}`
          )
        )
        expect(m).not.toBeNull()
        const body = m![0]
        expect(body).not.toContain('dummy0')
        expect(body).toContain(
          'memcpy(argbuf + argOff, &steamIDFriend, 8); argOff += 8;'
        )
        expect(body).toContain(
          `bridge_transact(${ordinal}, ${slot}, argbuf, argOff, retbuf, sizeof(retbuf), &retlen)`
        )
        expect(body).toContain('uint8_t retbuf[STRING_RETURN_WIRE_BYTES]')
        expect(body).toContain(emitStringReturnDecode(`${fn}_buf`))
        expect(body).not.toContain('_buf, retbuf, retlen)')
        expect(body).toContain(`return ${fn}_buf;`)
        expect(source).toContain(
          `static char ${fn}_buf[STRING_RETURN_BUF_BYTES];`
        )
      }
      expect(source).not.toMatch(
        /\/\/[^\n]*SteamFriends018[^\n]*GetFriendPersonaName\b[^\n]*\(STUB\)/
      )
    })

    it('dispatch header: typed flat fn, bounded 8-byte read, string encode, no value logging', () => {
      const dispatch = generateDispatchHeader(loadAllManifests())
      expect(dispatch).toContain(
        'dlsym(dylibHandle, "SteamAPI_ISteamFriends_GetFriendPersonaName")'
      )
      expect(dispatch).toContain(
        'typedef const char * (*BDFlatFn_SteamFriends018_GetFriendPersonaName_t)(void *, uint64_t);'
      )
      const caseBody = dispatch.match(
        /SteamFriends018\.GetFriendPersonaName\n([\s\S]*?)\n {4}\}/
      )
      expect(caseBody).not.toBeNull()
      const body = group(caseBody, 1, 'case body')
      expect(body).toMatch(/uint64_t arg_steamIDFriend;/)
      expect(body).toMatch(/memcpy\(&arg_steamIDFriend, arg \+ \w+, 8\)/)
      expect(body).toMatch(/argLen < [^)]*8/)
      expect(body).toContain('if (strLen > 255) strLen = 255;')
      expect(body).toContain('memcpy(resp + 4, result, strLen);')
      // CALL log names only the method (T-qvc-02)
      for (const line of body.split('\n').filter((l) => l.includes('logts('))) {
        expect(line).not.toContain('arg_steamIDFriend')
        expect(line).not.toContain('result')
      }
    })
  })

  describe('validateManifest', () => {
    const base: InterfaceManifestV2 = {
      schemaVersion: 2,
      interface: 'TestIface001',
      family: 'TestIface',
      ordinal: 100,
      arches: ['x86'],
      mode: 'wire',
      complete: true,
      source: { kind: 'synthetic', ref: 'unit test', file: 'n/a' },
      methods: [
        {
          slot: 0,
          name: 'DoThing',
          returns: 'int32',
          returnKind: 'int32',
          stackBytes: 0,
          params: []
        }
      ]
    }

    it('a valid manifest has no errors', () => {
      expect(validateManifest(base)).toEqual([])
    })

    it('flags ordinal 0', () => {
      const errors = validateManifest({ ...base, ordinal: 0 })
      expect(errors.some((e) => /ordinal/i.test(e))).toBe(true)
    })

    it('flags ordinal 0xFFFF (reserved for CONTROL)', () => {
      const errors = validateManifest({ ...base, ordinal: 0xffff })
      expect(errors.some((e) => /ordinal/i.test(e))).toBe(true)
    })

    it('flags a duplicate ordinal across manifests', () => {
      const other: InterfaceManifestV2 = { ...base, interface: 'OtherIface001' }
      const errors = validateManifest(base, [base, other])
      expect(errors.some((e) => /duplicate ordinal/i.test(e))).toBe(true)
    })

    it('flags a slot gap when complete is true', () => {
      const withGap: InterfaceManifestV2 = {
        ...base,
        methods: [
          { ...at(base.methods, 0, 'base.methods'), slot: 0 },
          { ...at(base.methods, 0, 'base.methods'), slot: 2, name: 'Other' }
        ]
      }
      const errors = validateManifest(withGap)
      expect(errors.some((e) => /slot gap/i.test(e))).toBe(true)
    })

    it('does NOT flag a slot gap when complete is false', () => {
      const withGap: InterfaceManifestV2 = {
        ...base,
        complete: false,
        methods: [
          { ...at(base.methods, 0, 'base.methods'), slot: 0 },
          { ...at(base.methods, 0, 'base.methods'), slot: 2, name: 'Other' }
        ]
      }
      expect(validateManifest(withGap)).toEqual([])
    })

    it('flags a wire method whose computeRetN does not match stackBytes', () => {
      const bad: InterfaceManifestV2 = {
        ...base,
        methods: [{ ...at(base.methods, 0, 'base.methods'), stackBytes: 4 }]
      }
      const errors = validateManifest(bad)
      expect(errors.some((e) => /computeRetN|stackBytes/i.test(e))).toBe(true)
    })

    it('flags an unknown returnKind', () => {
      const bad: InterfaceManifestV2 = {
        ...base,
        methods: [
          {
            ...at(base.methods, 0, 'base.methods'),
            returnKind: 'nonsense' as never
          }
        ]
      }
      const errors = validateManifest(bad)
      expect(errors.some((e) => /returnKind/i.test(e))).toBe(true)
    })

    it('flags a class return without structSize', () => {
      const bad: InterfaceManifestV2 = {
        ...base,
        methods: [
          {
            ...at(base.methods, 0, 'base.methods'),
            returnKind: 'class',
            stackBytes: 4
          }
        ]
      }
      const errors = validateManifest(bad)
      expect(errors.some((e) => /structSize/i.test(e))).toBe(true)
    })

    it('flags a _TESTONLY method name', () => {
      const bad: InterfaceManifestV2 = {
        ...base,
        methods: [
          { ...at(base.methods, 0, 'base.methods'), name: 'DoThing_TESTONLY' }
        ]
      }
      const errors = validateManifest(bad)
      expect(errors.some((e) => /_TESTONLY/.test(e))).toBe(true)
    })

    it('every committed meta/sdk manifest validates clean (no cross-manifest duplicates either)', () => {
      const manifestFiles = readdirSync(SDK_DIR).filter((f) =>
        f.endsWith('.manifest.json')
      )
      const manifests: InterfaceManifestV2[] = manifestFiles.map((f) =>
        JSON.parse(readFileSync(join(SDK_DIR, f), 'utf-8'))
      )
      for (const manifest of manifests) {
        expect(validateManifest(manifest, manifests)).toEqual([])
      }
    })

    // 51-11 Task 3: the enforced completeness gate -- every production
    // manifest under meta/sdk/ must declare every real slot of its
    // interface version (never a partial/placeholder manifest committed
    // to the repo). Separate from the "validates clean" test above
    // because `complete: false` is not itself a validateManifest error
    // (it only SKIPS the slot-gap check) -- this test is the one place
    // that refuses a manifest for being incomplete, not merely internally
    // consistent.
    it('every committed meta/sdk manifest has complete: true', () => {
      const manifestFiles = readdirSync(SDK_DIR).filter((f) =>
        f.endsWith('.manifest.json')
      )
      expect(manifestFiles.length).toBeGreaterThan(0)
      for (const file of manifestFiles) {
        const manifest: InterfaceManifestV2 = JSON.parse(
          readFileSync(join(SDK_DIR, file), 'utf-8')
        )
        expect({ file, complete: manifest.complete }).toEqual({
          file,
          complete: true
        })
      }
    })
  })

  describe('stub emission from stackBytes (51-06 Task 2)', () => {
    const stubManifest: InterfaceManifestV2 = {
      schemaVersion: 2,
      interface: 'StubExercise001',
      family: 'StubExercise',
      ordinal: 101,
      arches: ['x86'],
      mode: 'stub',
      complete: true,
      source: { kind: 'synthetic', ref: 'unit test', file: 'n/a' },
      methods: [
        {
          slot: 0,
          name: 'StubThreeDummies',
          returns: 'void',
          returnKind: 'void',
          stackBytes: 12,
          params: []
        },
        {
          slot: 1,
          name: 'StubClassReturn',
          returns: 'SomeStruct_t',
          returnKind: 'class',
          structSize: 16,
          stackBytes: 8,
          params: []
        },
        {
          slot: 2,
          name: 'StubInt64Return',
          returns: 'int64',
          returnKind: 'int64',
          stackBytes: 0,
          params: []
        }
      ]
    }

    it('a stub method with stackBytes 12 takes self + three uint32_t dummies and never calls bridge_transact', () => {
      const c = generateShimC([stubManifest])
      const stub = c.match(
        /static void THISCALL vt_StubExercise001_StubThreeDummies\([^{]*\) \{[\s\S]*?\n\}/
      )
      expect(stub).not.toBeNull()
      expect(stub![0]).toContain(
        'void *self, uint32_t dummy0, uint32_t dummy1, uint32_t dummy2'
      )
      expect(stub![0]).not.toContain('bridge_transact')
    })

    it('a stub with a class return takes the real sretOut pointer (not a dummy) plus one dummy for the remaining stackBytes, and zero-fills it', () => {
      const c = generateShimC([stubManifest])
      const stub = c.match(
        /static void \* THISCALL vt_StubExercise001_StubClassReturn\([^{]*\) \{[\s\S]*?\n\}/
      )
      expect(stub).not.toBeNull()
      expect(stub![0]).toContain('void *self, void *sretOut, uint32_t dummy0')
      expect(stub![0]).toContain('memset(sretOut, 0, 16);')
      expect(stub![0]).toContain('return sretOut;')
      expect(stub![0]).not.toContain('bridge_transact')
    })

    it('a stub with an int64 return returns 0LL, never calling bridge_transact', () => {
      const c = generateShimC([stubManifest])
      const stub = c.match(
        /static int64_t THISCALL vt_StubExercise001_StubInt64Return\([^{]*\) \{[\s\S]*?\n\}/
      )
      expect(stub).not.toBeNull()
      expect(stub![0]).toContain('return 0LL;')
      expect(stub![0]).not.toContain('bridge_transact')
    })
  })

  describe('bareAccessorName (51-06 Task 2)', () => {
    it('leaves a normal family name unchanged', () => {
      expect(bareAccessorName('SteamUser')).toBe('SteamUser')
      expect(bareAccessorName('SteamFriends')).toBe('SteamFriends')
    })

    it('keeps the Proton/export spelling (lowercase m) unchanged', () => {
      expect(bareAccessorName('SteamMatchmaking')).toBe('SteamMatchmaking')
      expect(bareAccessorName('SteamMatchmakingServers')).toBe(
        'SteamMatchmakingServers'
      )
    })
  })

  describe('cfgFamilyName (CR-02)', () => {
    it('maps the manifest spelling to the backend cfg spelling', () => {
      expect(cfgFamilyName('SteamMatchmaking')).toBe('SteamMatchMaking')
      expect(cfgFamilyName('SteamMatchmakingServers')).toBe(
        'SteamMatchMakingServers'
      )
      expect(cfgFamilyName('SteamUser')).toBe('SteamUser')
    })

    it('generated C looks matchmaking up under the cfg spelling, exports under the real spelling', () => {
      const mm = loadAllManifests().filter((m) =>
        /^SteamMatchmaking(Servers)?$/.test(m.family)
      )
      expect(mm.length).toBeGreaterThanOrEqual(2)
      const c = generateShimC(mm)
      expect(c).toContain('{ "SteamMatchMaking009", "SteamMatchMaking",')
      expect(c).toContain(
        '{ "SteamMatchMakingServers002", "SteamMatchMakingServers",'
      )
      expect(c).toMatch(
        /void \*SteamMatchmaking\(void\) \{\n {2}return resolve_bare_iface\("SteamMatchMaking"\);/
      )
      expect(c).toMatch(
        /void \*SteamMatchmakingServers\(void\) \{\n {2}return resolve_bare_iface\("SteamMatchMakingServers"\);/
      )
      expect(c).not.toContain('resolve_bare_iface("SteamMatchmaking")')
    })
  })

  describe('family spelling pin across manifest / backend cfg / served map (CR-02)', () => {
    // The pin reads the Rust sources as text: BARE_ACCESSOR_FAMILY from the bridge crate's coverage.rs and the
    // served rows of each arch from the generated shim_tables.rs (95-14: the TS tables are gone, the Rust ones
    // are the only source).
    const BRIDGE_CRATE_SRC = join(
      __dirname,
      '..',
      '..',
      'src-tauri',
      'crates',
      'gamelib-steambridge',
      'src'
    )

    /** The text between `pub const <name>:` and the closing `];` of its literal. */
    function rustConstBody(source: string, name: string): string {
      const start = source.indexOf(`pub const ${name}:`)
      if (start === -1) throw new Error(`${name} not found in the Rust source`)
      const open = source.indexOf('= &[', start)
      const end = source.indexOf('\n];', open)
      if (open === -1 || end === -1) {
        throw new Error(`${name}: the literal has no closing "];"`)
      }
      return source.slice(open, end)
    }

    function readBareAccessorFamily(): Record<string, string> {
      const body = rustConstBody(
        readFileSync(join(BRIDGE_CRATE_SRC, 'coverage.rs'), 'utf-8'),
        'BARE_ACCESSOR_FAMILY'
      )
      const map: Record<string, string> = {}
      for (const m of body.matchAll(/\(\s*"([^"]+)",\s*"([^"]+)"\s*,?\s*\)/g)) {
        map[defined(m[1], 'accessor')] = defined(m[2], 'family')
      }
      return map
    }

    function readServedFamilies(name: string): Map<string, string> {
      const body = rustConstBody(
        readFileSync(join(BRIDGE_CRATE_SRC, 'shim_tables.rs'), 'utf-8'),
        name
      )
      const map = new Map<string, string>()
      for (const m of body.matchAll(
        /\(\s*"([^"]+)",\s*"([^"]+)",\s*ServedMode::(?:Wire|Stub),?\s*\)/g
      )) {
        map.set(defined(m[1], 'version'), defined(m[2], 'family'))
      }
      return map
    }

    const BARE_ACCESSOR_FAMILY = readBareAccessorFamily()
    const SERVED_MAPS = [
      readServedFamilies('SHIM86_SERVED'),
      readServedFamilies('SHIM64_SERVED')
    ]

    function familyMismatches(manifests: InterfaceManifestV2[]): string[] {
      const out: string[] = []
      for (const m of manifests) {
        const bare = bareAccessorName(m.family)
        // Phase 53: SteamGameServer / SteamGameServerStats keep their fixed
        // GAMESERVER flat stubs as the bare export (no iface cfg lookup).
        if (hasGameServerFlatStub(bare)) continue
        if (!(bare in BARE_ACCESSOR_FAMILY)) {
          out.push(
            `${m.interface}: bare export ${bare} not in BARE_ACCESSOR_FAMILY`
          )
          continue
        }
        if (cfgFamilyName(m.family) !== BARE_ACCESSOR_FAMILY[bare]) {
          out.push(
            `${m.interface}: cfg ${cfgFamilyName(m.family)} != backend ${BARE_ACCESSOR_FAMILY[bare]}`
          )
        }
      }
      for (const m of manifests) {
        for (const map of SERVED_MAPS) {
          const servedFamily = map.get(m.interface)
          if (
            servedFamily !== undefined &&
            servedFamily !== cfgFamilyName(m.family)
          ) {
            out.push(
              `${m.interface}: served ${servedFamily} != cfg ${cfgFamilyName(m.family)}`
            )
          }
        }
      }
      return out
    }

    it('reads real tables out of the Rust sources (not vacuous)', () => {
      expect(Object.keys(BARE_ACCESSOR_FAMILY).length).toBeGreaterThan(20)
      expect(BARE_ACCESSOR_FAMILY['SteamMatchmaking']).toBe('SteamMatchMaking')
      for (const map of SERVED_MAPS) expect(map.size).toBeGreaterThan(10)
    })

    it('every manifest family agrees with BARE_ACCESSOR_FAMILY and served maps', () => {
      const manifests = loadAllManifests()
      expect(manifests.length).toBeGreaterThan(10)
      // every manifest family must itself be a bare accessor key (not vacuous)
      expect(familyMismatches(manifests)).toEqual([])
    })

    it('negative control: a drifted family is reported', () => {
      const mm = loadAllManifests().find(
        (m) => m.interface === 'SteamMatchMaking009'
      )!
      const bad = { ...mm, family: 'SteamMatchMakingX' }
      expect(familyMismatches([mm])).toEqual([])
      expect(familyMismatches([bad]).length).toBeGreaterThan(0)
    })

    it('negative control: a family the Rust served rows spell differently is reported (the served direction)', () => {
      const mm = defined(
        loadAllManifests().find((m) => m.interface === 'SteamMatchMaking009'),
        'SteamMatchMaking009 manifest'
      )
      // a manifest whose version the served rows know, under a family that does not match its cfg spelling
      const drifted = { ...mm, family: 'SteamUser' }
      expect(
        familyMismatches([drifted]).some((p) => p.includes('served'))
      ).toBe(true)
    })
  })

  describe('g_iface_table and bare legacy accessors (51-06 Task 2)', () => {
    it('emits one g_iface_table row per manifest, guarded on arches, and a bare accessor per family', () => {
      const c = generateShimC([isteamuser, isteamfriends])
      expect(c).toContain('g_iface_table')
      expect(c).toContain('"SteamUser023", "SteamUser"')
      expect(c).toContain('"SteamFriends018", "SteamFriends"')
      expect(c).toMatch(/void \*SteamUser\(void\) \{/)
      expect(c).toMatch(/void \*SteamFriends\(void\) \{/)
    })

    it('the cfg loader collects iface.<Family>=<Version> pairs bounded at 64 entries / 256-byte lines', () => {
      const c = generateShimC([isteamuser, isteamfriends])
      expect(c).toContain('#define MAX_IFACE_CFG_ENTRIES 64')
      expect(c).toContain('MAX_IFACE_CFG_LINE_BYTES')
      expect(c).toContain('"iface."')
    })
  })

  describe('generateDefFile(manifests, arch) (51-06 Task 2)', () => {
    it('defaults to x86 and exports the bare accessors once per family', () => {
      const def = generateDefFile([isteamuser, isteamfriends])
      const steamUserLines = def.split('\n').filter((l) => l === 'SteamUser')
      const steamFriendsLines = def
        .split('\n')
        .filter((l) => l === 'SteamFriends')
      expect(steamUserLines).toHaveLength(1)
      expect(steamFriendsLines).toHaveLength(1)
    })

    it('excludes a manifest whose arches do not include the requested arch', () => {
      const x64Only: InterfaceManifestV2 = {
        ...isteamuser,
        interface: 'SteamUserX64Only001',
        family: 'SteamUserX64Only',
        ordinal: 102,
        arches: ['x64']
      }
      const def = generateDefFile([isteamuser, x64Only], 'x86')
      expect(def).not.toContain('SteamUserX64Only')
    })
  })

  // 51-14 Task 2: Pitfall 2 -- XCOM's nine SteamGameServer* imports (plus
  // two accessors XCOM doesn't import but a future title might) must all be
  // honest, unavailable, cdecl-flat stubs so the exe loads at all.
  describe('GAMESERVER_FLAT_STUBS (51-14 Task 2)', () => {
    it('contains all eleven GameServer export names', () => {
      expect([...GAMESERVER_FLAT_STUBS].sort()).toEqual(
        [
          'SteamGameServer_Init',
          'SteamGameServer_Shutdown',
          'SteamGameServer_RunCallbacks',
          'SteamGameServer_BSecure',
          'SteamGameServer_GetSteamID',
          'SteamGameServer_GetHSteamPipe',
          'SteamGameServer_GetHSteamUser',
          'SteamGameServer',
          'SteamGameServerStats',
          'SteamGameServerNetworking',
          'SteamGameServerUtils'
        ].sort()
      )
    })

    it('.def includes every GameServer flat stub name exactly once, arch-agnostic (not manifest-driven)', () => {
      const def = generateDefFile([isteamuser, isteamfriends])
      for (const name of GAMESERVER_FLAT_STUBS) {
        const lines = def.split('\n').filter((l) => l === name)
        expect(lines).toHaveLength(1)
      }
    })

    it('SteamGameServer_Init returns 0, the four accessors return NULL, never a success value', () => {
      const c = generateShimC([isteamuser, isteamfriends])
      expect(c).toMatch(/int SteamGameServer_Init\(void\) \{\s*return 0;\s*\}/)
      expect(c).toMatch(/void \*SteamGameServer\(void\) \{\s*return NULL;\s*\}/)
      expect(c).toMatch(
        /void \*SteamGameServerStats\(void\) \{\s*return NULL;\s*\}/
      )
      expect(c).toMatch(
        /void \*SteamGameServerNetworking\(void\) \{\s*return NULL;\s*\}/
      )
      expect(c).toMatch(
        /void \*SteamGameServerUtils\(void\) \{\s*return NULL;\s*\}/
      )
    })

    it('every GameServer stub is declared cdecl (void) -- no THISCALL attribute on its declaration line', () => {
      const c = generateShimC([isteamuser, isteamfriends])
      for (const name of GAMESERVER_FLAT_STUBS) {
        const re = new RegExp(`^((?!THISCALL).)*\\b${name}\\(void\\)`, 'm')
        expect(c).toMatch(re)
      }
    })
  })

  describe('WIRE_LAYOUT_DOC (51-06 Task 3)', () => {
    it('is exported and documents both the request and response blob layouts', () => {
      expect(typeof WIRE_LAYOUT_DOC).toBe('string')
      expect(WIRE_LAYOUT_DOC).toMatch(/in-string/)
      expect(WIRE_LAYOUT_DOC).toMatch(/out-value/)
      expect(WIRE_LAYOUT_DOC).toMatch(/out-buffer/)
    })
  })

  describe('wire marshaling: in-string, out-value, out-buffer (51-06 Task 3, fixture)', () => {
    it('GetStatTest_TESTONLY: an in-string param packs [len][bytes] with a NULL-pointer sentinel length', () => {
      const c = generateShimC([abiExercise])
      const stub = c.match(
        /vt_AbiExercise001_GetStatTest_TESTONLY\(void \*self[^{]*\) \{[\s\S]*?\n\}/
      )
      expect(stub).not.toBeNull()
      const body = stub![0]
      expect(body).toContain('if (pchName == NULL)')
      expect(body).toContain('strLen = 0xFFFFFFFFu;')
      expect(body).toContain('strlen(pchName)')
    })

    it('GetStatTest_TESTONLY: an over-long in-string is refused, never truncated (55 WR-04)', () => {
      const c = generateShimC([abiExercise])
      const stub = c.match(
        /vt_AbiExercise001_GetStatTest_TESTONLY\(void \*self[^{]*\) \{[\s\S]*?\n\}/
      )
      expect(stub).not.toBeNull()
      const body = stub![0]
      expect(body).toContain('if (rawLen > WIRE_IN_STRING_MAX_BYTES) {')
      expect(body).toContain('strLen = WIRE_IN_STRING_MAX_BYTES + 1u;')
      expect(body).not.toMatch(/rawLen > WIRE_IN_STRING_MAX_BYTES \?/)
      expect(c).not.toMatch(/rawLen > WIRE_IN_STRING_MAX_BYTES \?/)
    })

    it('GetStatTest_TESTONLY: an out-value param is read from the response AFTER the return value, and skipped when the caller passes NULL', () => {
      const c = generateShimC([abiExercise])
      const stub = c.match(
        /vt_AbiExercise001_GetStatTest_TESTONLY\(void \*self[^{]*\) \{[\s\S]*?\n\}/
      )
      const body = stub![0]
      expect(body).toContain('if (pValue != NULL')
      expect(body).toContain('*pValue = outVal;')
      expect(body).not.toContain('bridge_transact(65520, 5, argbuf, 0')
    })

    it('GetDirTest_TESTONLY: an out-buffer param sends a capped [u32 capacity] taken from its sizeParam sibling', () => {
      const c = generateShimC([abiExercise])
      const stub = c.match(
        /vt_AbiExercise001_GetDirTest_TESTONLY\(void \*self[^{]*\) \{[\s\S]*?\n\}/
      )
      expect(stub).not.toBeNull()
      const body = stub![0]
      expect(body).toContain(
        'uint32_t cap_pchDir = (cubBuffer < 0) ? 0u : (uint32_t)cubBuffer;'
      )
      expect(body).toContain(
        'if (cap_pchDir > WIRE_OUT_BUFFER_MAX_BYTES) cap_pchDir = WIRE_OUT_BUFFER_MAX_BYTES;'
      )
    })

    it('GetDirTest_TESTONLY: the response decode truncates to min(declared len, capacity) and NUL-terminates a char* buffer', () => {
      const c = generateShimC([abiExercise])
      const stub = c.match(
        /vt_AbiExercise001_GetDirTest_TESTONLY\(void \*self[^{]*\) \{[\s\S]*?\n\}/
      )
      const body = stub![0]
      expect(body).toContain(
        'if (copyLen > WIRE_OUT_BUFFER_MAX_BYTES) copyLen = WIRE_OUT_BUFFER_MAX_BYTES;'
      )
      expect(body).toContain("pchDir[copyLen] = '\\0';")
    })
  })

  describe('helperFallback: no bridge_transact, returns the constant (51-06 Task 3)', () => {
    const fallbackManifest: InterfaceManifestV2 = {
      schemaVersion: 2,
      interface: 'FallbackExercise001',
      family: 'FallbackExercise',
      ordinal: 103,
      arches: ['x86'],
      mode: 'wire',
      complete: true,
      source: { kind: 'synthetic', ref: 'unit test', file: 'n/a' },
      methods: [
        {
          slot: 0,
          name: 'RequestCurrentStatsTest_TESTONLY',
          returns: 'bool',
          returnKind: 'int32',
          stackBytes: 0,
          params: [],
          helperFallback: 1
        }
      ]
    }

    it('emits a stub that returns the constant and never calls bridge_transact', () => {
      const c = generateShimC([fallbackManifest])
      const stub = c.match(
        /vt_FallbackExercise001_RequestCurrentStatsTest_TESTONLY\([^{]*\) \{[\s\S]*?\n\}/
      )
      expect(stub).not.toBeNull()
      const body = stub![0]
      expect(body).toContain('return 1;')
      expect(body).not.toContain('bridge_transact')
    })
  })

  describe('validateManifest: wire-param-kind checks (51-06 Task 3)', () => {
    const base: InterfaceManifestV2 = {
      schemaVersion: 2,
      interface: 'WireCheckExercise001',
      family: 'WireCheckExercise',
      ordinal: 104,
      arches: ['x86'],
      mode: 'wire',
      complete: true,
      source: { kind: 'synthetic', ref: 'unit test', file: 'n/a' },
      methods: [
        {
          slot: 0,
          name: 'DoThing',
          returns: 'void',
          returnKind: 'void',
          stackBytes: 4,
          params: [{ name: 'pchName', type: 'const char*' }]
        }
      ]
    }

    it('flags a pointer param used without an explicit kind', () => {
      const errors = validateManifest(base)
      expect(errors.some((e) => /pointer param.*without.*kind/i.test(e))).toBe(
        true
      )
    })

    it('flags an out-buffer param missing sizeParam', () => {
      const bad: InterfaceManifestV2 = {
        ...base,
        methods: [
          {
            ...at(base.methods, 0, 'base.methods'),
            params: [{ name: 'pchDir', type: 'char*', kind: 'out-buffer' }]
          }
        ]
      }
      const errors = validateManifest(bad)
      expect(errors.some((e) => /out-buffer.*sizeParam/i.test(e))).toBe(true)
    })

    it('flags a by-value struct param (CGameID)', () => {
      const bad: InterfaceManifestV2 = {
        ...base,
        methods: [
          {
            ...at(base.methods, 0, 'base.methods'),
            params: [{ name: 'gameID', type: 'CGameID', kind: 'value' }]
          }
        ]
      }
      const errors = validateManifest(bad)
      expect(errors.some((e) => /by-value struct param/i.test(e))).toBe(true)
    })

    it('admits a by-value CSteamID wire param (quick 261026-qvc)', () => {
      for (const kind of ['value', undefined] as const) {
        const good: InterfaceManifestV2 = {
          ...base,
          methods: [
            {
              ...at(base.methods, 0, 'base.methods'),
              params: [
                kind
                  ? { name: 'steamID', type: 'CSteamID', kind }
                  : { name: 'steamID', type: 'CSteamID' }
              ]
            }
          ]
        }
        const errors = validateManifest(good)
        expect(errors.some((e) => /by-value struct param/i.test(e))).toBe(false)
      }
    })

    it('does NOT flag an in-string/out-value/out-buffer param with a properly declared kind', () => {
      const good: InterfaceManifestV2 = {
        ...base,
        methods: [
          {
            slot: 0,
            name: 'DoThing',
            returns: 'void',
            returnKind: 'void',
            stackBytes: 16,
            params: [
              { name: 'pchName', type: 'const char*', kind: 'in-string' },
              {
                name: 'pValue',
                type: 'int32*',
                kind: 'out-value',
                valueType: 'int32'
              },
              {
                name: 'pchDir',
                type: 'char*',
                kind: 'out-buffer',
                sizeParam: 'cubBuffer'
              },
              { name: 'cubBuffer', type: 'uint32' }
            ]
          }
        ]
      }
      expect(validateManifest(good)).toEqual([])
    })

    // The abi-exercise fixture deliberately contains _TESTONLY methods and
    // (pre-Task-3) a bare pointer param with no kind (SetPersonaNameTest_
    // TESTONLY) -- validateManifest correctly flags both. It is never
    // loaded through main()'s generation-refusal gate (that only walks
    // meta/sdk, never meta/__tests__/fixtures), so this is expected, not a
    // defect: the fixture's two NEW Task 3 methods are the ones that must
    // be clean on the wire-param-kind checks specifically.
    it('the two new Task 3 fixture methods have no wire-param-kind errors of their own (only the expected, pre-existing _TESTONLY flag)', () => {
      const errors = validateManifest(abiExercise)
      const task3WireKindErrors = errors.filter(
        (e) =>
          /GetStatTest_TESTONLY|GetDirTest_TESTONLY/.test(e) &&
          !/_TESTONLY method/.test(e)
      )
      expect(task3WireKindErrors).toEqual([])
    })
  })

  // 51-10: helper-side dispatch table generation. Both pinned manifests
  // (meta/sdk/isteamuser.manifest.json, isteamfriends.manifest.json) now
  // declare helperInterface/helperFlat for every method -- these tests
  // exercise generateDispatchHeader() against the SAME real manifests the
  // shim is generated from.
  describe('computeWireTableHash (51-10)', () => {
    it('is a 12-character lowercase hex digest', () => {
      const hash = computeWireTableHash([isteamuser, isteamfriends])
      expect(hash).toMatch(/^[0-9a-f]{12}$/)
    })

    it('is independent of manifest array order', () => {
      const a = computeWireTableHash([isteamuser, isteamfriends])
      const b = computeWireTableHash([isteamfriends, isteamuser])
      expect(a).toBe(b)
    })

    it('changes when a wire method layout changes', () => {
      const original = computeWireTableHash([isteamuser])
      const mutated: InterfaceManifestV2 = {
        ...isteamuser,
        methods: isteamuser.methods.map((m) =>
          m.name === 'BLoggedOn'
            ? {
                ...m,
                params: [{ name: 'extra', type: 'int32' }],
                stackBytes: 4
              }
            : m
        )
      }
      expect(computeWireTableHash([mutated])).not.toBe(original)
    })

    it('excludes helperFallback methods (they never reach the helper, 51-06 Task 3)', () => {
      const withFallback: InterfaceManifestV2 = {
        ...isteamuser,
        methods: [
          ...isteamuser.methods,
          {
            slot: 3,
            name: 'FallbackOnly_TESTONLY',
            returns: 'bool',
            returnKind: 'int32',
            stackBytes: 0,
            params: [],
            helperFallback: true
          }
        ]
      }
      expect(computeWireTableHash([withFallback])).toBe(
        computeWireTableHash([isteamuser])
      )
    })

    it('BRIDGE_SHIM_TABLE_HASH (generateShimC) and BRIDGE_DISPATCH_TABLE_HASH (generateDispatchHeader) are the same digest for the real pinned manifests', () => {
      const expected = computeWireTableHash([isteamuser, isteamfriends])
      const shim = generateShimC([isteamuser, isteamfriends])
      const dispatch = generateDispatchHeader([isteamuser, isteamfriends])

      const shimHash = shim.match(/BRIDGE_SHIM_TABLE_HASH "([0-9a-f]+)"/)
      const dispatchHash = dispatch.match(
        /BRIDGE_DISPATCH_TABLE_HASH "([0-9a-f]+)"/
      )
      expect(shimHash).not.toBeNull()
      expect(dispatchHash).not.toBeNull()
      expect(shimHash![1]).toBe(expected)
      expect(dispatchHash![1]).toBe(expected)
    })
  })

  describe('Win64 core interfaces reuse the x86 helper accessors (51-26)', () => {
    const header = generateDispatchHeader(loadAllManifests())
    const load = (name: string): InterfaceManifestV2 =>
      JSON.parse(readFileSync(join(SDK_DIR, name), 'utf-8'))

    it.each([
      ['isteamuser019', 'isteamuser016', 'steamuser019'],
      ['isteamfriends015', 'isteamfriends011', 'steamfriends015'],
      ['isteamutils008', 'isteamutils005', 'steamutils008'],
      ['isteamapps008', 'isteamapps004', 'steamapps_interface_version008']
    ])('%s dlsyms the same accessor string as %s', (x64, x86, suffix) => {
      const x64Manifest = load(`${x64}.manifest.json`)
      const x86Manifest = load(`${x86}.manifest.json`)
      expect(x64Manifest.helperInterface).toBeTruthy()
      expect(x64Manifest.helperInterface).toBe(x86Manifest.helperInterface)
      // 261113-n39: resolved via the shared probe (or a copy of its var).
      const line = new RegExp(
        `g_bd_accessor_${suffix} = (bd_probe_accessor\\(|g_bd_accessor_[a-z0-9_]+;)`
      )
      expect(header).toMatch(line)
    })
  })

  describe('call-name tables (53-06, D-53-13)', () => {
    const all = loadAllManifests()
    const header = generateDispatchHeader(all)

    it('defines BD_CALL_COUNT, bd_call_index and bd_call_name', () => {
      const count = /#define BD_CALL_COUNT (\d+)/.exec(header)
      expect(count).not.toBeNull()
      expect(Number(count![1])).toBeGreaterThan(0)
      expect(header).toContain('static int bd_call_index(uint16_t ordinal')
      expect(header).toContain('static const char *bd_call_name(int idx)')
      const names = [...header.matchAll(/case \d+: return "([^"]*)";/g)].map(
        (m) => m[1]
      )
      expect(names.length).toBe(Number(count![1]))
    })

    it('call names contain only [A-Za-z0-9_.]', () => {
      const names = [...header.matchAll(/case \d+: return "([^"]*)";/g)].map(
        (m) => m[1]
      )
      expect(names.length).toBeGreaterThan(0)
      for (const n of names) expect(n).toMatch(/^[A-Za-z0-9_]+\.[A-Za-z0-9_]+$/)
    })

    it('does not change the wire-table hash', () => {
      const committed = readFileSync(
        join(
          __dirname,
          '../../native/steam-bridge/generated/bridge_dispatch.h'
        ),
        'utf-8'
      )
      const hash = /BRIDGE_DISPATCH_TABLE_HASH "([0-9a-f]+)"/.exec(committed)
      expect(hash![1]).toBe(computeWireTableHash(all))
    })
  })

  describe('generateDispatchHeader (51-10)', () => {
    const dispatch = generateDispatchHeader([isteamuser, isteamfriends])

    it('emits bridge_dispatch_init, bridge_dispatch, bridge_dispatch_set_identity_only and the table hash', () => {
      expect(dispatch).toContain(
        'int bridge_dispatch_init(void *dylibHandle, void (*log)(const char *cat, const char *msg))'
      )
      expect(dispatch).toMatch(/uint8_t bridge_dispatch\(/)
      expect(dispatch).toContain(
        'void bridge_dispatch_set_identity_only(int on, uint32_t reportAppId)'
      )
      expect(dispatch).toMatch(/#define BRIDGE_DISPATCH_TABLE_HASH "[0-9a-f]+"/)
    })

    it('emits a typed void*-self-first typedef + NULL-tolerant dlsym for each of the four production wire methods', () => {
      for (const flat of [
        'SteamAPI_ISteamUser_GetHSteamUser',
        'SteamAPI_ISteamUser_BLoggedOn',
        'SteamAPI_ISteamUser_GetSteamID',
        'SteamAPI_ISteamFriends_GetPersonaName'
      ]) {
        expect(dispatch).toContain(`dlsym(dylibHandle, "${flat}")`)
      }
      expect(dispatch).toContain(
        'typedef uint64_t (*BDFlatFn_SteamUser023_GetSteamID_t)(void *);'
      )
      expect(dispatch).toContain(
        'typedef const char * (*BDFlatFn_SteamFriends018_GetPersonaName_t)(void *);'
      )
    })

    it('resolves each distinct helperInterface accessor once by newest-first probing and calls it to get the self pointer', () => {
      // 261113-n39: ceiling = declared + 16, floor = oldest manifest in the
      // generated set (this describe generates from 023 only; the full
      // set's floor of 16 is asserted via helperAccessorProbe below).
      expect(dispatch).toContain(
        'bd_probe_accessor(dylibHandle, log, "SteamAPI_SteamUser_v", "SteamUser", 39, 23)'
      )
      expect(
        dispatch.match(/"SteamAPI_SteamUser_v", "SteamUser"/g)
      ).toHaveLength(1)
      expect(dispatch).toContain(
        '"SteamAPI_SteamFriends_v", "SteamFriends", 34,'
      )
      expect(dispatch).toContain(
        'g_bd_self_steamuser023 = g_bd_accessor_steamuser023 ? g_bd_accessor_steamuser023() : NULL;'
      )
    })

    it('emits no fixed-version accessor dlsym literal', () => {
      expect(dispatch).not.toMatch(
        /dlsym\(dylibHandle, "SteamAPI_Steam[A-Za-z]+(_SteamAPI)?_v\d{3}"\)/
      )
    })

    it('probe helper logs INIT/MISSING only through a non-NULL log callback', () => {
      expect(dispatch).toContain('"accessor %s=v%03d"')
      expect(dispatch).toContain('"%s* (probed v%03d..v%03d)"')
      expect(dispatch).toMatch(/if \(log\) \{[\s\S]*log\("INIT", msg\)/)
      expect(dispatch).toMatch(/if \(log\) \{[\s\S]*log\("MISSING", msg\)/)
    })

    it('helperAccessorProbe computes ceiling/floor and null for unversioned names', () => {
      expect(HELPER_ACCESSOR_PROBE_HEADROOM).toBe(16)
      const user = helperAccessorProbe(
        'SteamAPI_SteamUser_v023',
        loadAllManifests()
      )
      expect(user).toEqual({
        prefix: 'SteamAPI_SteamUser_v',
        family: 'SteamUser',
        high: 39,
        low: 16
      })
      const net = helperAccessorProbe(
        'SteamAPI_SteamNetworkingSockets_SteamAPI_v013',
        []
      )
      expect(net).toEqual({
        prefix: 'SteamAPI_SteamNetworkingSockets_SteamAPI_v',
        family: 'SteamNetworkingSockets',
        high: 29,
        low: 13
      })
      expect(helperAccessorProbe('SteamAPI_Weird', [])).toBeNull()
    })

    it('a non-versioned helperInterface keeps the literal dlsym', () => {
      const m = {
        ...isteamuser,
        helperInterface: 'SteamAPI_NotVersioned'
      } as InterfaceManifestV2
      expect(generateDispatchHeader([m])).toContain(
        'dlsym(dylibHandle, "SteamAPI_NotVersioned")'
      )
    })

    it('GetSteamID decodes/encodes 8 bytes', () => {
      const caseBody = dispatch.match(
        /SteamUser023\.GetSteamID\n([\s\S]*?)\n {4}\}/
      )
      expect(caseBody).not.toBeNull()
      expect(caseBody![1]).toContain('memcpy(resp, &__ret, 8);')
    })

    it('BLoggedOn and GetHSteamUser decode/encode a 4-byte int', () => {
      const loggedOn = dispatch.match(
        /SteamUser023\.BLoggedOn\n([\s\S]*?)\n {4}\}/
      )
      const hSteamUser = dispatch.match(
        /SteamUser023\.GetHSteamUser\n([\s\S]*?)\n {4}\}/
      )
      expect(loggedOn![1]).toContain('memcpy(resp, &__ret, 4);')
      expect(hSteamUser![1]).toContain('memcpy(resp, &__ret, 4);')
    })

    it('GetPersonaName encodes [u32 len][bytes] capped at 255', () => {
      const caseBody = dispatch.match(
        /SteamFriends018\.GetPersonaName\n([\s\S]*?)\n {4}\}/
      )
      expect(caseBody).not.toBeNull()
      const body = group(caseBody, 1, 'case body')
      expect(body).toContain('if (strLen > 255) strLen = 255;')
      expect(body).toContain('memcpy(resp, &strLen, 4);')
      expect(body).toContain('memcpy(resp + 4, result, strLen);')
    })

    it('GetPersonaName case body uses the shared encode emitter verbatim (261026-rqb)', () => {
      expect(dispatch).toContain(
        emitStringReturnEncodeLines('result').join('\n')
      )
    })

    it('an unknown (ordinal, slot) pair falls through the default case and returns STATUS_ERR (1)', () => {
      expect(dispatch).toMatch(
        /default:\s*\n\s*return 1; \/\/ T-51-23: unknown \(ordinal, slot\) pair -- never read/
      )
    })

    it('a NULL-resolved flat or self pointer is checked BEFORE any call', () => {
      const caseBody = dispatch.match(
        /SteamUser023\.GetSteamID\n([\s\S]*?)\n {4}\}/
      )
      const body = group(caseBody, 1, 'GetSteamID case body')
      const nullCheckIdx = body.indexOf('== NULL')
      const callIdx = body.indexOf('g_bd_flat_SteamUser023_GetSteamID(')
      expect(nullCheckIdx).toBeGreaterThanOrEqual(0)
      expect(callIdx).toBeGreaterThan(nullCheckIdx)
    })

    describe('identity-only gating (D-51-04, T-51-25)', () => {
      const userStatsManifest: InterfaceManifestV2 = {
        schemaVersion: 2,
        interface: 'SteamUserStats013',
        family: 'SteamUserStats',
        ordinal: 50,
        arches: ['x86'],
        mode: 'wire',
        complete: false,
        helperInterface: 'SteamAPI_SteamUserStats_v013',
        source: { kind: 'synthetic', ref: 'unit test', file: 'n/a' },
        methods: [
          {
            slot: 0,
            name: 'GetStatInt32Test_TESTONLY',
            returns: 'bool',
            returnKind: 'int32',
            stackBytes: 0,
            params: [],
            helperFlat: 'SteamAPI_ISteamUserStats_GetStatInt32Test_TESTONLY'
          }
        ]
      }

      it('an app-scoped family (SteamUserStats) answers STATUS_ERR when g_bd_identity_only is set, before touching the flat pointer', () => {
        const c = generateDispatchHeader([userStatsManifest])
        const caseBody = c.match(
          /SteamUserStats013\.GetStatInt32Test_TESTONLY\n([\s\S]*?)\n {4}\}/
        )
        expect(caseBody).not.toBeNull()
        const body = group(caseBody, 1, 'case body')
        const gateIdx = body.indexOf('if (g_bd_identity_only)')
        const nullCheckIdx = body.indexOf('== NULL')
        expect(gateIdx).toBeGreaterThanOrEqual(0)
        expect(gateIdx).toBeLessThan(nullCheckIdx)
        expect(body).toContain('*respLen = 0; return 1;')
      })

      it('SteamRemoteStorage is gated the same way', () => {
        const remoteStorageManifest: InterfaceManifestV2 = {
          ...userStatsManifest,
          interface: 'SteamRemoteStorage016',
          family: 'SteamRemoteStorage',
          ordinal: 51,
          helperInterface: 'SteamAPI_SteamRemoteStorage_v016',
          methods: [
            {
              ...at(userStatsManifest.methods, 0, 'userStatsManifest.methods'),
              name: 'FileExistsTest_TESTONLY',
              helperFlat: 'SteamAPI_ISteamRemoteStorage_FileExistsTest_TESTONLY'
            }
          ]
        }
        const c = generateDispatchHeader([remoteStorageManifest])
        expect(c).toMatch(
          /if \(g_bd_identity_only\) \{ \*respLen = 0; return 1; \}/
        )
      })

      it('SteamUtils GetAppID reports g_bd_report_appid when identity-only, falling through to the real call otherwise', () => {
        const steamUtilsManifest: InterfaceManifestV2 = {
          schemaVersion: 2,
          interface: 'SteamUtils011',
          family: 'SteamUtils',
          ordinal: 52,
          arches: ['x86'],
          mode: 'wire',
          complete: false,
          helperInterface: 'SteamAPI_SteamUtils_v011',
          source: { kind: 'synthetic', ref: 'unit test', file: 'n/a' },
          methods: [
            {
              slot: 0,
              name: 'GetAppID',
              returns: 'uint32',
              returnKind: 'int32',
              stackBytes: 0,
              params: [],
              helperFlat: 'SteamAPI_ISteamUtils_GetAppID'
            }
          ]
        }
        const c = generateDispatchHeader([steamUtilsManifest])
        const caseBody = c.match(/SteamUtils011\.GetAppID\n([\s\S]*?)\n {4}\}/)
        expect(caseBody).not.toBeNull()
        const body = group(caseBody, 1, 'case body')
        expect(body).toContain('if (g_bd_identity_only) {')
        expect(body).toContain('uint32_t v = g_bd_report_appid;')
        expect(body).toContain('memcpy(resp, &v, 4); *respLen = 4; return 0;')
        // Falls through to the real flat call when NOT identity-only.
        expect(body).toContain('g_bd_flat_SteamUtils011_GetAppID(')
      })
    })

    describe('generation-time refusals (never a silently-wrong dispatch case)', () => {
      const base: InterfaceManifestV2 = {
        schemaVersion: 2,
        interface: 'DispatchCheck001',
        family: 'DispatchCheck',
        ordinal: 60,
        arches: ['x86'],
        mode: 'wire',
        complete: true,
        helperInterface: 'SteamAPI_DispatchCheck_v001',
        source: { kind: 'synthetic', ref: 'unit test', file: 'n/a' },
        methods: [
          {
            slot: 0,
            name: 'DoThing_TESTONLY',
            returns: 'void',
            returnKind: 'void',
            stackBytes: 0,
            params: [],
            helperFlat: 'SteamAPI_IDispatchCheck_DoThing_TESTONLY'
          }
        ]
      }

      it('throws when a dispatch-eligible wire method has no helperFlat', () => {
        const bad: InterfaceManifestV2 = {
          ...base,
          methods: [
            { ...at(base.methods, 0, 'base.methods'), helperFlat: undefined }
          ]
        }
        expect(() => generateDispatchHeader([bad])).toThrow(/helperFlat/)
      })

      it('throws when the manifest has no helperInterface', () => {
        const bad: InterfaceManifestV2 = {
          ...base,
          helperInterface: undefined
        }
        expect(() => generateDispatchHeader([bad])).toThrow(/helperInterface/)
      })

      it('throws when a dispatch-eligible method declares an out-value param', () => {
        const bad: InterfaceManifestV2 = {
          ...base,
          methods: [
            {
              ...at(base.methods, 0, 'base.methods'),
              params: [
                {
                  name: 'pValue',
                  type: 'int32*',
                  kind: 'out-value',
                  valueType: 'int32'
                }
              ]
            }
          ]
        }
        expect(() => generateDispatchHeader([bad])).toThrow(/out-value/)
      })

      it('throws when a dispatch-eligible out-buffer param names no sibling by-value sizeParam (53-14)', () => {
        const bad: InterfaceManifestV2 = {
          ...base,
          methods: [
            {
              ...at(base.methods, 0, 'base.methods'),
              returns: 'int32',
              returnKind: 'int32',
              params: [
                {
                  name: 'pchDir',
                  type: 'char*',
                  kind: 'out-buffer',
                  sizeParam: 'cubBuffer'
                }
              ]
            }
          ]
        }
        expect(() => generateDispatchHeader([bad])).toThrow(/out-buffer/)
      })

      it('throws when a class return has a structSize other than 8', () => {
        const bad: InterfaceManifestV2 = {
          ...base,
          methods: [
            {
              ...at(base.methods, 0, 'base.methods'),
              name: 'GetSummary_TESTONLY',
              helperFlat: 'SteamAPI_IDispatchCheck_GetSummary_TESTONLY',
              returns: 'Summary_t',
              returnKind: 'class',
              structSize: 16
            }
          ]
        }
        expect(() => generateDispatchHeader([bad])).toThrow(/structSize/)
      })

      it('a stub or fallback method with helperFlat missing is NOT flagged (never dispatch-eligible)', () => {
        const stubManifest: InterfaceManifestV2 = {
          ...base,
          mode: 'stub',
          methods: [
            { ...at(base.methods, 0, 'base.methods'), helperFlat: undefined }
          ]
        }
        expect(() => generateDispatchHeader([stubManifest])).not.toThrow()

        const fallbackManifest: InterfaceManifestV2 = {
          ...base,
          methods: [
            {
              ...at(base.methods, 0, 'base.methods'),
              helperFlat: undefined,
              helperFallback: true
            }
          ]
        }
        expect(() => generateDispatchHeader([fallbackManifest])).not.toThrow()
      })
    })
  })

  // 51-15 Task 1: D-51-13 GO -- the Win64 shim target. `arch` is a
  // generator/build/coverage parameter (assumption_delta_decision: promote)
  // rather than a forked generator -- these tests exercise the x64-aware
  // additions to the SAME generateShimC/generateDefFile this file's other
  // describe blocks already cover for x86.
  describe('51-15: Win64 shim generation (D-51-13 GO)', () => {
    const x86OnlyManifest: InterfaceManifestV2 = {
      schemaVersion: 2,
      interface: 'GameLibX86Only001',
      family: 'GameLibX86Only',
      ordinal: 9001,
      arches: ['x86'],
      mode: 'stub',
      complete: true,
      flatAccessor: 'SteamAPI_GameLibX86Only_v001',
      source: { kind: 'synthetic', ref: 'unit test', file: 'n/a' },
      methods: [
        {
          slot: 0,
          name: 'DoThing_TESTONLY',
          returns: 'void',
          returnKind: 'void',
          stackBytes: 0,
          params: []
        }
      ]
    }
    const x64OnlyManifest: InterfaceManifestV2 = {
      schemaVersion: 2,
      interface: 'GameLibX64Only001',
      family: 'GameLibX64Only',
      ordinal: 9002,
      arches: ['x64'],
      mode: 'stub',
      complete: true,
      flatAccessor: 'SteamAPI_GameLibX64Only_v001',
      source: { kind: 'synthetic', ref: 'unit test', file: 'n/a' },
      methods: [
        {
          slot: 0,
          name: 'DoOtherThing_TESTONLY',
          returns: 'void',
          returnKind: 'void',
          stackBytes: 0,
          params: []
        }
      ]
    }

    describe('X64_NULL_OBJECT_SLOTS', () => {
      it('is 256', () => {
        expect(X64_NULL_OBJECT_SLOTS).toBe(256)
      })

      it('the generated null-object vtable array declares exactly that many slots, gated under __x86_64__', () => {
        const c = generateShimC([x86OnlyManifest])
        expect(c).toContain('#if defined(__x86_64__)')
        expect(c).toContain(
          `static vfn g_x64_null_object_vtbl[${X64_NULL_OBJECT_SLOTS}]`
        )
        // quick-261027-jgs: one reporting thunk per slot, no shared stub left.
        expect(c).not.toMatch(/vt_x64_null_object\b/)
        const thunkDefs = (
          c.match(/^static void \*vt_x64_null_s\d+\(void \*self\) \{/gm) ?? []
        ).length
        expect(thunkDefs).toBe(X64_NULL_OBJECT_SLOTS)
        const vtbl = c.match(
          new RegExp(
            `g_x64_null_object_vtbl\\[${X64_NULL_OBJECT_SLOTS}\\] = \\{\\n([\\s\\S]*?)\\n\\};`
          )
        )
        expect(
          group(vtbl, 1, 'null object vtable')
            .split('\n')
            .map((l) => l.trim())
        ).toEqual(
          Array.from(
            { length: X64_NULL_OBJECT_SLOTS },
            (_, i) => `(vfn)vt_x64_null_s${i},`
          )
        )
        expect(c).toContain(
          'static void *vt_x64_null_s7(void *self) { x64_null_call_note(self, 7); return 0; }'
        )
      })
    })

    describe('quick-261027-i4x: per-version sret-aware x64 null objects', () => {
      const entry = (
        slotCount: number,
        sret: { slot: number; name: string; structSize: number }[]
      ) => ({ family: 'NullFam', slotCount, sret })
      const synthetic: NullSretInventory = {
        source: { kind: 'proton-lsteamclient', ref: 'unit test' },
        versions: {
          NullFam003: entry(4, [
            { slot: 1, name: 'A', structSize: 16 },
            { slot: 3, name: 'B', structSize: 2 }
          ]),
          // served on x64 by x64OnlyManifest -> no null object
          GameLibX64Only001: entry(2, [{ slot: 0, name: 'C', structSize: 8 }]),
          // served only on x86 -> still gets one
          GameLibX86Only001: entry(2, [{ slot: 1, name: 'D', structSize: 8 }])
        }
      }
      const gen = (inv: NullSretInventory | undefined) =>
        generateShimC([x86OnlyManifest, x64OnlyManifest], {
          x64NullSretInventory: inv
        })

      it('emits one sret function per (version, slot) and an ordered per-version vtable', () => {
        const c = gen(synthetic)
        // No per-size function survives.
        expect(c).not.toMatch(/vt_x64_null_sret_\d+\b/)
        // Sites in emission order: versions sorted, slots ascending.
        const sites = [
          ['GameLibX86Only001', 'gamelibx86only001', 1, 8],
          ['NullFam003', 'nullfam003', 1, 16],
          ['NullFam003', 'nullfam003', 3, 2]
        ] as const
        sites.forEach(([ver, id, slot, size], k) => {
          const defs = c.match(
            new RegExp(
              `static void \\*vt_x64_null_sret_${id}_s${slot}\\(void \\*self, void \\*ret\\)`,
              'g'
            )
          )
          expect(defs).toHaveLength(1)
          expect(c).toContain(
            `if (ret != NULL) memset(ret, 0, ${size}); x64_null_sret_note(${k}); return ret;`
          )
          expect(c).toContain(`{ "${ver}", ${slot}, ${size} },`)
        })
        expect(c).toContain('#define GLIB_X64_NULL_SRET_SITES 3')
        const m = c.match(
          /g_x64_null_nullfam003_vtbl\[4\] = \{\n([\s\S]*?)\n\};/
        )
        expect(
          group(m, 1, 'nullfam003 vtable')
            .split('\n')
            .map((l) => l.trim())
        ).toEqual([
          '(vfn)vt_x64_null_s0,',
          '(vfn)vt_x64_null_sret_nullfam003_s1,',
          '(vfn)vt_x64_null_s2,',
          '(vfn)vt_x64_null_sret_nullfam003_s3,'
        ])
      })

      it('same-size sites in different versions get different functions', () => {
        const inv: NullSretInventory = {
          source: { kind: 'proton-lsteamclient', ref: 'unit test' },
          versions: {
            NullFamA001: entry(2, [{ slot: 1, name: 'A', structSize: 16 }]),
            NullFamB001: entry(2, [{ slot: 1, name: 'B', structSize: 16 }])
          }
        }
        const c = gen(inv)
        expect(c).toContain('vt_x64_null_sret_nullfama001_s1(void *self')
        expect(c).toContain('vt_x64_null_sret_nullfamb001_s1(void *self')
        expect(c).toContain('x64_null_sret_note(0)')
        expect(c).toContain('x64_null_sret_note(1)')
      })

      it('the one-shot reporter is interlocked, sends slot 7, ignores nothing it must retry on, and cannot alter the return', () => {
        const c = gen(synthetic)
        expect(c).toContain('#define BRIDGE_CONTROL_SLOT_REPORT_NULL_SRET 7')
        const at = c.indexOf('static void x64_null_sret_note(uint32_t k) {')
        expect(at).toBeGreaterThan(
          c.indexOf('static int bridge_transact(uint16_t')
        )
        const body = c.slice(at, c.indexOf('\n}\n', at))
        expect(body).toContain(
          'InterlockedCompareExchange(&g_x64_null_sret_reported[k], 1, 0) != 0'
        )
        expect(body).toContain(
          'BRIDGE_CONTROL_ORDINAL, BRIDGE_CONTROL_SLOT_REPORT_NULL_SRET'
        )
        // Orchestrator amendment: reset on transport failure, bounded at 3.
        expect(body).toContain(
          'if (InterlockedIncrement(&g_x64_null_sret_attempts[k]) > 3) return;'
        )
        expect(body).toMatch(
          /if \(!bridge_transact\([^\n]*\)\) \{\n\s*InterlockedExchange\(&g_x64_null_sret_reported\[k\], 0\);\n\s*\}/
        )
        expect(body).not.toMatch(/\breturn [^;]/)
      })

      it('every site row K: the function at its vtable slot memsets the row size and calls note(K)', () => {
        const c = generateShimC(real, { x64NullSretInventory: realInventory })
        const rows = [
          ...c.matchAll(/^ {2}\{ "([^"]+)", (\d+), (\d+) \},$/gm)
        ].filter((r) => !at(r, 1, 'site row version').includes(' '))
        const n = Number(/#define GLIB_X64_NULL_SRET_SITES (\d+)/.exec(c)![1])
        // The inventory holds 189 sret slots; versions an x64 manifest serves get
        // a real proxy instead of a null object, so only the rest are sites.
        const served = new Set(
          real.filter((m) => m.arches.includes('x64')).map((m) => m.interface)
        )
        const expected = Object.entries(realInventory.versions)
          .filter(([v]) => !served.has(v))
          .reduce((a, [, e]) => a + e.sret.length, 0)
        expect(expected).toBeGreaterThan(0)
        expect(n).toBe(expected)
        const siteRows = rows.slice(-n)
        expect(siteRows).toHaveLength(n)
        siteRows.forEach((row, k) => {
          const ver = at(row, 1, 'site row version')
          const slot = at(row, 2, 'site row slot')
          const size = at(row, 3, 'site row size')
          const id = ver.toLowerCase().replace(/[^a-z0-9_]/g, '_')
          const fn = `vt_x64_null_sret_${id}_s${slot}`
          expect(c).toContain(
            `static void *${fn}(void *self, void *ret) { (void)self; if (ret != NULL) memset(ret, 0, ${size}); x64_null_sret_note(${k}); return ret; }`
          )
          const vt = new RegExp(
            `g_x64_null_${id}_vtbl\\[\\d+\\] = \\{\\n([\\s\\S]*?)\\n\\};`
          ).exec(c)
          expect(
            at(
              group(vt, 1, `${ver} vtable`).split('\n'),
              Number(slot),
              `${ver} vtable line`
            ).trim()
          ).toBe(`(vfn)${fn},`)
        })
        const defs = c.match(
          /^static void \*vt_x64_null_sret_[a-z0-9_]+_s\d+\(void \*self, void \*ret\)/gm
        )
        expect(new Set(defs).size).toBe(expected)
        expect(defs).toHaveLength(expected)
        expect(c).toContain('vt_x64_null_sret_steamcontroller003_s9(')
        expect(c).toContain('vt_x64_null_sret_steamcontroller003_s12(')
      })

      it('skips versions an x64 manifest serves but keeps x86-only ones', () => {
        const c = gen(synthetic)
        expect(c).not.toContain('g_x64_null_gamelibx64only001_vtbl')
        expect(c).toContain('g_x64_null_gamelibx86only001_vtbl[2]')
      })

      it('emits the exact-string lookup inside the x86_64 block, NULL-safe', () => {
        const c = gen(synthetic)
        const fnAt = c.indexOf('static void *x64_null_object_for_version')
        expect(fnAt).toBeGreaterThan(c.indexOf('#if defined(__x86_64__)'))
        expect(fnAt).toBeLessThan(c.indexOf('// 51-15: forward declaration'))
        expect(c).toContain(
          'if (version == NULL) return (void *)&g_x64_null_object_instance;'
        )
        expect(c).toContain(
          'strcmp(version, g_x64_null_sret_objects[i].version)'
        )
        expect(c).toContain(
          '{ "NullFam003", &g_x64_null_nullfam003_instance },'
        )
      })

      it('emits no zero-length table for an empty or fully served inventory', () => {
        for (const inv of [
          undefined,
          { ...synthetic, versions: {} },
          {
            ...synthetic,
            versions: {
              GameLibX64Only001: synthetic.versions.GameLibX64Only001
            }
          }
        ]) {
          const c = gen(inv as NullSretInventory | undefined)
          expect(c).not.toContain('g_x64_null_sret_objects')
          expect(c).toContain('static void *x64_null_object_for_version')
          expect(c).not.toContain('vt_x64_null_sret_')
          expect(c).not.toContain('x64_null_sret_note')
          expect(c).not.toContain('g_x64_null_sret_sites')
        }
      })

      it('routes every fallback site through the lookup; the generic instance is returned only for NULL or a full pool', () => {
        const c = generateShimC(real, { x64NullSretInventory: realInventory })
        expect(
          c.match(/return \(void \*\)&g_x64_null_object_instance;/g)
        ).toHaveLength(2)
        expect(c).not.toContain(': (void *)&g_x64_null_object_instance')
        expect(
          (c.match(/x64_null_object_for_version\(/g) ?? []).length
        ).toBeGreaterThanOrEqual(6)
      })

      it('rejects malformed inventories', () => {
        const bad = (e: ReturnType<typeof entry>) =>
          expect(() =>
            gen({ ...synthetic, versions: { NullFam003: e } })
          ).toThrow()
        bad(entry(2, [{ slot: 2, name: 'x', structSize: 8 }]))
        bad(entry(X64_NULL_OBJECT_SLOTS + 1, []))
        bad(entry(3, [{ slot: 1, name: 'x', structSize: 0 }]))
        bad(entry(3, [{ slot: 1, name: 'x', structSize: 1.5 }]))
        bad(
          entry(3, [
            { slot: 1, name: 'x', structSize: 8 },
            { slot: 1, name: 'y', structSize: 8 }
          ])
        )
      })

      it('real data: SteamController003 sret slots 9/12 only; served versions get none', () => {
        const c = generateShimC(real, { x64NullSretInventory: realInventory })
        const m = c.match(
          /g_x64_null_steamcontroller003_vtbl\[17\] = \{\n([\s\S]*?)\n\};/
        )
        const lines = group(m, 1, 'steamcontroller003 vtable')
          .split('\n')
          .map((l) => l.trim())
        expect(lines).toHaveLength(17)
        lines.forEach((l, i) => {
          const want =
            i === 9
              ? '(vfn)vt_x64_null_sret_steamcontroller003_s9,'
              : i === 12
                ? '(vfn)vt_x64_null_sret_steamcontroller003_s12,'
                : `(vfn)vt_x64_null_s${i},`
          expect(l).toBe(want)
        })
        expect(c).not.toContain('g_x64_null_steamcontroller006_vtbl')
        expect(c).not.toContain('g_x64_null_steamcontroller008_vtbl')
      })
    })

    describe("generateDefFile(manifests, 'x64')", () => {
      it('starts with LIBRARY steam_api64', () => {
        const def = generateDefFile([x64OnlyManifest], 'x64')
        expect(def.split('\n')[0]).toBe('LIBRARY steam_api64')
      })

      it("includes an x64-arched manifest's flat accessor but excludes an x86-only one", () => {
        const def = generateDefFile([x86OnlyManifest, x64OnlyManifest], 'x64')
        expect(def).toContain('SteamAPI_GameLibX64Only_v001')
        expect(def).not.toContain('SteamAPI_GameLibX86Only_v001')
      })

      it("the x86 def excludes an x64-only manifest's flat accessor", () => {
        const def = generateDefFile([x86OnlyManifest, x64OnlyManifest], 'x86')
        expect(def).toContain('SteamAPI_GameLibX86Only_v001')
        expect(def).not.toContain('SteamAPI_GameLibX64Only_v001')
      })

      it('lists the modern lookup family (SteamInternal_CreateInterface / SteamAPI_GetHSteamUser / SteamAPI_GetHSteamPipe ...) on BOTH arches (x86 since quick 261120-rdo, D-53-09 tier 1)', () => {
        const defX64 = generateDefFile([x86OnlyManifest], 'x64')
        const defX86 = generateDefFile([x86OnlyManifest], 'x86')
        for (const name of MODERN_LOOKUP_FLAT_EXPORTS) {
          expect(defX64.split('\n')).toContain(name)
          expect(defX86.split('\n')).toContain(name)
        }
      })
    })

    describe("arch-gated vtable/table rows (prohibition: x64 build never includes an x86-only manifest's vtable, and vice versa)", () => {
      it("an x86-only manifest's vtable stub is wrapped in #if defined(__i386__)", () => {
        const c = generateShimC([x86OnlyManifest])
        expect(c).toMatch(/#if defined\(__i386__\)\n\/\/ === GameLibX86Only001/)
      })

      it("an x64-only manifest's vtable stub is wrapped in #if defined(__x86_64__)", () => {
        const c = generateShimC([x64OnlyManifest])
        expect(c).toMatch(
          /#if defined\(__x86_64__\)\n\/\/ === GameLibX64Only001/
        )
      })

      it("a dual-arch manifest's vtable stub carries no arch guard at all", () => {
        const dualArch: InterfaceManifestV2 = {
          ...x86OnlyManifest,
          interface: 'GameLibDualArch001',
          arches: ['x86', 'x64']
        }
        const c = generateShimC([dualArch])
        expect(c).toContain('// === GameLibDualArch001')
        expect(c).not.toMatch(/#if[^\n]*\n\/\/ === GameLibDualArch001/)
      })

      it("an x64-only manifest's flat accessor is also arch-gated", () => {
        const c = generateShimC([x64OnlyManifest])
        expect(c).toMatch(
          /#if defined\(__x86_64__\)\nvoid \*SteamAPI_GameLibX64Only_v001/
        )
      })
    })

    describe('SteamInternal_CreateInterface (modern-SDK lookup family)', () => {
      it('appears in the generated shim, gated under __x86_64__, and resolves by exact version string with an x64 null-object fallback', () => {
        const c = generateShimC([x86OnlyManifest])
        expect(c).toContain('SteamInternal_CreateInterface')
        expect(c).toMatch(
          /#if defined\(__x86_64__\)\nvoid \*SteamInternal_CreateInterface/
        )
        expect(c).toContain('resolve_iface_by_exact_version(pszVersion)')
        expect(c).toContain('return x64_null_object_for_version(pszVersion);')
      })

      it('SteamAPI_GetHSteamUser and SteamAPI_GetHSteamPipe both answer the constant handle 1', () => {
        const c = generateShimC([x86OnlyManifest])
        expect(c).toContain('int SteamAPI_GetHSteamUser(void) { return 1; }')
        expect(c).toContain('int SteamAPI_GetHSteamPipe(void) { return 1; }')
      })

      it('resolve_iface_by_exact_version is forward-declared before vtableSections and defined once, after g_iface_table is complete', () => {
        const c = generateShimC([x86OnlyManifest])
        const protoIdx = c.indexOf(
          'static void *resolve_iface_by_exact_version(const char *version);'
        )
        const defIdx = c.indexOf(
          'static void *resolve_iface_by_exact_version(const char *version) {'
        )
        const vtableIdx = c.indexOf('// === GameLibX86Only001')
        expect(protoIdx).toBeGreaterThanOrEqual(0)
        expect(defIdx).toBeGreaterThan(protoIdx)
        expect(protoIdx).toBeLessThan(vtableIdx)
        expect(defIdx).toBeGreaterThan(vtableIdx)
      })
    })

    describe('SteamClient-family GetISteamXxx version-lookup special case', () => {
      const steamClientManifest: InterfaceManifestV2 = {
        schemaVersion: 2,
        interface: 'SteamClient017',
        family: 'SteamClient',
        ordinal: 9003,
        arches: ['x64'],
        mode: 'stub',
        complete: true,
        source: { kind: 'synthetic', ref: 'unit test', file: 'n/a' },
        methods: [
          {
            slot: 0,
            name: 'GetISteamUser',
            returns: 'void*',
            returnKind: 'pointer',
            stackBytes: 12,
            params: [
              { name: 'hSteamUser', type: 'HSteamUser' },
              { name: 'hSteamPipe', type: 'HSteamPipe' },
              { name: 'pchVersion', type: 'const char*' }
            ]
          },
          {
            slot: 1,
            name: 'CreateSteamPipe',
            returns: 'HSteamPipe',
            returnKind: 'int32',
            stackBytes: 0,
            params: [],
            helperFallback: 1
          }
        ]
      }

      it('GetISteamUser resolves by the version-string param and ignores hSteamUser/hSteamPipe', () => {
        const c = generateShimC([steamClientManifest])
        const match = c.match(
          /static void \* THISCALL vt_SteamClient017_GetISteamUser\([^{]*\) \{[\s\S]*?\n\}/
        )
        expect(match).not.toBeNull()
        const body = match![0]
        expect(body).toContain('(void)hSteamUser;')
        expect(body).toContain('(void)hSteamPipe;')
        expect(body).not.toContain('(void)pchVersion;')
        expect(body).toContain('resolve_iface_by_exact_version(pchVersion)')
        expect(body).not.toContain('bridge_transact')
      })

      it('CreateSteamPipe (not a GetISteamXxx accessor) is unaffected and keeps its ordinary helperFallback behavior', () => {
        const c = generateShimC([steamClientManifest])
        expect(c).toContain(
          'static uint32_t THISCALL vt_SteamClient017_CreateSteamPipe(void *self) {'
        )
        expect(c).toMatch(
          /vt_SteamClient017_CreateSteamPipe\(void \*self\) \{\n {2}static volatile LONG gamelib_sc\[2\];\n {2}\(void\)self;\n {2}gamelib_stubcall_note\(gamelib_sc, "SteamClient017", "CreateSteamPipe", 1, GAMELIB_STUBCALL_KIND_FALLBACK\);\n {2}return 1;\n\}/
        )
      })
    })
  })
  describe('modern-SDK SteamInternal_* exports (quick 261024-i94)', () => {
    const FIVE = [
      'SteamInternal_SteamAPI_Init',
      'SteamInternal_ContextInit',
      'SteamInternal_FindOrCreateUserInterface',
      'SteamInternal_FindOrCreateGameServerInterface',
      'SteamInternal_GameServer_Init_V2'
    ]
    const manifests = [isteamuser, isteamfriends]

    function modernBlock(): string {
      const c = generateShimC(manifests)
      const start = c.indexOf('// === Modern-SDK lookup family')
      expect(start).toBeGreaterThan(-1)
      const end = c.indexOf('// === SteamGameServer*', start)
      return c.slice(start, end)
    }

    function body(name: string): string {
      const block = modernBlock()
      const at = block.search(new RegExp(`\\b${name}\\(`))
      expect(at).toBeGreaterThan(-1)
      const next = block.indexOf('\n}\n', at)
      return block.slice(at, next === -1 ? undefined : next + 3)
    }

    it('x64 .def and x86 .def both list all five (x86 since quick 261120-rdo, D-53-09 tier 1)', () => {
      const x64 = generateDefFile(manifests, 'x64')
      const x86 = generateDefFile(manifests, 'x86')
      for (const n of FIVE) {
        expect(x64).toMatch(new RegExp(`^\\s*${n}\\s*$`, 'm'))
        expect(x86).toMatch(new RegExp(`^\\s*${n}\\s*$`, 'm'))
      }
      expect(generateDefFile(loadAllManifests(), 'x86')).toBe(
        readFileSync(
          join(
            __dirname,
            '..',
            '..',
            'native/steam-bridge/generated/steam_api.def'
          ),
          'utf-8'
        )
      )
    })

    it('defines each of the five inside the x64-only modern block', () => {
      const block = modernBlock()
      for (const n of FIVE) expect(block).toContain(n + '(')
    })

    it('SteamInternal_SteamAPI_Init uses the HELLO helper (no double report), returns 0 on ok and 2 on failure', () => {
      const b = body('SteamInternal_SteamAPI_Init')
      expect(b).toContain('gamelib_bridge_hello()')
      expect(b).not.toContain('SteamAPI_Init()')
      expect(b).toContain('return 0;')
      expect(b).toContain('return 2;')
    })

    it('SteamInternal_GameServer_Init_V2 returns 1 and never 0', () => {
      const b = body('SteamInternal_GameServer_Init_V2')
      expect(b).toContain('return 1;')
      expect(b).not.toContain('return 0;')
    })

    it('Phase 53 (D-53-11): pre-V2 SteamInternal_GameServer_Init is exported on both arches (x86 since quick 261120-rdo), returns bool false and never reaches the helper', () => {
      const all = loadAllManifests()
      expect(generateDefFile(all, 'x64')).toMatch(
        /^\s*SteamInternal_GameServer_Init\s*$/m
      )
      expect(generateDefFile(all, 'x86')).toMatch(
        /^\s*SteamInternal_GameServer_Init\s*$/m
      )
      const b = body('SteamInternal_GameServer_Init')
      expect(b).toContain('return 0;')
      expect(b).not.toContain('return 1;')
      expect(b).not.toContain('bridge_transact')
      expect(b).not.toContain('snprintf')
    })

    it('Phase 53 (D-53-03): the new versions get their own instances inside the x64 guard', () => {
      const c = generateShimC(loadAllManifests())
      for (const inst of [
        'g_steamclient020_instance',
        'g_steamclient021_instance',
        'g_steamutils010_instance',
        'g_steaminput006_instance',
        'g_steamgameserverstats001_instance'
      ]) {
        expect(c).toContain(inst)
      }
    })

    it('Phase 53 (D-53-06): SteamUtils010 IsSteamRunningOnSteamDeck is a local stub answering 0', () => {
      const c = generateShimC(loadAllManifests())
      const m = c.match(
        /vt_SteamUtils010_IsSteamRunningOnSteamDeck\(void \*self\) \{[^}]*\}/
      )
      expect(m).not.toBeNull()
      expect(m![0]).toContain('return 0;')
      expect(m![0]).not.toContain('bridge_transact')
    })

    it('FindOrCreate* resolve by exact version with null-object fallback', () => {
      for (const n of [
        'SteamInternal_FindOrCreateUserInterface',
        'SteamInternal_FindOrCreateGameServerInterface'
      ]) {
        const b = body(n)
        expect(b).toContain('resolve_iface_by_exact_version(')
        expect(b).toContain('return x64_null_object_for_version(pszVersion);')
      }
    })

    it('ContextInit guards NULL and only calls pFn when the counter differs', () => {
      const b = body('SteamInternal_ContextInit')
      expect(b).toContain('return NULL')
      expect(b).toContain('g_gamelib_context_counter')
      expect(b).toMatch(/!=\s*g_gamelib_context_counter/)
    })
  })

  describe('Phase 56: D-20 shim-side forwarder support removed (56-14)', () => {
    const manifests = [isteamuser, isteamfriends]

    it('neither .def lists the retired SteamStub entry point', () => {
      expect(generateDefFile(manifests, 'x64')).not.toContain(RETIRED_ENTRY)
      expect(generateDefFile(manifests, 'x86')).not.toContain(RETIRED_ENTRY)
    })

    it('the shim C has no SteamStub entry point, path flag or slot-3 define', () => {
      const c = generateShimC(manifests)
      expect(c).not.toContain(RETIRED_ENTRY)
      expect(c).not.toContain(RETIRED_FLAG)
      expect(c).not.toContain(RETIRED_SLOT_DEFINE)
      // later slots keep their numbers
      expect(c).toContain('#define BRIDGE_CONTROL_SLOT_REPORT_VERSION 4')
    })
  })

  describe('quick 261102-ht4: SteamClient family is stub mode', () => {
    const load = (file: string): InterfaceManifestV2 =>
      JSON.parse(readFileSync(join(SDK_DIR, file), 'utf-8'))
    const files = [
      'isteamclient014.manifest.json',
      'isteamclient017.manifest.json',
      'isteamclient020.manifest.json',
      'isteamclient021.manifest.json'
    ]
    const manifests = files.map(load)
    const c17 = load('isteamclient017.manifest.json')
    const c14 = load('isteamclient014.manifest.json')
    const shim = generateShimC([c17, c14])

    const fnBody = (src: string, name: string): string => {
      const start = src.indexOf(`${name}(`)
      expect(start).toBeGreaterThan(-1)
      return src.slice(start, src.indexOf('\n}\n', start))
    }

    // The x64 answers every title saw before this change (7ed535984).
    const STUB_ANSWERS: Record<string, { kind: string; ret: string }> = {
      CreateSteamPipe: { kind: 'FALLBACK', ret: ' 1' },
      ConnectToGlobalUser: { kind: 'FALLBACK', ret: ' 1' },
      BReleaseSteamPipe: { kind: 'STUB', ret: ' 0' },
      CreateLocalUser: { kind: 'STUB', ret: ' 0' },
      GetIPCCallCount: { kind: 'STUB', ret: ' 0' },
      BShutdownIfAllPipesClosed: { kind: 'STUB', ret: ' 0' },
      ReleaseUser: { kind: 'STUB', ret: '' },
      RunFrame: { kind: 'STUB', ret: '' }
    }

    it('no SteamClient method carries helperFlat; only the two pipe methods are wire (helperFallback 1)', () => {
      for (const m of manifests) {
        expect(m.mode).toBe('stub')
        for (const method of m.methods) {
          expect(method.helperFlat).toBeUndefined()
          const wired = ['CreateSteamPipe', 'ConnectToGlobalUser'].includes(
            method.name
          )
          if (wired) {
            expect(method.mode).toBe('wire')
            expect(method.helperFallback).toBe(1)
          } else {
            expect(method.mode).toBeUndefined()
          }
        }
      }
    })

    it('x64 non-lookup bodies return the pinned value with the pinned note kind', () => {
      for (const iface of ['SteamClient017', 'SteamClient014']) {
        for (const [name, want] of Object.entries(STUB_ANSWERS)) {
          const b = fnBody(shim, `vt_${iface}_${name}`)
          expect(b).toContain(`GAMELIB_STUBCALL_KIND_${want.kind});`)
          if (want.ret === '') expect(b).not.toContain('return')
          else expect(b).toContain(`\n  return${want.ret};`)
          expect(b).not.toContain('#if')
        }
      }
    })

    it('every lookup resolves by exact version with the x64 null-object fallback', () => {
      let seen = 0
      for (const m of [c17, c14]) {
        for (const method of m.methods) {
          if (!/GetISteam/.test(method.name)) continue
          if (!method.params.some((p) => p.type === 'const char*')) continue
          const b = fnBody(shim, `vt_${m.interface}_${method.name}`)
          expect(b).toContain('resolve_iface_by_exact_version(pchVersion)')
          expect(b).toContain('x64_null_object_for_version(pchVersion)')
          seen++
        }
      }
      expect(seen).toBeGreaterThan(0)
    })

    it('no vt_SteamClient body contains bridge_transact(', () => {
      const all = generateShimC(manifests)
      const re = /static [^\n]*vt_SteamClient\d+_\w+\([^\n]*\{\n[\s\S]*?\n\}\n/g
      let n = 0
      for (const m of all.matchAll(re)) {
        expect(m[0]).not.toContain('bridge_transact(')
        n++
      }
      expect(n).toBeGreaterThan(100)
    })

    it('the dispatch header has no SteamClient case', () => {
      expect(generateDispatchHeader(manifests)).not.toContain('SteamClient0')
    })

    it('generation refuses a SteamClient wire method with no helperFallback', () => {
      const bad: InterfaceManifestV2 = JSON.parse(JSON.stringify(c17))
      const m = bad.methods.find((x) => x.name === 'BReleaseSteamPipe')!
      m.mode = 'wire'
      expect(validateManifest(bad).join('\n')).toMatch(
        /SteamClient has no wire path since Phase 56 \(quick 261102-ht4\)/
      )
      // the shipped manifests pass the guard
      for (const real of manifests) {
        expect(validateManifest(real).join('\n')).not.toContain(
          'no wire path since Phase 56'
        )
      }
    })

    it('SteamClient014 has 29 slots equal in shape to 017 slots 0-28', () => {
      const strip = (n: string) => n.replace(/^DEPRECATED_/, '')
      expect(c14.methods).toHaveLength(29)
      for (let i = 0; i < 29; i++) {
        const a = at(c14.methods, i, 'c14.methods')
        const b = at(c17.methods, i, 'c17.methods')
        expect(strip(a.name)).toBe(strip(b.name))
        expect(a.returnKind).toBe(b.returnKind)
        expect(a.params.length).toBe(b.params.length)
      }
    })

    it('ordinals.json carries SteamClient014 without moving existing ordinals', () => {
      const ords = JSON.parse(
        readFileSync(join(SDK_DIR, 'ordinals.json'), 'utf-8')
      )
      expect(ords.SteamClient014).toBe(22)
      expect(ords.SteamClient017).toBe(16)
    })

    it('a stub-mode SteamClient GetISteam* keeps the local lookup', () => {
      const b = fnBody(shim, 'vt_SteamClient017_GetISteamUser')
      expect(b).toContain('x64_null_object_for_version(')
      expect(b).not.toContain(RETIRED_FLAG)
      expect(b).not.toContain('bridge_transact(')
    })

    it('still refuses a pointer return outside the SteamClient family', () => {
      const bad: InterfaceManifestV2 = JSON.parse(JSON.stringify(isteamuser))
      const m = bad.methods.find((x) => x.name === 'GetHSteamUser')!
      m.returnKind = 'pointer'
      m.returns = 'void*'
      expect(() => generateDispatchHeader([bad])).toThrow(/unsupported/)
    })

    it('a non-SteamClient wire method has no SteamStub flag', () => {
      expect(generateShimC([isteamuser])).not.toContain(RETIRED_FLAG)
    })

    it('logs no CSteamID or 64-bit values on the SteamClient path', () => {
      for (const m of [c17, c14]) {
        for (const method of m.methods) {
          expect(['uint64', 'int64', 'class']).not.toContain(method.returnKind)
        }
      }
    })

    it('shim and dispatch table hashes agree for the real manifest set', () => {
      const all = loadAllManifests()
      const s = generateShimC(all).match(/BRIDGE_SHIM_TABLE_HASH "([0-9a-f]+)"/)
      const d = generateDispatchHeader(all).match(
        /BRIDGE_DISPATCH_TABLE_HASH "([0-9a-f]+)"/
      )
      expect(s![1]).toBe(d![1])
      expect(s![1]).toBe(computeWireTableHash(all))
    })
  })
})

// ---------------------------------------------------------------------------
// Phase 53 (53-04): the generated flat C API
// ---------------------------------------------------------------------------

type FlatMethod = InterfaceManifestV2['methods'][number]

function flatMethod(
  slot: number,
  name: string,
  returns: string,
  returnKind: FlatMethod['returnKind'],
  params: Array<[string, string]> = [],
  extra: Partial<FlatMethod> = {}
): FlatMethod {
  return {
    slot,
    name,
    returns,
    returnKind,
    // quick 261120-rdo: these x64-only fixtures now also reach emitX86NullObjects,
    // which fails closed on an sret return whose stackBytes cannot hold the hidden
    // pointer. A class return carries that 4-byte pointer on i386.
    stackBytes: returnKind === 'class' ? 4 : 0,
    params: params.map(([type, pname]) => ({ type, name: pname })),
    ...extra
  }
}

function flatFixture(
  iface: string,
  ordinal: number,
  methods: FlatMethod[],
  family = 'Fx'
): InterfaceManifestV2 {
  return {
    schemaVersion: 2,
    interface: iface,
    family,
    ordinal,
    arches: ['x64'],
    mode: 'stub',
    complete: true,
    source: { kind: 'synthetic', ref: 'test', file: 'test' },
    methods
  }
}

function functionBody(c: string, signaturePrefix: string): string {
  const start = c.indexOf(signaturePrefix)
  expect(start).toBeGreaterThanOrEqual(0)
  const end = c.indexOf('\n}\n', start)
  return c.slice(start, end + 3)
}

describe('Phase 53 flat API', () => {
  const real = loadAllManifests()

  it("dispatches every version of a two-version family from self, with each version's own slot and return type", () => {
    const m = [
      flatFixture('Fx001', 901, [
        flatMethod(0, 'A', 'int32', 'int32'),
        flatMethod(1, 'B', 'int32', 'int32'),
        flatMethod(2, 'C', 'int32', 'int32'),
        flatMethod(3, 'Foo', 'int32', 'int32')
      ]),
      flatFixture('Fx002', 902, [
        flatMethod(0, 'A', 'int32', 'int32'),
        flatMethod(1, 'B', 'int32', 'int32'),
        flatMethod(2, 'C', 'int32', 'int32'),
        flatMethod(3, 'D', 'int32', 'int32'),
        flatMethod(4, 'E', 'int32', 'int32'),
        flatMethod(5, 'Foo', 'int32', 'int32')
      ])
    ]
    const c = generateShimC(m)
    const body = functionBody(c, 'int32_t SteamAPI_IFx_Foo(')
    expect(body).toContain('self == (void *)&g_fx001_instance')
    expect(body).toContain('self == (void *)&g_fx002_instance')
    expect(body).toContain('vt[3]')
    expect(body).toContain('vt[5]')
    expect(body).toContain('int32_t (*)(void *)')
  })

  it('an sret method passes a zeroed local as the hidden out pointer and returns it in RAX', () => {
    const c = generateShimC(real)
    expect(c).toContain('uint64_t SteamAPI_ISteamUser_GetSteamID(void *self)')
    const body = functionBody(
      c,
      'uint64_t SteamAPI_ISteamUser_GetSteamID(void *self)'
    )
    expect(body).toContain('uint64_t out = 0;')
    expect(body).toContain('(void * (*)(void *, void *))')
    expect(body).toContain('(self, &out)')
    expect(body).toContain('return out;')
    expect(body).not.toContain('(uint64_t (*)(void *))')
  })

  it('a position whose type differs between versions is widened; each case keeps its own signature and casts', () => {
    const m = [
      flatFixture('Fx001', 901, [
        flatMethod(0, 'Foo', 'int32', 'int32', [['int32', 'a']]),
        flatMethod(1, 'Flag', 'int32', 'int32', [['bool', 'b']])
      ]),
      flatFixture('Fx002', 902, [
        flatMethod(0, 'Foo', 'int32', 'int32', [
          ['int32', 'a'],
          ['void*', 'b']
        ]),
        flatMethod(1, 'Flag', 'int32', 'int32', [['uint32', 'b']])
      ])
    ]
    const c = generateShimC(m)
    const foo = functionBody(c, 'int32_t SteamAPI_IFx_Foo(')
    expect(foo).toMatch(
      /SteamAPI_IFx_Foo\(void \*self, int32_t a1, void \* a2\)/
    )
    expect(foo).toContain('(int32_t (*)(void *, int32_t))vt[0]')
    expect(foo).toContain('(int32_t (*)(void *, int32_t, void *))vt[0]')
    const flag = functionBody(c, 'int32_t SteamAPI_IFx_Flag(')
    expect(flag).toContain('SteamAPI_IFx_Flag(void *self, uint64_t a1)')
    expect(flag).toContain('(bool)(uint8_t)a1')
    expect(flag).toContain('(uint32_t)(uint32_t)a1')
  })

  it('refuses an XMM/GPR mix at one position unless that version is listed; a listed version is left undispatched', () => {
    const m = [
      flatFixture('Fx001', 901, [
        flatMethod(0, 'Foo', 'int32', 'int32', [['float', 'a']])
      ]),
      flatFixture('Fx002', 902, [
        flatMethod(0, 'Foo', 'int32', 'int32', [['int32', 'a']])
      ])
    ]
    expect(() => generateShimC(m)).toThrow(/Fx\.Foo\.Fx00[12]/)
    const c = generateShimC(m, { unrepresentable: ['Fx.Foo.Fx001'] })
    expect(c).toContain('not dispatched: Fx.Foo.Fx001')
    const body = functionBody(c, 'int32_t SteamAPI_IFx_Foo(')
    expect(body).toContain('g_fx002_instance')
    expect(body).not.toContain('g_fx001_instance')
  })

  it('every lifecycle export is x64-only bar the Source engine names, and ManualDispatch has real bodies that never touch the bridge (58-11)', () => {
    const c = generateShimC(real)
    const x64Start = c.indexOf('Steamworks.NET lifecycle no-ops')
    const guardOpen = c.indexOf('#if defined(__x86_64__)', x64Start)
    expect(guardOpen).toBeGreaterThan(x64Start)
    const guardEnd = c.indexOf('#endif', guardOpen)
    const block = c.slice(guardOpen, guardEnd)
    const x64Def = generateDefFile(real, 'x64')
    const x86Def = generateDefFile(real, 'x86')
    for (const name of LIFECYCLE_NOOP_EXPORTS) {
      expect(block).toMatch(new RegExp(`[ *]${name}\\(`))
      expect(x64Def.split('\n')).toContain(name)
      expect(x86Def.split('\n').includes(name)).toBe(
        X86_SOURCE_ENGINE_EXPORTS.includes(name)
      )
    }
    for (const name of [
      'SteamAPI_ManualDispatch_GetNextCallback',
      'SteamAPI_ManualDispatch_GetAPICallResult'
    ]) {
      expect(block).not.toContain(`int ${name}(void) { return 0; }`)
    }
    expect(block).toContain('return gl_md_get_next(pCallbackMsg);')
    expect(block).toContain('return gl_md_get_api_call_result(')
    expect(block).toContain('gl_md_init();')
    expect(block).toContain('gl_md_run_frame();')
    expect(block).toContain('gl_md_free_last();')
    expect(block).not.toContain('bridge_transact')
  })

  it('the five ManualDispatch exports stay in the x64 .def exactly once and out of x86 (58-11, D-11)', () => {
    const names = [
      'SteamAPI_ManualDispatch_FreeLastCallback',
      'SteamAPI_ManualDispatch_GetAPICallResult',
      'SteamAPI_ManualDispatch_GetNextCallback',
      'SteamAPI_ManualDispatch_Init',
      'SteamAPI_ManualDispatch_RunFrame'
    ]
    const x64 = generateDefFile(real, 'x64').split('\n')
    const x86 = generateDefFile(real, 'x86').split('\n')
    for (const n of names) {
      expect(x64.filter((l) => l === n)).toHaveLength(1)
      expect(x86).not.toContain(n)
      expect(LIFECYCLE_NOOP_EXPORTS).toContain(n)
    }
    expect(Object.keys(MANUAL_DISPATCH_EXPORT_BODIES).sort()).toEqual(names)
  })

  it('ISteamUtils polling is shimLocal: no helper case for IsAPICallCompleted / GetAPICallResult (58-11)', () => {
    expect(SHIM_LOCAL_BODIES['SteamUtils.IsAPICallCompleted']).toContain(
      'gl_md_is_api_call_completed('
    )
    expect(SHIM_LOCAL_BODIES['SteamUtils.GetAPICallResult']).toContain(
      'gl_md_get_api_call_result('
    )
    const c = generateShimC(real)
    expect(c).toContain('return gl_md_is_api_call_completed(hSteamAPICall')
    const header = generateDispatchHeader(real)
    expect(header).not.toMatch(/IsAPICallCompleted|GetAPICallResult/)
  })

  it('a float parameter keeps its real type in the signature and the call cast', () => {
    const m = [
      flatFixture('Fx001', 901, [
        flatMethod(0, 'Set', 'bool', 'int32', [
          ['const char*', 'n'],
          ['float', 'f']
        ])
      ])
    ]
    const body = functionBody(generateShimC(m), 'bool SteamAPI_IFx_Set(')
    expect(body).toContain('float a2')
    expect(body).toContain('(int (*)(void *, const char *, float))')
    expect(body).toContain('(float)a2')
    expect(body).not.toMatch(/uint32_t dummy/)
  })

  it('names overload pairs from the numeric parameter type', () => {
    const methods = [
      flatMethod(0, 'GetStat', 'bool', 'int32', [['int32*', 'p']]),
      flatMethod(1, 'GetStat_2', 'bool', 'int32', [['float*', 'p']]),
      flatMethod(2, 'GetBig', 'bool', 'int32', [['int64_t*', 'p']]),
      flatMethod(3, 'GetBig_2', 'bool', 'int32', [['double*', 'p']]),
      flatMethod(4, 'SetStat', 'bool', 'int32', [['int32', 'p']]),
      flatMethod(5, 'SetStat_2', 'bool', 'int32', [['float', 'p']])
    ]
    const names = methods.map((x) => flatMethodName('Fx', x, methods))
    expect(names).toEqual([
      'GetStatInt32',
      'GetStatFloat',
      'GetBigInt64',
      'GetBigDouble',
      'SetStatInt32',
      'SetStatFloat'
    ])
  })

  it('a class return wider than 8 bytes is emitted via the hidden pointer (53-10), 8 stays in RAX', () => {
    const wide = [
      flatFixture('Fx001', 901, [
        flatMethod(0, 'Big', 'Big_t', 'class', [], { structSize: 16 })
      ])
    ]
    expect(generateShimC(wide)).toContain(
      'void * SteamAPI_IFx_Big(void *ret, void *self)'
    )
    const ok = [
      flatFixture('Fx001', 901, [
        flatMethod(0, 'Id', 'CSteamID', 'class', [], { structSize: 8 })
      ])
    ]
    expect(() => generateShimC(ok)).not.toThrow()
  })

  it('flat ISteamClient_GetISteamUser answers NULL for an unknown version and reports it', () => {
    const c = generateShimC(real)
    const body = functionBody(c, 'void * SteamAPI_ISteamClient_GetISteamUser(')
    expect(body).toContain('resolve_iface_by_exact_version')
    expect(body).toContain('flat_report_unknown_version')
    expect(body).toContain('return NULL')
    expect(body).not.toContain('g_x64_null_object_instance')
    expect(c).toContain('#define BRIDGE_CONTROL_SLOT_REPORT_VERSION 4')
    expect(c).toContain('BRIDGE_CONTROL_SLOT_REPORT_VERSION, req')
  })

  it("an unknown or NULL self returns the return type's zero", () => {
    const m = [
      flatFixture('Fx001', 901, [
        flatMethod(0, 'N', 'int32', 'int32'),
        flatMethod(1, 'P', 'void*', 'pointer'),
        flatMethod(2, 'V', 'void', 'void')
      ])
    ]
    const c = generateShimC(m)
    expect(functionBody(c, 'int32_t SteamAPI_IFx_N(')).toMatch(/return 0;\n}/)
    expect(functionBody(c, 'void * SteamAPI_IFx_P(')).toMatch(/return 0;\n}/)
    expect(functionBody(c, 'void SteamAPI_IFx_V(')).toMatch(/return;\n}/)
  })

  it('flat bodies are x64-only: the x86 .def carries none, the x64 .def carries each name once', () => {
    const c = generateShimC(real)
    const flatStart = c.indexOf('Steamworks flat C API (53-04')
    expect(c.slice(flatStart, flatStart + 200)).toContain('Win64 only')
    expect(
      c.slice(c.indexOf('#if', flatStart), c.indexOf('#if', flatStart) + 30)
    ).toContain('#if defined(__x86_64__)')
    const x86 = generateDefFile(real, 'x86').split('\n')
    expect(x86.filter((n) => n.startsWith('SteamAPI_ISteam'))).toEqual([])
    const x64 = generateDefFile(real, 'x64').split('\n')
    const { names } = emitFlatExports(real)
    expect(names.length).toBeGreaterThan(400)
    for (const n of names) {
      expect(x64.filter((l) => l === n)).toHaveLength(1)
    }
  })

  it('IsSteamRunningOnSteamDeck is exported and answers false through the SteamUtils010 stub', () => {
    const c = generateShimC(real)
    expect(generateDefFile(real, 'x64').split('\n')).toContain(
      'SteamAPI_ISteamUtils_IsSteamRunningOnSteamDeck'
    )
    const body = functionBody(
      c,
      'bool SteamAPI_ISteamUtils_IsSteamRunningOnSteamDeck('
    )
    expect(body).toContain('g_steamutils010_instance')
  })

  describe('generateShimTablesRs (90.2-08, ruling 3)', () => {
    const committedRs = readFileSync(
      join(__dirname, '..', '..', SHIM_TABLES_RS_PATH),
      'utf-8'
    )

    it('the committed shim_tables.rs equals a fresh generation (drift check)', () => {
      expect(committedRs).toBe(generateShimTablesRs(real))
    })

    it('carries the do-not-edit header naming the generator and the five consts', () => {
      const rs = generateShimTablesRs(real)
      expect(rs.startsWith('// GENERATED FILE -- DO NOT EDIT BY HAND.\n')).toBe(
        true
      )
      expect(rs).toContain('meta/gen_vtables.ts')
      expect(rs).toContain('ruling 3')
      for (const c of [
        'pub const SHIM86_EXPORTS: &[&str] = &[',
        'pub const SHIM64_EXPORTS: &[&str] = &[',
        'pub const SHIM86_SERVED: &[(&str, &str, ServedMode)] = &[',
        'pub const SHIM64_SERVED: &[(&str, &str, ServedMode)] = &[',
        'pub const SHIM86_NULL_OBJECT_VERSIONS: &[&str] = &['
      ]) {
        expect(rs).toContain(c)
      }
      expect(rs.endsWith('];\n')).toBe(true)
    })

    it('lists the x86 and x64 .def names, sorted', () => {
      const rs = generateShimTablesRs(real)
      const listOf = (name: string): string[] => {
        const start = rs.indexOf(`pub const ${name}: &[&str] = &[\n`)
        const body = rs.slice(start, rs.indexOf('];', start))
        return [...body.matchAll(/^ {4}"([^"]+)",$/gm)].map((x) => x[1] ?? '')
      }
      for (const [name, arch] of [
        ['SHIM86_EXPORTS', 'x86'],
        ['SHIM64_EXPORTS', 'x64']
      ] as const) {
        const defNames = generateDefFile(real, arch)
          .split('\n')
          .slice(2)
          .filter(Boolean)
        expect(listOf(name)).toEqual([...defNames].sort())
      }
    })

    it('SHIM86_NULL_OBJECT_VERSIONS lists the versions of every manifest that does not target x86, sorted (95-07)', () => {
      const rs = generateShimTablesRs(real)
      const start = rs.indexOf(
        'pub const SHIM86_NULL_OBJECT_VERSIONS: &[&str] = &[\n'
      )
      expect(start).toBeGreaterThan(-1)
      const body = rs.slice(start, rs.indexOf('];', start))
      const listed = [...body.matchAll(/^ {4}"([^"]+)",$/gm)].map(
        (x) => x[1] ?? ''
      )
      expect(listed.length).toBeGreaterThan(0)
      expect(listed).toEqual(
        real
          .filter((m) => !m.arches.includes('x86'))
          .map((m) => m.interface)
          .sort()
      )
    })

    it('served rows: one per manifest of the arch, cfg family spelling, wire iff any method is wire', () => {
      const x64 = servedInterfaceRows(real, 'x64')
      expect(x64.map((r) => r.version)).toEqual(
        real
          .filter((m) => m.arches.includes('x64'))
          .map((m) => m.interface)
          .sort()
      )
      expect(x64.find((r) => r.version === 'SteamMatchMaking009')).toEqual({
        version: 'SteamMatchMaking009',
        family: 'SteamMatchMaking',
        mode: 'wire'
      })
      expect(
        x64.find((r) => r.version === 'SteamMatchMakingServers002')?.mode
      ).toBe('stub')
      // SteamClient017's manifest default is stub but it carries wire methods.
      expect(x64.find((r) => r.version === 'SteamClient017')?.mode).toBe('wire')
    })
  })

  it('the existing null-object pins are untouched', () => {
    const c = generateShimC(real)
    expect(c).toMatch(
      /#if defined\(__x86_64__\)\nvoid \*SteamInternal_CreateInterface/
    )
    expect(c).toContain('return (void *)&g_x64_null_object_instance;')
  })

  it('the flat client lookup and every manifest helperFlat agree on the derived name', () => {
    expect(() => emitFlatExports(real)).not.toThrow()
  })
})

describe('CR-01 / WR-01 / WR-07 / WR-08: struct returns on the x64 flat path (53-10)', () => {
  const real = loadAllManifests()
  const classMethod = (name: string, size: number | undefined, slot = 0) =>
    flatMethod(slot, name, 'Big_t', 'class', [['int32', 'n']], {
      structSize: size
    })

  it('53-10 CR-01 hidden pointer: a 16-byte class return takes the Win64 hidden-pointer form', () => {
    const c = generateShimC([
      flatFixture('Fx001', 901, [classMethod('Get', 16)])
    ])
    const body = functionBody(
      c,
      'void * SteamAPI_IFx_Get(void *ret, void *self'
    )
    expect(body).toContain('self == (void *)&g_fx001_instance')
    expect(body).toContain('(self, ret, (int32_t)a1)')
    expect(body).toContain('return ret;')
    expect(body).toContain('memset(ret, 0, 16);')
    expect(body).not.toContain('uint64_t out')
  })

  it('53-10 CR-01 RAX path: 2-byte and 8-byte class returns keep the uint64_t out form with self first', () => {
    for (const size of [1, 2, 4, 8]) {
      const c = generateShimC([
        flatFixture('Fx001', 901, [classMethod('Get', size)])
      ])
      const body = functionBody(c, 'uint64_t SteamAPI_IFx_Get(void *self')
      expect(body).toContain('uint64_t out = 0;')
      expect(body).toContain('return out;')
    }
  })

  it('53-10 CR-01 odd size: 3, 5, 6, 7 and 20 take the hidden-pointer form', () => {
    for (const size of [3, 5, 6, 7, 20, 40]) {
      expect(isRaxStructSize(size)).toBe(false)
      const c = generateShimC([
        flatFixture('Fx001', 901, [classMethod('Get', size)])
      ])
      expect(c).toContain('void * SteamAPI_IFx_Get(void *ret, void *self')
      expect(c).toContain(`memset(ret, 0, ${size});`)
    }
    for (const size of [1, 2, 4, 8]) expect(isRaxStructSize(size)).toBe(true)
    expect(isHiddenPointerFlatReturn(classMethod('Get', 16))).toBe(true)
    expect(isHiddenPointerFlatReturn(classMethod('Get', 8))).toBe(false)
  })

  it('53-10 WR-07: an unsized class return fails closed from emitFlatExports', () => {
    const m = flatFixture('Fx001', 901, [classMethod('Get', undefined)])
    expect(() => emitFlatExports([m])).toThrow(/Fx001.*Get.*fail closed/)
  })

  it('53-10 WR-08: validateManifest refuses an x64 manifest whose method leads with `_ret`; x86-only still validates', () => {
    const withRet = (arches: Array<'x86' | 'x64'>) => {
      const m = flatFixture('Fx001', 901, [
        flatMethod(0, 'Get', 'Big_t', 'pointer', [['Big_t*', '_ret']])
      ])
      return { ...m, arches }
    }
    const errs = validateManifest(withRet(['x64']))
    expect(errs.join('\n')).toMatch(
      /Fx001.*Get.*_ret.*returnKind 'class' with structSize/
    )
    expect(
      validateManifest(withRet(['x86'])).filter((e) => e.includes('_ret'))
    ).toEqual([])
  })

  it('53-10: no x64 committed manifest models a struct return as a leading `_ret` param', () => {
    const offenders: string[] = []
    for (const m of real) {
      if (!m.arches.includes('x64')) continue
      for (const x of m.methods) {
        if (x.params[0]?.name === '_ret')
          offenders.push(`${m.interface}.${x.name}`)
      }
    }
    expect(offenders).toEqual([])
  })

  it('53-10 reconcile mix: versions mixing a RAX-sized and a hidden-pointer struct return throw', () => {
    const m = [
      flatFixture('Fx001', 901, [classMethod('Get', 8)]),
      flatFixture('Fx002', 902, [classMethod('Get', 16)])
    ]
    expect(() => emitFlatExports(m)).toThrow(/Fx.*Get/)
  })
  it('53-10: x64 vtable class return of 2 bytes is sret (MSVC member rule), flat stays RAX', () => {
    const c = generateShimC(real)
    const vt = functionBody(c, 'vt_SteamInput006_GetDigitalActionData(')
    expect(vt).toMatch(/\(void \*self, void \*sretOut, /)
    expect(vt).toContain('memset(sretOut, 0, 2);')
    expect(vt).toContain('return sretOut;')
    const flat = functionBody(
      c,
      'uint64_t SteamAPI_ISteamInput_GetDigitalActionData(void *self'
    )
    expect(flat).toContain('uint64_t out = 0;')
  })

  it('53-10 WR-01: x64 vtable stubs for the remodelled Input006/GameServer methods zero and return the caller buffer', () => {
    const c = generateShimC(real)
    for (const [name, size] of [
      ['vt_SteamInput006_GetAnalogActionData(', 16],
      ['vt_SteamInput006_GetMotionData(', 40],
      ['vt_SteamGameServer014_GetPublicIP(', 20],
      ['vt_SteamGameServer015_GetPublicIP(', 20]
    ] as const) {
      const vt = functionBody(c, name)
      expect(vt).toContain(`memset(sretOut, 0, ${size});`)
      expect(vt).toContain('return sretOut;')
    }
    expect(c).toContain(
      'void * SteamAPI_ISteamInput_GetAnalogActionData(void *ret, void *self'
    )
    expect(c).toContain(
      'void * SteamAPI_ISteamGameServer_GetPublicIP(void *ret, void *self'
    )
  })
  describe('53-14: GetAuthSessionTicket forward (D-53-06)', () => {
    const user21: InterfaceManifestV2 = JSON.parse(
      readFileSync(join(SDK_DIR, 'isteamuser021.manifest.json'), 'utf-8')
    )
    const methodOf = (m: InterfaceManifestV2, name: string) =>
      m.methods.find((x) => x.name === name)!
    const body = (c: string, fn: string): string => {
      const m = c.match(
        new RegExp(`${fn}\\(void \\*self[^{]*\\) \\{[\\s\\S]*?\\n\\}`)
      )
      expect(m).not.toBeNull()
      return m![0]
    }
    const c = generateShimC([isteamuser, user21])
    const dispatch = generateDispatchHeader([isteamuser, user21])
    const caseBody = (label: string): string => {
      const start = dispatch.indexOf(`// ${label}\n`)
      expect(start).toBeGreaterThan(-1)
      return dispatch.slice(start, dispatch.indexOf('\n    }\n', start))
    }

    it('manifests are valid and forward both methods on both versions', () => {
      expect(validateManifest(isteamuser)).toEqual([])
      expect(validateManifest(user21)).toEqual([])
      for (const m of [isteamuser, user21]) {
        const g = methodOf(m, 'GetAuthSessionTicket')
        expect(g.mode).toBe('wire')
        expect(g.helperFlat).toBe('SteamAPI_ISteamUser_GetAuthSessionTicket')
        const buf = g.params.find((p) => p.name === 'pTicket')!
        expect(buf.kind).toBe('out-buffer')
        expect(buf.sizeParam).toBe('cbMaxTicket')
        expect(g.params.find((p) => p.name === 'pcbTicket')!.kind).toBe(
          'out-value'
        )
        const cancel = methodOf(m, 'CancelAuthTicket')
        expect(cancel.mode).toBe('wire')
        expect(cancel.helperFlat).toBe('SteamAPI_ISteamUser_CancelAuthTicket')
      }
    })

    it.each(['SteamUser023', 'SteamUser021'])(
      '%s shim stub sends only the capped capacity + cb, never a pointer, and bounds the copy',
      (iface) => {
        const b = body(c, `vt_${iface}_GetAuthSessionTicket`)
        expect(b).toContain('cap_pTicket')
        expect(b).toContain('WIRE_OUT_BUFFER_MAX_BYTES')
        expect(b).toContain('if (copyLen > cap_pTicket) copyLen = cap_pTicket;')
        expect(b).toContain('(cbMaxTicket < 0) ? 0u')
        expect(b).toContain('if (pcbTicket != NULL) *pcbTicket = 0;')
        expect(b).not.toMatch(
          /memcpy\(argbuf[^;]*&(pTicket|pcbTicket|pSteamNetworkingIdentity)\b/
        )
        expect(b).toContain('uint8_t argbuf[8];')
      }
    )

    it('CancelAuthTicket forwards hAuthTicket as a value', () => {
      for (const iface of ['SteamUser023', 'SteamUser021']) {
        const b = body(c, `vt_${iface}_CancelAuthTicket`)
        expect(b).toContain('memcpy(argbuf + argOff, &hAuthTicket, 4);')
        expect(b).toContain('bridge_transact(')
      }
    })

    it('helper calls the native flat function with 5 args, NULL identity last, on BOTH versions', () => {
      expect(dispatch).toContain(
        'typedef uint32_t (*BDFlatFn_SteamUser023_GetAuthSessionTicket_t)(void *, void *, int32_t, uint32_t *, const void *);'
      )
      expect(dispatch).toContain(
        'typedef uint32_t (*BDFlatFn_SteamUser021_GetAuthSessionTicket_t)(void *, void *, int32_t, uint32_t *, const void *);'
      )
      for (const iface of ['SteamUser023', 'SteamUser021']) {
        const cs = caseBody(`${iface}.GetAuthSessionTicket`)
        expect(cs).toMatch(
          new RegExp(
            `g_bd_flat_${iface}_GetAuthSessionTicket\\(g_bd_self_steamuser0\\d\\d, g_bd_flat_${iface}_GetAuthSessionTicket_pTicket_buf, arg_cbMaxTicket, &arg_pcbTicket, NULL\\)`
          )
        )
        // the game-side identity pointer is never decoded from the wire
        expect(cs).not.toContain('arg_pSteamNetworkingIdentity')
        // out-buffer: native size arg is pulled back to the clamped capacity
        expect(cs).toContain('arg_cbMaxTicket = (int32_t)cap_pTicket')
        // response: ret, pcbTicket, then [len][bytes] bounded by min(pcb, cap)
        expect(cs).toContain('if ((uint32_t)arg_pcbTicket < outLen_pTicket)')
      }
    })

    it('helperTrailingNullArgs is derived from the policy arity (021 has 3 params, native has 4)', () => {
      expect(
        methodOf(user21, 'GetAuthSessionTicket').helperTrailingNullArgs
      ).toBe(1)
      expect(
        methodOf(isteamuser, 'GetAuthSessionTicket').helperTrailingNullArgs
      ).toBeUndefined()
    })

    it('validateManifest rejects null-in on a non-identity pointer', () => {
      const bad: InterfaceManifestV2 = JSON.parse(JSON.stringify(isteamuser))
      const g = bad.methods.find((x) => x.name === 'GetAuthSessionTicket')!
      g.params.find((p) => p.name === 'pcbTicket')!.kind = 'null-in'
      expect(validateManifest(bad).some((e) => /null-in/.test(e))).toBe(true)
    })
  })

  describe('55-01: GetAuthTicketForWebApi forward (P55-1)', () => {
    const methodOf = (m: InterfaceManifestV2, name: string) =>
      m.methods.find((x) => x.name === name)!
    const body = (c: string, fn: string): string => {
      const m = c.match(
        new RegExp(`${fn}\\(void \\*self[^{]*\\) \\{[\\s\\S]*?\\n\\}`)
      )
      expect(m).not.toBeNull()
      return m![0]
    }
    const dispatch = generateDispatchHeader([isteamuser])
    const caseBody = (label: string): string => {
      const start = dispatch.indexOf(`// ${label}\n`)
      expect(start).toBeGreaterThan(-1)
      return dispatch.slice(start, dispatch.indexOf('\n    }\n', start))
    }

    it('A: manifest slot 14 is wire with an in-string pchIdentity', () => {
      expect(validateManifest(isteamuser)).toEqual([])
      const g = methodOf(isteamuser, 'GetAuthTicketForWebApi')
      expect(g.mode).toBe('wire')
      expect(g.helperFlat).toBe('SteamAPI_ISteamUser_GetAuthTicketForWebApi')
      expect(g.params.find((p) => p.name === 'pchIdentity')!.kind).toBe(
        'in-string'
      )
    })

    it('B: wire-policy entry has in-string identity and no helperNativeArgs', () => {
      const policy = JSON.parse(
        readFileSync(join(SDK_DIR, 'wire-policy.json'), 'utf-8')
      )
      expect(policy.SteamUser.GetAuthTicketForWebApi).toEqual({
        helperFlat: 'SteamAPI_ISteamUser_GetAuthTicketForWebApi',
        params: { pchIdentity: { kind: 'in-string' } }
      })
    })

    it('C: shim body is no longer the stub and calls bridge_transact', () => {
      const b = body(
        generateShimC([isteamuser]),
        'vt_SteamUser023_GetAuthTicketForWebApi'
      )
      expect(b).toContain('bridge_transact(')
    })

    it('D: dispatch header calls the flat function', () => {
      expect(dispatch).toContain(
        'BDFlatFn_SteamUser023_GetAuthTicketForWebApi_t'
      )
      expect(caseBody('SteamUser023.GetAuthTicketForWebApi')).toContain(
        'g_bd_flat_SteamUser023_GetAuthTicketForWebApi('
      )
    })

    it('E: only the SteamUser023 manifest declares the method', () => {
      const withIt = readdirSync(SDK_DIR)
        .filter((f) => f.endsWith('.manifest.json'))
        .filter((f) =>
          readFileSync(join(SDK_DIR, f), 'utf-8').includes(
            'GetAuthTicketForWebApi'
          )
        )
      expect(withIt).toEqual(['isteamuser.manifest.json'])
    })
  })
})

describe('53-17 CR-01: hidden-pointer flat fallback never writes through a shim instance', () => {
  const real = loadAllManifests()
  const c = generateShimC(real)
  const body = functionBody(
    c,
    'void * SteamAPI_ISteamGameServer_GetPublicIP(void *ret'
  )

  it('53-17 CR-01: dispatches the dropped GameServer012 RAX form before the memset', () => {
    const at = body.indexOf(
      'if (ret == (void *)&g_steamgameserver012_instance)'
    )
    expect(at).toBeGreaterThan(-1)
    expect(body.slice(at)).toContain('(void *)(uintptr_t)')
    expect(at).toBeLessThan(body.indexOf('memset(ret, 0, 20)'))
  })

  it('53-17 CR-01: fallback order is NULL guard, 012 dispatch, instance guards, memset', () => {
    const iNull = body.indexOf('if (ret == NULL) return NULL;')
    const i012 = body.indexOf(
      'if (ret == (void *)&g_steamgameserver012_instance)'
    )
    const i014 = body.indexOf(
      'if (ret == (void *)&g_steamgameserver014_instance) return NULL;'
    )
    const i015 = body.indexOf(
      'if (ret == (void *)&g_steamgameserver015_instance) return NULL;'
    )
    const iMem = body.indexOf('memset(ret, 0, 20)')
    expect(iNull).toBeGreaterThan(-1)
    expect(iNull).toBeLessThan(i012)
    expect(i012).toBeLessThan(i014)
    expect(i014).toBeLessThan(iMem)
    expect(i015).toBeLessThan(iMem)
    expect(body).not.toContain(
      'if (ret == (void *)&g_steamgameserver012_instance) return NULL;'
    )
  })

  it('53-17 CR-01: a dropped RAX-form version that takes parameters fails closed', () => {
    const hidden = flatMethod(0, 'Get', 'Big_t', 'class', [['int32', 'n']], {
      structSize: 16
    })
    const rax = flatMethod(0, 'Get', 'Big_t', 'class', [['int32', 'n']], {
      structSize: 8
    })
    const m = [
      flatFixture('Fx001', 901, [hidden]),
      flatFixture('Fx002', 902, [rax])
    ]
    expect(() => emitFlatExports(m, ['Fx.Get.Fx002'])).toThrow(
      /Fx\.Get\.Fx002.*FLAT_UNREPRESENTABLE_CASES/
    )
  })

  describe('53-17 WR-01: zero-param dropped RAX-form version return kind', () => {
    const hidden = (): ReturnType<typeof flatMethod> =>
      flatMethod(0, 'Get', 'Big_t', 'class', [], { structSize: 16 })
    const withDropped = (
      method: ReturnType<typeof flatMethod>
    ): ReturnType<typeof emitFlatExports> =>
      emitFlatExports(
        [
          flatFixture('Fx001', 901, [hidden()]),
          flatFixture('Fx002', 902, [method])
        ],
        ['Fx.Get.Fx002']
      )

    it.each([
      ['class', flatMethod(0, 'Get', 'Big_t', 'class', [], { structSize: 8 })],
      ['float', flatMethod(0, 'Get', 'float', 'float')],
      ['double', flatMethod(0, 'Get', 'double', 'double')],
      ['void', flatMethod(0, 'Get', 'void', 'void')]
    ])('throws for a dropped %s return', (kind, method) => {
      let message = ''
      try {
        withDropped(method)
      } catch (e) {
        message = String(e)
      }
      expect(message).toMatch(/Fx002/)
      expect(message).toMatch(/Get/)
      expect(message).toContain(kind)
      expect(message).toContain('only integer/pointer scalars')
    })

    it('still dispatches a dropped int32 return before the memset', () => {
      const { c } = withDropped(flatMethod(0, 'Get', 'uint32', 'int32'))
      expect(c).toContain('if (ret == (void *)&g_fx002_instance)')
      expect(c).toContain(
        '(void *)(uintptr_t)((uint32_t (*)(void *))vt[0])(ret)'
      )
      expect(c.indexOf('g_fx002_instance')).toBeLessThan(
        c.indexOf('memset(ret, 0, 16)')
      )
    })

    it('still dispatches a dropped pointer return', () => {
      const { c } = withDropped(flatMethod(0, 'Get', 'void *', 'pointer'))
      expect(c).toContain('if (ret == (void *)&g_fx002_instance)')
      expect(c).toMatch(/\(void \*\s*\(\*\)\(void \*\)\)vt\[0\]/)
    })
  })

  it('53-17 CR-01: a hidden-pointer export with no dropped versions still guards NULL and served instances', () => {
    const hidden = flatMethod(0, 'Get', 'Big_t', 'class', [['int32', 'n']], {
      structSize: 16
    })
    const out = functionBody(
      generateShimC([flatFixture('Fx001', 901, [hidden])]),
      'void * SteamAPI_IFx_Get(void *ret'
    )
    const iNull = out.indexOf('if (ret == NULL) return NULL;')
    const iGuard = out.indexOf(
      'if (ret == (void *)&g_fx001_instance) return NULL;'
    )
    expect(iNull).toBeGreaterThan(-1)
    expect(iGuard).toBeGreaterThan(iNull)
    expect(out.indexOf('memset(ret, 0, 16)')).toBeGreaterThan(iGuard)
  })
})

describe('53-17 out-buffer hygiene (WR-02 / WR-03 / WR-04)', () => {
  const real = loadAllManifests()
  const stubOf = (c: string, fn: string): string => {
    const m = c.match(
      new RegExp(`${fn}\\(void \\*self[^{]*\\) \\{[\\s\\S]*?\\n\\}`)
    )
    expect(m).not.toBeNull()
    return m![0]
  }

  it('53-17 WR-02: *pcbTicket is stored after the buffer decode as min(declared, copied)', () => {
    const body = stubOf(
      generateShimC(real),
      'vt_SteamUser023_GetAuthSessionTicket'
    )
    expect(body).not.toContain('*pcbTicket = outVal;')
    const iCopy = body.indexOf('memcpy(pTicket, retbuf + respOff, copyLen);')
    const iStore = body.indexOf(
      '*pcbTicket = (lenVal_pcbTicket < copied_pTicket) ? lenVal_pcbTicket : copied_pTicket;'
    )
    expect(iCopy).toBeGreaterThan(-1)
    expect(iStore).toBeGreaterThan(iCopy)
    expect(body).toContain('uint32_t copied_pTicket = 0;')
  })

  it('53-17 WR-03: a char* out-buffer keeps its NUL inside capacity and skips it at capacity 0', () => {
    const body = stubOf(
      generateShimC([abiExercise]),
      'vt_AbiExercise001_GetDirTest_TESTONLY'
    )
    expect(body).toContain(
      'if (copyLen >= cap_pchDir) copyLen = cap_pchDir ? cap_pchDir - 1 : 0;'
    )
    expect(body).toContain("if (cap_pchDir > 0) pchDir[copyLen] = '\\0';")
  })

  it('53-17 WR-04: the helper zeroes the out-buffer scratch before the native call', () => {
    const h = generateDispatchHeader(real)
    const m = h.match(/memset\((\w+_buf), 0, (cap_\w+)\);/)
    expect(m).not.toBeNull()
    const at = h.indexOf(m![0])
    // the native call receiving the buffer comes after the memset
    const call = h.indexOf(`, ${m![1]}, arg_`, at)
    expect(call).toBeGreaterThan(at)
  })

  it('53-17: a plain out-value (not a lenParam) keeps the immediate decode-and-store', () => {
    const body = stubOf(
      generateShimC([abiExercise]),
      'vt_AbiExercise001_GetStatTest_TESTONLY'
    )
    expect(body).toContain('*pValue = outVal;')
    expect(body).not.toContain('lenVal_pValue')
  })
})

describe('quick 261025-kax (D-53-15): game init is reported over CONTROL slot 5', () => {
  const c = generateShimC(loadAllManifests())
  const fnBody = (name: string): string => {
    const start = c.indexOf(`\n${name}(`)
    const from = c.lastIndexOf('\n', start - 1)
    const end = c.indexOf('\n}\n', start)
    return c.slice(from, end)
  }

  it('defines slot 5 and the two fn codes', () => {
    expect(c).toContain('#define BRIDGE_CONTROL_SLOT_REPORT_INIT 5')
    expect(c).toContain('#define GAMELIB_INIT_FN_STEAMAPI_INIT 0')
    expect(c).toContain('#define GAMELIB_INIT_FN_STEAMINTERNAL_INIT 1')
    expect(CONTROL_SLOT.reportInit).toBe(5)
  })

  it('emits gamelib_bridge_hello and gamelib_report_init unguarded, before the flat-exports header', () => {
    const hdr = c.indexOf('// === Flat SteamAPI_* exports')
    const hello = c.indexOf('static int gamelib_bridge_hello(void)')
    const report = c.indexOf('static void gamelib_report_init(')
    expect(hello).toBeGreaterThan(-1)
    expect(report).toBeGreaterThan(-1)
    expect(hello).toBeLessThan(hdr)
    expect(report).toBeLessThan(hdr)
    // not inside any #if block at that point
    for (const idx of [hello, report]) {
      const pre = c.slice(0, idx)
      const opens = (pre.match(/^#if/gm) ?? []).length
      const closes = (pre.match(/^#endif/gm) ?? []).length
      expect(opens).toBe(closes)
    }
  })

  it('caps shim reports at 8 per process', () => {
    const i = c.indexOf('static void gamelib_report_init(')
    const b = c.slice(i, c.indexOf('\n}\n', i))
    expect(b).toMatch(/>= 8/)
    expect(b).toContain('BRIDGE_CONTROL_SLOT_REPORT_INIT')
  })

  it('SteamAPI_Init keeps the marker keepalive, says hello, reports only on success', () => {
    const b = fnBody('int SteamAPI_Init')
    expect(b).toContain('g_gamelib_shim_marker')
    expect(b).toContain('gamelib_bridge_hello()')
    expect(b).toMatch(
      /if \(ok\) gamelib_report_init\(GAMELIB_INIT_FN_STEAMAPI_INIT/
    )
  })

  it('SteamInternal_SteamAPI_Init reports code 1 with ret 0 on success only', () => {
    const b = fnBody('int SteamInternal_SteamAPI_Init')
    expect(b).toContain('gamelib_bridge_hello()')
    expect(b).toContain('GAMELIB_INIT_FN_STEAMINTERNAL_INIT, 0')
    expect(b).not.toContain('SteamAPI_Init()')
  })

  it('SteamAPI_InitFlat is unchanged and does not report', () => {
    expect(c).toContain(
      'int SteamAPI_InitFlat(char *pErrMsg) { (void)pErrMsg; return 0; }'
    )
  })
})

describe('quick 261025-t7i: x64-only legacy CSteamworks64 exports', () => {
  const manifests = loadAllManifests()
  const c = generateShimC(manifests)
  const SIX = [
    'SteamAPI_InitSafe',
    'SteamGameServer_InitSafe',
    'Steam_RunCallbacks',
    'Steam_RegisterInterfaceFuncs',
    'Steam_GetHSteamUserCurrent',
    'g_pSteamClientGameServer'
  ]
  const fnBody = (name: string): string => {
    const start = c.indexOf(`\n${name}(`)
    const from = c.lastIndexOf('\n', start - 1)
    const end = c.indexOf('\n}\n', start)
    return c.slice(from, end)
  }
  const exportNames = (def: string): string[] =>
    def
      .split('\n')
      .slice(def.split('\n').indexOf('EXPORTS') + 1)
      .map((l) => l.trim())
      .filter(Boolean)

  it('lists exactly the six names', () => {
    expect([...LEGACY_CSTEAMWORKS_X64_EXPORTS].sort()).toEqual([...SIX].sort())
  })

  it('the x64 .def exports all six, the x86 .def only SteamAPI_InitSafe (261230-f4k)', () => {
    const x64 = exportNames(generateDefFile(manifests, 'x64'))
    const x86 = exportNames(generateDefFile(manifests, 'x86'))
    for (const n of SIX) {
      expect(x64).toContain(n)
      expect(x86.includes(n)).toBe(n === 'SteamAPI_InitSafe')
    }
  })

  it('the generated Rust export table names them (x86: only SteamAPI_InitSafe)', () => {
    const rs = generateShimTablesRs(manifests)
    const x64Start = rs.indexOf('pub const SHIM64_EXPORTS: &[&str] = &[\n')
    const x64Body = rs.slice(x64Start, rs.indexOf('];', x64Start))
    const x86Start = rs.indexOf('pub const SHIM86_EXPORTS: &[&str] = &[\n')
    const x86Body = rs.slice(x86Start, rs.indexOf('];', x86Start))
    for (const n of SIX) {
      expect(x64Body).toContain(`"${n}"`)
      expect(x86Body.includes(`"${n}"`)).toBe(n === 'SteamAPI_InitSafe')
    }
  })

  it('SteamAPI_InitSafe says hello and reports init code 2 once, never calling SteamAPI_Init', () => {
    expect(c).toContain('#define GAMELIB_INIT_FN_STEAMAPI_INITSAFE 2')
    const b = fnBody('int SteamAPI_InitSafe')
    expect(b).toContain('gamelib_bridge_hello()')
    expect(b).toContain('gamelib_report_init(GAMELIB_INIT_FN_STEAMAPI_INITSAFE')
    expect(b).not.toContain('SteamAPI_Init(')
    expect(b.match(/gamelib_report_init\(/g)).toHaveLength(1)
  })

  it('the other five answer as designed, all inside the x64 guard', () => {
    expect(c).toContain('int SteamGameServer_InitSafe(void) { return 0; }')
    expect(c).toContain('int Steam_GetHSteamUserCurrent(void) { return 1; }')
    expect(c).toContain('void Steam_RunCallbacks(void) { }')
    expect(c).toContain('void Steam_RegisterInterfaceFuncs(void) { }')
    const data = c.indexOf('void *g_pSteamClientGameServer = NULL;')
    expect(data).toBeGreaterThan(-1)
    const pre = c.slice(0, data)
    const depth =
      (pre.match(/^#if/gm) ?? []).length - (pre.match(/^#endif/gm) ?? []).length
    expect(depth).toBeGreaterThan(0)
    expect(pre.slice(pre.lastIndexOf('#if'))).toContain('__x86_64__')
  })
})

describe('quick 261230-f4k: the x86 names a Source engine game imports', () => {
  const manifests = loadAllManifests()
  const c = generateShimC(manifests)
  // Measured over every import table in Portal's install (appId 400).
  const EIGHT = [
    'SteamAPI_GetSteamInstallPath',
    'SteamAPI_InitSafe',
    'SteamAPI_SetBreakpadAppID',
    'SteamAPI_SetMiniDumpComment',
    'SteamAPI_SetTryCatchCallbacks',
    'SteamAPI_UseBreakpadCrashHandler',
    'SteamAPI_WriteMiniDump',
    'SteamGameServer_GetIPCCallCount'
  ]

  it('the x86 .def exports each of the eight once', () => {
    expect(X86_SOURCE_ENGINE_EXPORTS).toEqual(EIGHT)
    const x86 = generateDefFile(manifests, 'x86').split('\n')
    for (const n of EIGHT) expect(x86.filter((l) => l === n)).toHaveLength(1)
  })

  it('each has one body inside an i386 guard, and InitSafe says hello there', () => {
    const at = c.indexOf('uint32_t SteamGameServer_GetIPCCallCount(void)')
    const open = c.lastIndexOf('#if defined(', at)
    expect(c.slice(open)).toMatch(/^#if defined\(__i386__\)/)
    const block = c.slice(open, c.indexOf('#endif', open))
    for (const n of EIGHT) {
      expect(
        block.match(new RegExp(`[ *]${n}\\(void\\) \\{`, 'g'))
      ).toHaveLength(1)
    }
    expect(block).toContain('gamelib_bridge_hello()')
  })
})

describe('callback registry (P55-3) source pins', () => {
  const src = generateCallbackRegistryC()
  const header = readFileSync(
    join(__dirname, '../../native/steam-bridge/helper/gamelib_cbqueue.h'),
    'utf8'
  )

  it('interpolates the measured MSVC slot and offsets', () => {
    expect(src).toContain(
      `#define GL_CB_VSLOT_RUN_1ARG ${MSVC_CCALLBACKBASE_VSLOT_RUN_1ARG}`
    )
    const { x86, x64 } = MSVC_CCALLBACKBASE_OFFSETS
    expect(src).toContain(`#define GL_CB_FLAGS_OFF ${x86.flags}`)
    expect(src).toContain(`#define GL_CB_ICALLBACK_OFF ${x86.iCallback}`)
    expect(src).toContain(`#define GL_CB_FLAGS_OFF ${x64.flags}`)
    expect(src).toContain(`#define GL_CB_ICALLBACK_OFF ${x64.iCallback}`)
  })

  it('pins capacity and throttle constants', () => {
    expect(src).toContain('GL_CB_REGISTRY_CAPACITY 512')
    expect(src).toContain('GL_CB_DRAIN_MIN_INTERVAL_MS 30')
  })

  it('is transport- and lock-agnostic', () => {
    expect(src).not.toContain('bridge_transact')
    expect(src).not.toContain('g_bridge_lock')
    expect(src).not.toContain('#include')
  })

  it('mirrors the helper queue sizes and allowlist rows', () => {
    const def = (name: string) =>
      Number(new RegExp(`#define ${name} (\\d+)`).exec(header)![1])
    const max = def('GL_CBQ_MAX_PARAM_BYTES')
    const id = def('GL_CBQ_ID_GET_TICKET_FOR_WEB_API_RESPONSE')
    const usrId = def('GL_CBQ_ID_USER_STATS_RECEIVED')
    const usrSize = def('GL_CBQ_USR_WIN_SIZE')
    expect(CALLBACK_DRAIN_RESP_MAX_BYTES).toBe(12 + max)
    expect(CALLBACK_RELAY_TABLE.slice(0, 2)).toEqual([
      { id, size: max, hold: false },
      { id: usrId, size: usrSize, hold: true }
    ])
    // one row serves both Windows DLLs: the measured sizes agree
    expect(usrSize).toBe(USER_STATS_RECEIVED_LAYOUT.x64.size)
    expect(usrSize).toBe(USER_STATS_RECEIVED_LAYOUT.x86.size)
    // the helper allowlist carries the same two rows (wire sizes first)
    expect(header).toMatch(
      /GL_CBQ_ROW\(GL_CBQ_ID_GET_TICKET_FOR_WEB_API_RESPONSE, GL_CBQ_MAX_PARAM_BYTES,/
    )
    expect(header).toMatch(
      /GL_CBQ_ROW\(GL_CBQ_ID_USER_STATS_RECEIVED, GL_CBQ_USR_WIN_SIZE,/
    )
  })

  it('relays the 14 broadcast ids with measured sizes, never held (58-10)', () => {
    const ids = [
      503, 504, 505, 506, 507, 512, 513, 1202, 1203, 1221, 1222, 1251, 1252,
      1281
    ]
    for (const bid of ids) {
      const row = CALLBACK_RELAY_TABLE.find((r) => r.id === bid)
      expect(row?.hold).toBe(false)
      // wire size == the helper's WIN size define for the same struct
      const layout = Object.values(CALLBACK_LAYOUTS).find((l) => l.id === bid)!
      expect(row?.size).toBe(layout.x64.size)
      expect(layout.x64.size).toBe(layout.x86.size) // one row per both DLLs
      expect(row?.arches).toBeUndefined()
      expect(src).toContain(`{${bid}, ${layout.x64.size}u, 0, 0u}`)
      expect(2572).toBeGreaterThanOrEqual(row!.size)
    }
    // helper allowlist wire sizes: every GL_CBQ_*_WIN_SIZE appears as a row size
    const winSizes = [
      ...header.matchAll(/#define GL_CBQ_(?!USR_)\w+_WIN_SIZE (\d+)/g)
    ]
      .map((m) => Number(m[1]))
      .sort((a, b) => a - b)
    const relaySizes = CALLBACK_RELAY_TABLE.filter((r) => ids.includes(r.id))
      .map((r) => r.size)
      .sort((a, b) => a - b)
    for (const sz of relaySizes) expect(winSizes).toContain(sz)
  })

  it('relays GameLobbyJoinRequested_t (333) held, and not 337 (58-18, D-09)', () => {
    const l = CALLBACK_LAYOUTS.GameLobbyJoinRequested_t
    const row = CALLBACK_RELAY_TABLE.find((r) => r.id === 333)
    expect(row).toEqual({
      id: 333,
      size: l.x64.size,
      hold: true,
      holdExpiryMs: 60000
    })
    expect(l.x64.size).toBeLessThanOrEqual(CALLBACK_HELD_MAX_BYTES)
    expect(src).toContain(`{333, ${l.x64.size}u, 1, 60000u}`)
    expect(header).toContain('GL_CBQ_ROW(GL_CBQ_ID_GAME_LOBBY_JOIN_REQUESTED,')
    // 337 was not observed on the wired bridge: no relay row, no helper row
    expect(CALLBACK_RELAY_TABLE.some((r) => r.id === 337)).toBe(false)
    expect(header).not.toMatch(/GL_CBQ_ROW\(337/)
  })

  it('emits a row for the x64 DLL only when its x86 size differs', () => {
    expect(CALLBACK_RELAY_TABLE.filter((r) => r.arches === 'x64')).toHaveLength(
      0
    )
    expect(src).not.toContain('#if !defined(__i386__)\n  {')
  })

  it('call-result registry: constants, table and slot 11 contract (58-10)', () => {
    const crHeader = readFileSync(
      join(__dirname, '../../native/steam-bridge/helper/gamelib_callresult.h'),
      'utf8'
    )
    const maxParam = Number(
      /#define GL_CBQ_MAX_PARAM_BYTES (\d+)/.exec(header)![1]
    )
    // the helper expression is 4 + 8 + 4 + 4 + 4 + max param bytes
    expect(crHeader).toContain(
      '#define GL_CR_DRAIN_RESP_MAX_BYTES (4 + 8 + 4 + 4 + 4 + GL_CBQ_MAX_PARAM_BYTES)'
    )
    expect(CALL_RESULT_DRAIN_RESP_MAX_BYTES).toBe(4 + 8 + 4 + 4 + 4 + maxParam)
    expect(CALL_RESULT_TABLE.map((r) => r.id)).toEqual([
      513, 510, 504, 3401, 1331, 1332
    ])
    expect(CALL_RESULT_TABLE.some((r) => r.id === 168)).toBe(false)
    // 510 stays call-result-only: never observed as a broadcast
    expect(CALLBACK_RELAY_TABLE.some((r) => r.id === 510)).toBe(false)
    expect(CALL_RESULT_REGISTRY_CAPACITY).toBe(64)
    expect(CALL_RESULT_HELD_SLOTS).toBe(16)
    expect(CALL_RESULT_HELD_EXPIRY_MS).toBe(10000)
    expect(src).toContain(
      `#define GL_CB_VSLOT_RUN_3ARG ${MSVC_CCALLBACKBASE_VSLOT_RUN_3ARG}`
    )
    expect(src).toContain('gl_cb_transport_drain_cr(')
    expect(src).toContain('{513, 16u},')
  })

  it('never holds a credential-bearing id; the hold row fits the held slot', () => {
    expect(CALLBACK_RELAY_TABLE.find((r) => r.id === 168)?.hold).toBe(false)
    expect(src).toContain('{168, 2572u, 0, 0u}')
    expect(src).toContain(
      `{1101, ${USER_STATS_RECEIVED_LAYOUT.x64.size}u, 1, 0u}`
    )
    expect(CALLBACK_HELD_MAX_BYTES).toBeGreaterThanOrEqual(
      USER_STATS_RECEIVED_LAYOUT.x64.size
    )
  })

  it('reports through the embedder hook only (declared by the embedder, never defined here)', () => {
    expect(src).toContain('gl_cb_report_dispatch(')
    expect(src).not.toMatch(/static void gl_cb_report_dispatch\(/)
  })
})

describe('quick k51: RequestCurrentStats notify and dispatch report (shim)', () => {
  const c = generateShimC(loadAllManifests())
  const fallbackBodies = [
    ...c.matchAll(
      /static [^\n]*THISCALL (vt_(?!X86Null_)[A-Za-z0-9_]*_RequestCurrentStats)\([^\n]*\{\n[\s\S]*?\n\}\n/g
    )
  ]

  it('defines slots 9 and 10 equal to CONTROL_SLOT', () => {
    expect(c).toContain('#define BRIDGE_CONTROL_SLOT_REQUEST_CURRENT_STATS 9')
    expect(c).toContain('#define BRIDGE_CONTROL_SLOT_REPORT_CB_DISPATCH 10')
    expect(CONTROL_SLOT.requestCurrentStats).toBe(9)
    expect(CONTROL_SLOT.reportCbDispatch).toBe(10)
  })

  it('every SteamUserStats RequestCurrentStats fallback calls the notify after the stubcall note and still returns 1', () => {
    const wanted = real.filter(
      (m) =>
        m.family === 'SteamUserStats' &&
        m.methods.some(
          (x) => x.name === 'RequestCurrentStats' && x.helperFallback === true
        )
    )
    expect(wanted.length).toBeGreaterThan(0)
    expect(fallbackBodies).toHaveLength(wanted.length)
    for (const m of fallbackBodies) {
      const body = m[0]
      const noteAt = body.indexOf('gamelib_stubcall_note(')
      const notifyAt = body.indexOf('  gamelib_request_current_stats();')
      expect(noteAt).toBeGreaterThan(-1)
      expect(notifyAt).toBeGreaterThan(noteAt)
      expect(body.indexOf('return 1;')).toBeGreaterThan(notifyAt)
    }
  })

  it('nothing else calls gamelib_request_current_stats', () => {
    const calls = [...c.matchAll(/gamelib_request_current_stats\(\)/g)]
    // the definition is `(void)`, so only the call sites match: one per fallback body
    expect(calls).toHaveLength(fallbackBodies.length)
  })

  it('the notify is declared before the first vtable stub and has no one-shot latch', () => {
    const defAt = c.indexOf(
      '__attribute__((noinline)) static void gamelib_request_current_stats(void) {'
    )
    expect(defAt).toBeGreaterThan(-1)
    expect(defAt).toBeLessThan(
      c.indexOf(
        at(at(fallbackBodies, 0, 'fallbackBodies'), 0, 'first fallback body')
      )
    )
    const def = c.slice(defAt, c.indexOf('\n}\n', defAt))
    expect(def).toContain('BRIDGE_CONTROL_SLOT_REQUEST_CURRENT_STATS')
    expect(def).not.toContain('Interlocked')
  })

  it('the embedder defines the report hook before the registry, budgeted per id', () => {
    const hookAt = c.indexOf('static void gl_cb_report_dispatch(')
    expect(hookAt).toBeGreaterThan(-1)
    expect(hookAt).toBeLessThan(c.indexOf('static void gl_cb_run_callbacks('))
    const hook = c.slice(hookAt, c.indexOf('\n}\n', hookAt))
    expect(hook).not.toContain('> 16')
    expect(hook).toContain(
      'id != 1202 && InterlockedIncrement(&g_gl_cb_report_n[i]) > 4'
    )
    expect(hook).toContain('gl_cb_report_ids[i] == id')
    const idsLine = group(
      /gl_cb_report_ids\[\] = \{([^}]*)\}/.exec(c),
      1,
      'report ids'
    )
    const ids = idsLine.split(',').map((x) => Number(x.trim()))
    const union = [
      ...new Set([
        ...CALLBACK_RELAY_TABLE.map((r) => r.id),
        ...CALL_RESULT_TABLE.map((r) => r.id)
      ])
    ]
    expect(ids).toEqual(union)
    expect(ids).not.toContain(703)
    const deliver = c.slice(
      c.indexOf('static int gl_cr_deliver('),
      c.indexOf('\n}\n', c.indexOf('static int gl_cr_deliver('))
    )
    expect(deliver).toContain('gl_cb_report_dispatch(id, 1, 2)')
    const md = c.slice(
      c.indexOf('static int gl_md_get_api_call_result('),
      c.indexOf('\n}\n', c.indexOf('static int gl_md_get_api_call_result('))
    )
    expect(
      md.indexOf('gl_cb_report_dispatch((int32_t)iExpected, 1, 2)')
    ).toBeGreaterThan(md.lastIndexOf('GL_CB_UNLOCK();'))
    expect(hook).toContain('BRIDGE_CONTROL_SLOT_REPORT_CB_DISPATCH')
  })

  it.each<[string, () => string]>([
    ['generateShimC output', () => generateShimC(loadAllManifests())],
    [
      'committed steam_api_shim.c',
      () =>
        readFileSync(
          join(
            __dirname,
            '..',
            '..',
            'native',
            'steam-bridge',
            'generated',
            'steam_api_shim.c'
          ),
          'utf-8'
        )
    ]
  ])(
    '(%s) the report hook exempts 1202 from the per-id budget (quick-261101-ip5)',
    (_l, getSource) => {
      const src = getSource()
      const hookAt = src.indexOf('static void gl_cb_report_dispatch(')
      expect(hookAt).toBeGreaterThan(-1)
      const hook = src.slice(hookAt, src.indexOf('\n}\n', hookAt))
      expect(hook).toContain(
        'id != 1202 && InterlockedIncrement(&g_gl_cb_report_n[i]) > 4'
      )
      expect(hook).toContain('gl_cb_report_ids[i] == id')
      expect(hook).toContain('if (i == ')
      expect(hook).not.toContain('> 16')
      const idsLine = group(
        /gl_cb_report_ids\[\] = \{([^}]*)\}/.exec(src),
        1,
        'report ids'
      )
      const ids = idsLine.split(',').map((x) => Number(x.trim()))
      expect(ids).toContain(1202)
      expect(ids).not.toContain(703)
    }
  )
})

describe('callback delivery wiring (P55-6)', () => {
  const c = generateShimC(loadAllManifests())
  const bodyOf = (sig: string): string => {
    const start = c.indexOf(sig)
    expect(start).toBeGreaterThan(-1)
    return c.slice(start, c.indexOf('\n}', start) + 2)
  }

  it('defines drain slot 6 equal to CONTROL_SLOT.drainCallbacks', () => {
    expect(c).toContain('#define BRIDGE_CONTROL_SLOT_DRAIN_CALLBACKS 6')
    expect(CONTROL_SLOT.drainCallbacks).toBe(6)
  })

  it('transport drain is bridge_transact on slot 6 and returns it directly', () => {
    const b = bodyOf('static int gl_cb_transport_drain(')
    expect(b).toContain(
      'return bridge_transact(BRIDGE_CONTROL_ORDINAL, BRIDGE_CONTROL_SLOT_DRAIN_CALLBACKS, NULL, 0,'
    )
  })

  it('call-result transport is bridge_transact on slot 11 (58-10)', () => {
    expect(c).toContain('#define BRIDGE_CONTROL_SLOT_DRAIN_CALL_RESULTS 11')
    const b = bodyOf('static int gl_cb_transport_drain_cr(')
    expect(b).toContain(
      'return bridge_transact(BRIDGE_CONTROL_ORDINAL, BRIDGE_CONTROL_SLOT_DRAIN_CALL_RESULTS, NULL, 0,'
    )
  })

  it('server-event transport is bridge_transact on slot 12 for the 64-bit shim (58-21)', () => {
    expect(c).toContain('#define BRIDGE_CONTROL_SLOT_DRAIN_SERVER_EVENTS 12')
    expect(CONTROL_SLOT.drainServerEvents).toBe(12)
    const b = bodyOf('static int gl_cb_transport_drain_mms(')
    expect(b).toContain(
      'return bridge_transact(BRIDGE_CONTROL_ORDINAL, BRIDGE_CONTROL_SLOT_DRAIN_SERVER_EVENTS, NULL, 0,'
    )
    expect(bodyOf('static int gl_mms_transport(')).toContain(
      'bridge_transact(69, slot,'
    )
    // the request ordinal is the one ordinals.json assigned
    const ords = JSON.parse(
      readFileSync(join(SDK_DIR, 'ordinals.json'), 'utf-8')
    ) as Record<string, number>
    expect(ords.SteamMatchMakingServers003).toBe(69)
  })

  it('drains slot 12 from RunCallbacks and RunFrame (58-21)', () => {
    const rc = bodyOf('static void gl_cb_run_callbacks(')
    const rf = bodyOf('static void gl_md_run_frame(')
    expect(rc).toContain('GL_MMS_DRAIN(now);')
    expect(rf).toContain('GL_MMS_DRAIN(now);')
    expect(c).toContain('!GL_NET_CB_ANY() && !GL_MMS_ACTIVE()')
    expect(SHIM_LOCAL_BODIES['SteamNetworkingSockets.RunCallbacks']).toContain(
      'gl_cb_run_callbacks();'
    )
  })

  it('embeds the registry exactly once, after bridge_transact', () => {
    const reg = generateCallbackRegistryC()
    expect(c.split(reg).length - 1).toBe(1)
    expect(c.indexOf(reg)).toBeGreaterThan(
      c.indexOf('static int bridge_transact(')
    )
  })

  it('uses a registry lock distinct from g_bridge_lock', () => {
    expect(c).toContain('static SRWLOCK g_cb_registry_lock = SRWLOCK_INIT;')
    expect(c).toContain(
      '#define GL_CB_LOCK() AcquireSRWLockExclusive(&g_cb_registry_lock)'
    )
    expect(c).toContain(
      '#define GL_CB_UNLOCK() ReleaseSRWLockExclusive(&g_cb_registry_lock)'
    )
  })

  it('flat exports drive the registry', () => {
    expect(c).toContain(
      'void SteamAPI_RunCallbacks(void) { gl_cb_run_callbacks(); }'
    )
    expect(c).toContain('gl_cb_register(pCallback, iCallback);')
    expect(c).toContain('gl_cb_unregister(pCallback);')
  })

  it('Shutdown clears the registry only after releasing g_bridge_lock', () => {
    const b = bodyOf('void SteamAPI_Shutdown(void) {')
    const rel = b.indexOf('ReleaseSRWLockExclusive(&g_bridge_lock);')
    const clr = b.indexOf('gl_cb_clear_all();')
    expect(rel).toBeGreaterThan(-1)
    expect(clr).toBeGreaterThan(rel)
  })

  it('leaves out-of-scope surfaces unchanged', () => {
    expect(c).toContain(
      'void SteamAPI_RegisterCallResult(void *pCallback, uint64_t hAPICall) { gl_cr_register(pCallback, hAPICall); }'
    )
    expect(c).toContain(
      'void SteamAPI_UnregisterCallResult(void *pCallback, uint64_t hAPICall) { gl_cr_unregister(pCallback, hAPICall); }'
    )
    expect(c).toContain('void Steam_RunCallbacks(void) { }')
    expect(c).toContain('void SteamGameServer_RunCallbacks(void) { }')
    expect(c).toContain('return gl_md_get_next(pCallbackMsg);')
  })

  it('the manual-dispatch block is x64-only and runs RunCallbacks inert once enabled (58-11)', () => {
    const reg = generateCallbackRegistryC()
    expect(reg).toContain('gl_cb_running || gl_md_enabled ||')
    const fifo = reg.indexOf('typedef struct {\n  int32_t id;\n  uint32_t cub;')
    expect(reg.lastIndexOf('#if !defined(__i386__)', fifo)).toBeGreaterThan(-1)
    // bounded, static storage
    expect(reg).toContain('#define GL_MD_FIFO_CAP 32')
    expect(reg).toContain('#define GL_MD_RES_CAP 16')
  })
})

describe('bridge transport serialization (WR-04)', () => {
  const c = generateShimC(loadAllManifests())
  // Comments mention g_bridge_sock / g_bridge_lock / bridge_ensure_connected()
  // in prose, so every confinement check runs on comment-stripped text and all
  // offsets are computed on that same text.
  const code = c.replace(/\/\*[\s\S]*?\*\//g, '').replace(/(?<!:)\/\/.*$/gm, '')
  const spanOf = (sig: string): [number, number] => {
    const start = code.indexOf(sig)
    expect(start).toBeGreaterThan(-1)
    return [start, code.indexOf('\n}', start) + 2]
  }
  const allIndices = (token: string): number[] => {
    const out: number[] = []
    for (let i = code.indexOf(token); i !== -1; i = code.indexOf(token, i + 1))
      out.push(i)
    return out
  }
  const within = (i: number, [s, e]: [number, number]): boolean =>
    i >= s && i < e
  const callsOutsideDefinition = (fn: string): number[] => {
    const def = code.indexOf(`static int ${fn}(`) + 'static int '.length
    return allIndices(`${fn}(`).filter((i) => i !== def)
  }

  it('declares exactly one static g_bridge_lock', () => {
    expect(
      c.split('static SRWLOCK g_bridge_lock = SRWLOCK_INIT;').length - 1
    ).toBe(1)
  })

  it('bridge_transact holds the lock across bridge_transact_locked with no early return', () => {
    const start = c.indexOf('static int bridge_transact(')
    expect(start).toBeGreaterThan(-1)
    const b = c.slice(start, c.indexOf('\n}', start) + 2)
    const acq = b.indexOf('AcquireSRWLockExclusive(&g_bridge_lock);')
    const call = b.indexOf('bridge_transact_locked(')
    const rel = b.indexOf('ReleaseSRWLockExclusive(&g_bridge_lock);')
    const ret = b.indexOf('return')
    expect(acq).toBeGreaterThan(-1)
    expect(call).toBeGreaterThan(acq)
    expect(rel).toBeGreaterThan(call)
    expect(ret).toBeGreaterThan(rel)
    expect(b.split('return').length - 1).toBe(1)
  })

  it('transport functions are only reachable through the locked path', () => {
    const transact = spanOf('static int bridge_transact(')
    const locked = spanOf('static int bridge_transact_locked(')
    const once = spanOf('static int bridge_transact_once(')

    // quick 261230-vn4: two cloud-storage helpers run entirely under a lock
    // their callers hold; every call of each is checked for that below.
    const sendOnce = spanOf('static int gl_rs_send_once_locked(')
    const readLocked = spanOf('static uint32_t gl_rs_read_locked(')
    const readOnce = spanOf('static uint32_t gl_rs_read_once_locked(')
    const lockedCalls = callsOutsideDefinition('bridge_transact_locked')
    // 58-12: a large-response stub (58-06 `large`) calls the locked path
    // directly, but only with the lock held across the call.
    expect(lockedCalls.filter((i) => within(i, transact))).toHaveLength(1)
    const heldByCaller = [
      ...callsOutsideDefinition('gl_rs_send_once_locked'),
      // uint32_t return: its definition is dropped by span, not by name
      ...callsOutsideDefinition('gl_rs_read_locked').filter(
        (i) => !within(i, readLocked)
      )
    ]
    // The single-attempt read has one caller, which runs under the lock.
    for (const i of allIndices('gl_rs_read_once_locked(')) {
      expect(within(i, readOnce) || within(i, readLocked)).toBe(true)
    }
    expect(heldByCaller.length).toBeGreaterThan(0)
    for (const i of [
      ...lockedCalls.filter(
        (j) =>
          !within(j, transact) && !within(j, sendOnce) && !within(j, readOnce)
      ),
      ...heldByCaller
    ]) {
      const fnStart = code.lastIndexOf('\nstatic ', i)
      const before = code.slice(fnStart, i)
      const acq = before.lastIndexOf('AcquireSRWLockExclusive(&g_bridge_lock);')
      // Held AT the call: taken in this function and not released since.
      expect(acq).toBeGreaterThan(-1)
      expect(acq).toBeGreaterThan(
        before.lastIndexOf('ReleaseSRWLockExclusive(&g_bridge_lock);')
      )
      const after = code.slice(i, code.indexOf('\n}', i))
      const rel = after.indexOf('ReleaseSRWLockExclusive(&g_bridge_lock);')
      expect(rel).toBeGreaterThan(-1)
      // No way out between them that would leave the lock held.
      expect(before.slice(acq) + after.slice(0, rel)).not.toMatch(/\breturn\b/)
    }

    const onceCalls = callsOutsideDefinition('bridge_transact_once')
    expect(onceCalls.length).toBeGreaterThan(0)
    for (const i of onceCalls) {
      // gl_rs_send_once_locked is the one deliberate no-resend caller.
      expect(within(i, locked) || within(i, sendOnce)).toBe(true)
    }

    const connectCalls = callsOutsideDefinition('bridge_ensure_connected')
    expect(connectCalls.length).toBeGreaterThan(0)
    for (const i of connectCalls) expect(within(i, once)).toBe(true)
  })

  it('shared socket and request id are touched only inside transport or with the lock held', () => {
    const transport = [
      // WR-03: the per-socket handshake draws a request id; it runs only from
      // bridge_ensure_connected, i.e. already under the lock.
      spanOf('static int bridge_handshake('),
      spanOf('static int bridge_ensure_connected(void) {'),
      spanOf('static int bridge_transact_once('),
      spanOf('static int bridge_transact_locked('),
      // quick 261230-vn4: runs only with the lock held by its caller (pinned
      // by the test above).
      spanOf('static int gl_rs_send_once_locked(')
    ]
    const outside = (token: string, decl: string): number[] => {
      const declAt = code.indexOf(decl)
      expect(declAt).toBeGreaterThan(-1)
      return allIndices(token).filter(
        (i) =>
          !(i >= declAt && i < declAt + decl.length) &&
          !transport.some((s) => within(i, s))
      )
    }
    const lockHeld = (i: number): boolean => {
      const acq = code.lastIndexOf(
        'AcquireSRWLockExclusive(&g_bridge_lock);',
        i
      )
      const rel = code.lastIndexOf(
        'ReleaseSRWLockExclusive(&g_bridge_lock);',
        i
      )
      return acq > -1 && acq > rel
    }

    const sockOutside = outside(
      'g_bridge_sock',
      'static SOCKET g_bridge_sock = INVALID_SOCKET;'
    )
    // Not vacuous: SteamAPI_Shutdown closes the socket outside the transport.
    expect(sockOutside.length).toBeGreaterThan(0)
    for (const i of sockOutside) expect(lockHeld(i)).toBe(true)

    expect(
      outside('g_next_request_id', 'static uint32_t g_next_request_id = 1;')
    ).toHaveLength(0)
  })
})

describe('55 WR-02: bridge_transact_once malformed and oversized responses', () => {
  const c = generateShimC(loadAllManifests())
  const start = c.indexOf('static int bridge_transact_once(')
  expect(start).toBeGreaterThan(-1)
  const body = c.slice(start, c.indexOf('\n}\n', start) + 3)

  it('a frame shorter than request_id+status sets transportFailed before respLen is subtracted', () => {
    const guard = body.search(
      /if \(respLen < 5\) \{ \*transportFailed = 1; return 0; \}/
    )
    const subtraction = body.indexOf('respLen - 5')
    expect(guard).toBeGreaterThan(-1)
    expect(subtraction).toBeGreaterThan(-1)
    expect(guard).toBeLessThan(subtraction)
  })

  it('an oversized response drops the connection without flagging transportFailed (no resend of a non-idempotent request)', () => {
    const open = body.indexOf('if (retLen > retBufCap) {')
    expect(open).toBeGreaterThan(-1)
    const branch = body.slice(open, body.indexOf('\n  }\n', open) + 5)
    expect(branch).toContain('closesocket(g_bridge_sock);')
    expect(branch).toContain('g_bridge_sock = INVALID_SOCKET;')
    expect(branch).toContain('return 0;')
    expect(branch).not.toMatch(/\*transportFailed\s*=\s*1/)
    expect(branch.indexOf('closesocket')).toBeLessThan(
      branch.indexOf('return 0;')
    )
  })

  describe('quick 261026-rqb: string-return wire decode ([u32 len][bytes])', () => {
    const shimC = readFileSync(
      join(
        __dirname,
        '..',
        '..',
        'native',
        'steam-bridge',
        'generated',
        'steam_api_shim.c'
      ),
      'utf-8'
    )
    const generated = generateShimC(loadAllManifests())

    it('wire cap is 4 + the helper max and the decoded buffer always fits', () => {
      expect(STRING_RETURN_WIRE_BYTES).toBe(
        4 + DISPATCH_STRING_RETURN_MAX_BYTES
      )
      expect(DISPATCH_STRING_RETURN_MAX_BYTES).toBeLessThan(
        STRING_RETURN_BUF_BYTES
      )
      expect(generated).toContain(
        `#define STRING_RETURN_WIRE_BYTES ${STRING_RETURN_WIRE_BYTES}`
      )
    })

    it('decode is length-checked and never a raw copy', () => {
      const d = emitStringReturnDecode('b')
      expect(d).toContain('retlen < 4')
      expect(d).toContain('declLen > retlen - 4')
      expect(d).not.toContain('memcpy(b, retbuf, retlen)')
      expect(d).not.toContain('b[retlen]')
    })

    it.each<[string, string]>([
      ['generateShimC output', generated],
      ['committed shim', shimC]
    ])('(%s) every string thunk decodes via the shared emitter', (_l, src) => {
      expect(src).not.toContain('retbuf, retlen)')
      const thunks = [
        ...src.matchAll(
          /static const char \* THISCALL (vt_\w+)\([^)]*\) \{[\s\S]*?\n\}/g
        )
      ]
      const wired = thunks.filter((t) => t[0].includes('bridge_transact'))
      expect(wired.length).toBeGreaterThan(0)
      for (const t of wired) {
        expect(t[0]).toContain('uint8_t retbuf[STRING_RETURN_WIRE_BYTES]')
        expect(t[0]).toContain(emitStringReturnDecode(`${t[1]}_buf`))
      }
    })
  })
})

describe('WR-03: shim authenticates every socket with the per-launch secret', () => {
  const committedShim = readFileSync(
    join(
      __dirname,
      '..',
      '..',
      'native',
      'steam-bridge',
      'generated',
      'steam_api_shim.c'
    ),
    'utf-8'
  )

  const fnBodyOf = (src: string, signature: string): string => {
    const at = src.indexOf(signature)
    expect(at).toBeGreaterThan(-1)
    return src.slice(at, src.indexOf('\n}\n', at) + 3)
  }

  it.each<[string, () => string]>([
    ['generateShimC output', () => generateShimC(loadAllManifests())],
    ['committed shim', () => committedShim]
  ])(
    '(%s) parses secret=, handshakes every new socket, fails closed',
    (_l, get) => {
      const src = get()
      expect(src).toMatch(/#define BRIDGE_SECRET_HEX_LEN 64\b/)
      expect(src).toContain(
        'static char g_bridge_secret[BRIDGE_SECRET_HEX_LEN]'
      )
      expect(src).toContain('static int g_bridge_secret_loaded = 0;')

      // Parser: exact length and lowercase hex only.
      const parser = fnBodyOf(src, 'static void parse_bridge_port_from_buffer')
      expect(parser).toContain('lineLen == 7 + BRIDGE_SECRET_HEX_LEN')
      expect(parser).toContain('"secret="')
      expect(parser).toContain("ch >= 'a' && ch <= 'f'")
      expect(parser).not.toMatch(/ch >= 'A'/)

      // Connect path: no secret -> no connect; handshake before publishing.
      const connect = fnBodyOf(src, 'static int bridge_ensure_connected')
      const noSecretAt = connect.indexOf(
        'if (!g_bridge_secret_loaded) return 0;'
      )
      const connectAt = connect.indexOf('connect(s,')
      const handshakeAt = connect.indexOf('bridge_handshake(s)')
      const publishAt = connect.indexOf('g_bridge_sock = s;')
      expect(noSecretAt).toBeGreaterThan(-1)
      expect(connectAt).toBeGreaterThan(noSecretAt)
      expect(handshakeAt).toBeGreaterThan(connectAt)
      expect(publishAt).toBeGreaterThan(handshakeAt)
      expect(connect).toMatch(
        /!bridge_handshake\(s\)\) \{ closesocket\(s\); return 0; \}/
      )

      // The handshake is a HELLO that does not recurse into bridge_transact.
      const hs = fnBodyOf(src, 'static int bridge_handshake')
      expect(hs).toContain('BRIDGE_CONTROL_SLOT_HELLO')
      expect(hs).toContain('g_bridge_secret')
      expect(hs).not.toContain('bridge_transact')

      // The explicit HELLO sender carries the secret; none sends NULL, 0.
      // (D-20 removed the SteamStub entry point, the second sender.)
      expect(src).not.toContain('BRIDGE_CONTROL_SLOT_HELLO, NULL, 0')
      const helloCalls = src.match(
        /bridge_transact\(BRIDGE_CONTROL_ORDINAL, BRIDGE_CONTROL_SLOT_HELLO, [^;]*;/g
      )
      expect(helloCalls).toHaveLength(1)
      for (const c of helloCalls!) {
        expect(c).toContain(
          '(const uint8_t *)g_bridge_secret, BRIDGE_SECRET_HEX_LEN'
        )
      }
    }
  )
})

describe('quick 261027-jgs: STUBCALL first-call reporting in the shim', () => {
  const synthetic = (
    mode: 'stub' | 'wire',
    methods: InterfaceManifestV2['methods'],
    over: Partial<InterfaceManifestV2> = {}
  ): InterfaceManifestV2 => ({
    schemaVersion: 2,
    interface: 'StubCallExercise001',
    family: 'StubCallExercise',
    ordinal: 190,
    arches: ['x86', 'x64'],
    mode,
    complete: true,
    source: { kind: 'synthetic', ref: 'unit test', file: 'n/a' },
    methods,
    ...over
  })
  const fn = (c: string, name: string): string => {
    const m = c.match(
      new RegExp(
        `vt_StubCallExercise001_${name}\\([^{]*\\) \\{[\\s\\S]*?\\n\\}`
      )
    )
    expect(m).not.toBeNull()
    return m![0]
  }
  const stubManifest = synthetic('stub', [
    {
      slot: 0,
      name: 'SretStub',
      returns: 'S_t',
      returnKind: 'class',
      structSize: 16,
      stackBytes: 4,
      params: []
    },
    {
      slot: 1,
      name: 'StrStub',
      returns: 'const char *',
      returnKind: 'string',
      stackBytes: 0,
      params: []
    },
    {
      slot: 2,
      name: 'VoidStub',
      returns: 'void',
      returnKind: 'void',
      stackBytes: 4,
      params: []
    },
    {
      slot: 3,
      name: 'ValueStub',
      returns: 'int32',
      returnKind: 'int32',
      stackBytes: 0,
      params: []
    }
  ])

  it('emits one noinline reporter, the slot-8 define and the four kind defines in the preamble', () => {
    const c = generateShimC([stubManifest])
    expect(c).toContain('#define BRIDGE_CONTROL_SLOT_REPORT_STUB_CALL 8')
    expect(c).toContain('#define GAMELIB_STUBCALL_KIND_STUB 0')
    expect(c).toContain('#define GAMELIB_STUBCALL_KIND_FALLBACK 1')
    expect(c).toContain('#define GAMELIB_STUBCALL_KIND_OFFPATH 2')
    expect(c).toContain('#define GAMELIB_STUBCALL_KIND_NULL 3')
    expect(
      c.match(
        /__attribute__\(\(noinline\)\) static void gamelib_stubcall_note\(/g
      )
    ).toHaveLength(1)
    expect(c).toContain('InterlockedCompareExchange(&st[0], 1, 0) != 0')
    expect(c).toContain('InterlockedIncrement(&st[1]) > 3')
    expect(c).toContain('InterlockedExchange(&st[0], 0)')
  })

  it.each([
    ['SretStub', 3, 'memset(sretOut, 0, 16);', 'return sretOut;'],
    ['StrStub', 1, '(void)self;', 'return "";'],
    ['VoidStub', 2, '(void)self;', '}'],
    ['ValueStub', 3, '(void)self;', 'return 0;']
  ])(
    'stub %s reports kind=stub after its prelude and before its unchanged return',
    (name, slotOrIgnored, pre, ret) => {
      void slotOrIgnored
      const body = fn(generateShimC([stubManifest]), name)
      const slot = stubManifest.methods.find((m) => m.name === name)!.slot
      const decl = body.indexOf('static volatile LONG gamelib_sc[2];')
      const call = `gamelib_stubcall_note(gamelib_sc, "StubCallExercise001", "${name}", ${slot}, GAMELIB_STUBCALL_KIND_STUB);`
      expect(decl).toBeGreaterThan(-1)
      expect(decl).toBeLessThan(body.indexOf('(void)self;'))
      expect(body).toContain(call)
      expect(body.indexOf(pre)).toBeLessThanOrEqual(body.indexOf(call))
      expect(body.indexOf(call)).toBeLessThan(body.lastIndexOf(ret))
      expect(body).not.toContain('bridge_transact')
    }
  )

  it('both helperFallback shapes report kind=fallback', () => {
    const c = generateShimC([
      synthetic('wire', [
        {
          slot: 0,
          name: 'FbVoid',
          returns: 'void',
          returnKind: 'void',
          stackBytes: 0,
          params: [],
          helperFallback: 1
        },
        {
          slot: 1,
          name: 'FbBool',
          returns: 'bool',
          returnKind: 'int32',
          stackBytes: 0,
          params: [],
          helperFallback: 1
        }
      ])
    ])
    for (const [n, slot] of [
      ['FbVoid', 0],
      ['FbBool', 1]
    ] as const) {
      expect(fn(c, n)).toContain(
        `gamelib_stubcall_note(gamelib_sc, "StubCallExercise001", "${n}", ${slot}, GAMELIB_STUBCALL_KIND_FALLBACK);`
      )
    }
  })

  it('a plain wire method carries no report site', () => {
    const c = generateShimC([
      synthetic('wire', [
        {
          slot: 0,
          name: 'WireOnly',
          returns: 'int32',
          returnKind: 'int32',
          stackBytes: 0,
          params: []
        }
      ])
    ])
    expect(fn(c, 'WireOnly')).not.toContain('gamelib_stubcall_note')
  })

  it('SteamClient version lookups carry no report site; non-lookup methods carry the fallback/stub one', () => {
    const real017 = real.find((m) => m.interface === 'SteamClient017')!
    const c = generateShimC([real017])
    const lookup = c.match(
      /vt_SteamClient017_GetISteamUser\([^{]*\) \{[\s\S]*?\n\}/
    )
    expect(lookup).not.toBeNull()
    expect(lookup![0]).not.toContain('gamelib_stubcall_note')
    expect(c).toMatch(/GAMELIB_STUBCALL_KIND_FALLBACK\);\n\s*return 1;/)
    expect(c).toMatch(/GAMELIB_STUBCALL_KIND_STUB\);\n\s*return 0;/)
    expect(c).not.toContain('GAMELIB_STUBCALL_KIND_OFFPATH);')
  })

  it('rejects a non-identifier interface or method name before it becomes a C literal', () => {
    expect(() =>
      generateShimC([
        synthetic('stub', [
          {
            slot: 0,
            name: 'Bad"Name',
            returns: 'void',
            returnKind: 'void',
            stackBytes: 0,
            params: []
          }
        ])
      ])
    ).toThrow(/plain identifier|name/i)
  })

  it('real manifests: the report-site count equals the count computed from the manifests, each site matches its own interface/method/slot', () => {
    const c = generateShimC(real, { x64NullSretInventory: realInventory })
    let expected = 0
    const bySite = new Map<string, number>()
    for (const m of real) {
      for (const x of m.methods) {
        const lookup =
          m.family === 'SteamClient' &&
          x.name.replace(/^DEPRECATED_/, '').startsWith('GetISteam') &&
          x.params.some((p) => p.type === 'const char*')
        if (lookup) continue
        const mode = x.mode ?? m.mode
        if (
          x.helperFallback !== undefined ||
          mode === 'stub' ||
          m.family === 'SteamClient'
        ) {
          expected++
          bySite.set(`${m.interface}.${x.name}:${x.slot}`, 1)
        }
        // quick 261120-rdo: every non-lookup method of an x64-only manifest also
        // has a forced-stub x86 null clone `X86Null_<interface>` with its own site.
        if (!m.arches.includes('x86')) {
          expected++
          bySite.set(`X86Null_${m.interface}.${x.name}:${x.slot}`, 1)
        }
      }
    }
    const sites = [
      ...c.matchAll(
        /gamelib_stubcall_note\(gamelib_sc, "([A-Za-z0-9_]+)", "([A-Za-z0-9_]+)", (\d+), GAMELIB_STUBCALL_KIND_[A-Z]+\);/g
      )
    ]
    expect(sites).toHaveLength(expected)
    expect(expected).toBeGreaterThan(0)
    for (const [, iface, method, slot] of sites) {
      expect(bySite.has(`${iface}.${method}:${slot}`)).toBe(true)
    }
  })

  describe('x64 null-object identification (per-slot thunks + pool)', () => {
    const inv: NullSretInventory = {
      source: { kind: 'proton-lsteamclient', ref: 'unit test' },
      versions: {
        NullFamA001: {
          family: 'NullFamA',
          slotCount: 3,
          sret: [{ slot: 1, name: 'A', structSize: 16 }]
        }
      }
    }
    const cWith = generateShimC([abiExercise], { x64NullSretInventory: inv })
    const cWithout = generateShimC([abiExercise])

    it('emits the named table (generic first), pool, state array and noinline note even with no inventory', () => {
      for (const c of [cWith, cWithout]) {
        expect(c).toContain('#define GLIB_X64_NULL_POOL 32')
        expect(c).toContain('static SRWLOCK g_x64_null_pool_lock')
        expect(c).toMatch(
          /g_x64_null_call_state\[GLIB_X64_NULL_NAMED \+ GLIB_X64_NULL_POOL\]\[256\]\[2\]/
        )
        expect(c).toContain(
          '__attribute__((noinline)) static void x64_null_call_note(void *self, uint32_t slot) {'
        )
        expect(c).toMatch(
          /g_x64_null_named\[GLIB_X64_NULL_NAMED\] = \{\n {2}&g_x64_null_object_instance,/
        )
        expect(c).toMatch(
          /g_x64_null_named_ver\[GLIB_X64_NULL_NAMED\] = \{\n {2}"unknown",/
        )
      }
      expect(cWith).toContain('#define GLIB_X64_NULL_NAMED 2')
      expect(cWith).toContain('  &g_x64_null_nullfama001_instance,')
      expect(cWith).toContain('  "NullFamA001",')
      expect(cWithout).toContain('#define GLIB_X64_NULL_NAMED 1')
      expect(cWithout).not.toContain('x64_null_sret_note')
      expect(cWithout).not.toContain('vt_x64_null_sret_')
    })

    it('identifies self by address only and reports kind=null with a NULL method', () => {
      const m = cWith.match(
        /static void x64_null_call_note\(void \*self, uint32_t slot\) \{[\s\S]*?\n\}\n/
      )!
      expect(m).not.toBeNull()
      expect(m[0]).not.toMatch(/\*\s*\(?\s*\(?(?:vfn|struct)[^)]*\)?\s*self/)
      expect(m[0]).not.toContain('self->')
      expect(m[0]).toContain('if (slot >= 256) return;')
      expect(m[0]).toContain(
        'gamelib_stubcall_note(g_x64_null_call_state[idx][slot], ver, NULL, slot, GAMELIB_STUBCALL_KIND_NULL);'
      )
    })

    it('the lookup pools unknown versions under a leaf lock, releases it on every path, falls back to generic when full', () => {
      const m = cWith.match(
        /static void \*x64_null_object_for_version\(const char \*version\) \{[\s\S]*?\n\}\n/
      )!
      const f = m[0]
      expect(f).toContain('AcquireSRWLockExclusive(&g_x64_null_pool_lock);')
      expect(f.match(/AcquireSRWLockExclusive/g)).toHaveLength(1)
      expect(f.match(/ReleaseSRWLockExclusive/g)).toHaveLength(1)
      // No return between acquire and release.
      const between = f.slice(
        f.indexOf('AcquireSRWLockExclusive'),
        f.indexOf('ReleaseSRWLockExclusive')
      )
      expect(between).not.toMatch(/\breturn\b/)
      expect(between).not.toContain('bridge_transact')
      expect(f).toContain('g_x64_null_pool_used < GLIB_X64_NULL_POOL')
      expect(f).toContain("[n] = '\\0';")
      expect(
        f.trimEnd().endsWith('return (void *)&g_x64_null_object_instance;\n}')
      ).toBe(true)
    })
  })
})

describe('58-03 flatAccessorAliases', () => {
  const base = (
    over: Partial<InterfaceManifestV2> = {}
  ): InterfaceManifestV2 => ({
    schemaVersion: 2,
    interface: 'SteamAliasProbe001',
    family: 'SteamAliasProbe',
    ordinal: 60001,
    arches: ['x64'],
    mode: 'stub',
    complete: true,
    flatAccessor: 'SteamAPI_SteamAliasProbe_v001',
    source: { kind: 'proton-lsteamclient', ref: 'x', file: 'x' },
    methods: [],
    ...over
  })

  it('emits an alias as an extra export returning the same instance', () => {
    const m = base({ flatAccessorAliases: ['SteamAPI_SteamAliasprobe_v001'] })
    const shim = generateShimC([m])
    const re = (n: string) =>
      new RegExp(`void \\*${n}\\(void\\) \\{ return &(\\w+); \\}`)
    const a = shim.match(re('SteamAPI_SteamAlias[Pp]robe_v001'))
    const b = shim.match(re('SteamAPI_SteamAliasprobe_v001'))
    expect(a).not.toBeNull()
    expect(b).not.toBeNull()
    expect(b![1]).toBe(a![1])
    expect(generateDefFile([m], 'x64')).toContain(
      'SteamAPI_SteamAliasprobe_v001'
    )
  })

  it('rejects a malformed alias and a duplicate of another export', () => {
    const bad = base({ flatAccessorAliases: ['not-an-export'] })
    expect(validateManifest(bad, [bad]).join('\n')).toMatch(/not a valid/)
    const other = base({
      interface: 'SteamOtherProbe001',
      ordinal: 60002,
      flatAccessor: 'SteamAPI_Other_v001'
    })
    const dupOther = base({ flatAccessorAliases: ['SteamAPI_Other_v001'] })
    expect(validateManifest(dupOther, [dupOther, other]).join('\n')).toMatch(
      /duplicates an export of SteamOtherProbe001/
    )
    const dupSelf = base({
      flatAccessorAliases: ['SteamAPI_SteamAliasProbe_v001']
    })
    expect(validateManifest(dupSelf, [dupSelf]).join('\n')).toMatch(
      /own export/
    )
  })
})

describe('261113-spw SDK-spelling flat accessor aliases (Core Keeper EntryPointNotFound SteamAPI_SteamInventory_v003)', () => {
  const cases: Array<[string, string, string, string]> = [
    [
      'STEAMINVENTORY_INTERFACE_V003',
      'SteamAPI_STEAMINVENTORY_INTERFACE_V003',
      'SteamAPI_SteamInventory_v003',
      'g_steaminventory_interface_v003_instance'
    ],
    [
      'STEAMVIDEO_INTERFACE_V007',
      'SteamAPI_STEAMVIDEO_INTERFACE_V007',
      'SteamAPI_SteamVideo_v007',
      'g_steamvideo_interface_v007_instance'
    ],
    [
      'STEAMHTMLSURFACE_INTERFACE_VERSION_005',
      'SteamAPI_STEAMHTMLSURFACE_INTERFACE_VERSION_005',
      'SteamAPI_SteamHTMLSurface_v005',
      'g_steamhtmlsurface_interface_version_005_instance'
    ],
    [
      'SteamMatchMakingServers002',
      'SteamAPI_SteamMatchMakingServers_v002',
      'SteamAPI_SteamMatchmakingServers_v002',
      'g_steammatchmakingservers002_instance'
    ],
    [
      'STEAMVIDEO_INTERFACE_V002',
      'SteamAPI_STEAMVIDEO_INTERFACE_V002',
      'SteamAPI_SteamVideo_v002',
      'g_steamvideo_interface_v002_instance'
    ],
    [
      'SteamMatchGameSearch001',
      'SteamAPI_SteamMatchGameSearch_v001',
      'SteamAPI_SteamGameSearch_v001',
      'g_steammatchgamesearch001_instance'
    ]
  ]
  const generated = (f: string, enc: BufferEncoding) =>
    readFileSync(
      join(__dirname, '..', '..', 'native', 'steam-bridge', 'generated', f),
      enc
    )

  describe.each(cases)('%s', (iface, primary, alias, instance) => {
    const m = real.find((x) => x.interface === iface)

    it('A: manifest keeps primary and carries the SDK alias', () => {
      expect(m?.flatAccessor).toBe(primary)
      expect(m?.flatAccessorAliases).toEqual([alias])
    })

    it('B: generated shim returns the same instance for both names', () => {
      const c = generateShimC(real)
      const re = (n: string) =>
        new RegExp(`void \\*${n}\\(void\\) \\{ return &(\\w+); \\}`)
      expect(c.match(re(alias))?.[1]).toBe(instance)
      expect(c.match(re(primary))?.[1]).toBe(instance)
    })

    it('C: x64 def exports both names', () => {
      const lines = generateDefFile(real, 'x64').split(/\r?\n/)
      expect(lines).toContain(primary)
      expect(lines).toContain(alias)
    })

    it('D: checked-in generated files carry the alias', () => {
      const def = generated('steam_api64.def', 'utf-8').split(/\r?\n/)
      expect(def).toContain(alias)
      expect(def).toContain(primary)
      expect(generated('steam_api_shim.c', 'latin1')).toContain(
        `void *${alias}(void) { return &${instance}; }`
      )
    })

    it('E: manifest validates against all manifests', () => {
      expect(m).toBeDefined()
      expect(validateManifest(m as InterfaceManifestV2, real)).toEqual([])
    })
  })
})

describe('261223-vkt SteamTimeline v004 (All Will Fall EntryPointNotFound SteamAPI_SteamTimeline_v004)', () => {
  const IFACE = 'STEAMTIMELINE_INTERFACE_V004'
  const ACCESSOR = 'SteamAPI_SteamTimeline_v004'
  const INSTANCE = 'g_steamtimeline_interface_v004_instance'

  // Layout literals come from the Proton lsteamclient winISteamTimeline.c
  // thiscall wrapper sizes (stackBytes = wrapper size - 4), written out
  // here so the test checks the manifest tool rather than echoing it.
  type Row = [
    slot: number,
    name: string,
    returns: 'void' | 'uint64',
    stackBytes: number,
    params: Array<[string, string]>
  ]
  const U64 = 'uint64'
  const STR = 'const char*'
  const rows: Row[] = [
    [
      0,
      'SetTimelineTooltip',
      'void',
      8,
      [
        ['pchDescription', STR],
        ['flTimeDelta', 'float']
      ]
    ],
    [1, 'ClearTimelineTooltip', 'void', 4, [['flTimeDelta', 'float']]],
    [2, 'SetTimelineGameMode', 'void', 4, [['eMode', 'uint32']]],
    [
      3,
      'AddInstantaneousTimelineEvent',
      U64,
      24,
      [
        ['pchTitle', STR],
        ['pchDescription', STR],
        ['pchIcon', STR],
        ['unIconPriority', 'uint32'],
        ['flStartOffsetSeconds', 'float'],
        ['ePossibleClip', 'uint32']
      ]
    ],
    [
      4,
      'AddRangeTimelineEvent',
      U64,
      28,
      [
        ['pchTitle', STR],
        ['pchDescription', STR],
        ['pchIcon', STR],
        ['unIconPriority', 'uint32'],
        ['flStartOffsetSeconds', 'float'],
        ['flDuration', 'float'],
        ['ePossibleClip', 'uint32']
      ]
    ],
    [
      5,
      'StartRangeTimelineEvent',
      U64,
      24,
      [
        ['pchTitle', STR],
        ['pchDescription', STR],
        ['pchIcon', STR],
        ['unPriority', 'uint32'],
        ['flStartOffsetSeconds', 'float'],
        ['ePossibleClip', 'uint32']
      ]
    ],
    [
      6,
      'UpdateRangeTimelineEvent',
      'void',
      28,
      [
        ['ulEvent', U64],
        ['pchTitle', STR],
        ['pchDescription', STR],
        ['pchIcon', STR],
        ['unPriority', 'uint32'],
        ['ePossibleClip', 'uint32']
      ]
    ],
    [
      7,
      'EndRangeTimelineEvent',
      'void',
      12,
      [
        ['ulEvent', U64],
        ['flEndOffsetSeconds', 'float']
      ]
    ],
    [8, 'RemoveTimelineEvent', 'void', 8, [['ulEvent', U64]]],
    [9, 'DoesEventRecordingExist', U64, 8, [['ulEvent', U64]]],
    [10, 'StartGamePhase', 'void', 0, []],
    [11, 'EndGamePhase', 'void', 0, []],
    [12, 'SetGamePhaseID', 'void', 4, [['pchPhaseID', STR]]],
    [13, 'DoesGamePhaseRecordingExist', U64, 4, [['pchPhaseID', STR]]],
    [
      14,
      'AddGamePhaseTag',
      'void',
      16,
      [
        ['pchTagName', STR],
        ['pchTagIcon', STR],
        ['pchTagGroup', STR],
        ['unPriority', 'uint32']
      ]
    ],
    [
      15,
      'SetGamePhaseAttribute',
      'void',
      12,
      [
        ['pchAttributeGroup', STR],
        ['pchAttributeValue', STR],
        ['unPriority', 'uint32']
      ]
    ],
    [16, 'OpenOverlayToGamePhase', 'void', 4, [['pchPhaseID', STR]]],
    [17, 'OpenOverlayToTimelineEvent', 'void', 8, [['ulEvent', U64]]]
  ]
  const generated = (f: string, enc: BufferEncoding) =>
    readFileSync(
      join(__dirname, '..', '..', 'native', 'steam-bridge', 'generated', f),
      enc
    )
  const m = real.find((x) => x.interface === IFACE)

  it('A: identity -- SteamTimeline family, ordinal 79, x64 stub, SDK-spelling accessor', () => {
    expect(m).toBeDefined()
    const man = m as InterfaceManifestV2
    expect(man.family).toBe('SteamTimeline')
    expect(man.ordinal).toBe(79)
    const ordinals = JSON.parse(
      readFileSync(join(SDK_DIR, 'ordinals.json'), 'utf-8')
    ) as Record<string, number>
    expect(ordinals[IFACE]).toBe(79)
    expect(ordinals['STEAMTIMELINE_INTERFACE_V001']).toBe(47)
    expect(man.arches).toEqual(['x64'])
    expect(man.mode).toBe('stub')
    expect(man.complete).toBe(true)
    expect(man.flatAccessor).toBe(ACCESSOR)
    expect(man.methods.some((x) => x.mode === 'wire')).toBe(false)
    expect(validateManifest(man, real)).toEqual([])
  })

  it('B: layout -- 18 slots in the pinned Proton order, stackBytes agree with computeRetN', () => {
    const man = m as InterfaceManifestV2
    expect(man.methods).toHaveLength(18)
    for (const [slot, name, returns, stackBytes, params] of rows) {
      const got = at(man.methods, slot)
      expect(got.slot).toBe(slot)
      expect(got.name).toBe(name)
      expect(got.returns).toBe(returns)
      expect(got.returnKind).toBe(returns === 'void' ? 'void' : 'int64')
      expect(got.stackBytes).toBe(stackBytes)
      expect(computeRetN(got)).toBe(stackBytes)
      expect((got.params ?? []).map((p) => [p.name, p.type])).toEqual(params)
    }
  })

  it('C: accessor and exports -- v004 beside v001, nothing on x86', () => {
    const c = generateShimC(real)
    expect(c).toContain(`void *${ACCESSOR}(void) { return &${INSTANCE}; }`)
    const def64 = generateDefFile(real, 'x64').split(/\r?\n/)
    expect(def64).toContain(ACCESSOR)
    for (const [, name] of rows) {
      expect(def64).toContain(`SteamAPI_ISteamTimeline_${name}`)
    }
    expect(def64).toContain('SteamAPI_STEAMTIMELINE_INTERFACE_V001')
    for (const v1 of [
      'AddTimelineEvent',
      'ClearTimelineStateDescription',
      'SetTimelineGameMode',
      'SetTimelineStateDescription'
    ]) {
      expect(def64).toContain(`SteamAPI_ISteamTimeline_${v1}`)
    }
    const def86 = generateDefFile(real, 'x86')
    expect(def86).not.toMatch(/Timeline/i)
  })

  it('D: the shared SetTimelineGameMode export dispatches v001 to slot 3 and v004 to slot 2', () => {
    const c = generateShimC(real)
    const decl = 'void SteamAPI_ISteamTimeline_SetTimelineGameMode('
    expect(c.split(decl)).toHaveLength(2)
    const body = c.slice(c.indexOf(decl), c.indexOf(decl) + 900)
    const v001 = body.indexOf('g_steamtimeline_interface_v001_instance')
    const v004 = body.indexOf(INSTANCE)
    expect(v001).toBeGreaterThan(-1)
    expect(v004).toBeGreaterThan(v001)
    expect(body.slice(v001, v004)).toMatch(/vt\[3\]/)
    expect(body.slice(v004)).toMatch(/vt\[2\]/)
  })

  it('E: the uint64-returning flat exports are uint64_t functions', () => {
    const c = generateShimC(real)
    for (const slot of [3, 4, 5, 9, 13]) {
      const name = at(rows, slot)[1]
      expect(c).toMatch(
        new RegExp(`uint64_t SteamAPI_ISteamTimeline_${name}\\(void \\*self`)
      )
    }
  })

  it('F: the checked-in generated files carry the accessor', () => {
    expect(generated('steam_api64.def', 'utf-8').split(/\r?\n/)).toContain(
      ACCESSOR
    )
    expect(generated('steam_api_shim.c', 'latin1')).toContain(
      `void *${ACCESSOR}(void) { return &${INSTANCE}; }`
    )
  })
})

describe('58-06 extended wire kinds (in-buffer, in-struct, out-struct, capBytes, shimLocal, helperCustom)', () => {
  function wireManifest(
    methods: Array<
      Omit<MethodSignature, 'slot' | 'stackBytes' | 'returnKind'> & {
        returnKind?: MethodSignature['returnKind']
      }
    >,
    arches: InterfaceManifestV2['arches'] = ['x64']
  ): InterfaceManifestV2 {
    return {
      schemaVersion: 2,
      interface: 'GameLibWire001',
      family: 'GameLibWire',
      ordinal: 9100,
      arches,
      mode: 'wire',
      complete: false,
      helperInterface: 'SteamAPI_GameLibWire_v001',
      source: { kind: 'synthetic', ref: '58-06 unit test', file: 'n/a' },
      methods: methods.map((m, slot) => {
        const withKind = {
          returnKind: 'int32',
          ...m,
          slot
        } as MethodSignature
        return { ...withKind, stackBytes: computeRetN(withKind) }
      })
    }
  }

  const sendMethod = {
    name: 'Send',
    returns: 'int32',
    helperFlat: 'SteamAPI_IGameLibWire_Send',
    params: [
      {
        name: 'pData',
        type: 'const void*',
        kind: 'in-buffer',
        lenParam: 'cb'
      },
      { name: 'cb', type: 'uint32' }
    ] as ParamSignature[]
  }
  const recvMethod = {
    name: 'Recv',
    returns: 'int32',
    helperFlat: 'SteamAPI_IGameLibWire_Recv',
    helperCustom: 'gl_test_recv' as string | undefined,
    params: [
      { name: 'hConn', type: 'uint32' },
      {
        name: 'ppOut',
        type: 'SteamNetworkingMessage_t**',
        kind: 'out-messages',
        countParam: 'nMax'
      },
      { name: 'nMax', type: 'int32' }
    ] as ParamSignature[]
  }
  const getMethod = {
    name: 'Get',
    returns: 'int32',
    helperFlat: 'SteamAPI_IGameLibWire_Get',
    params: [
      {
        name: 'pInfo',
        type: 'SteamNetConnectionInfo_t*',
        kind: 'out-struct',
        structSize: 696
      }
    ] as ParamSignature[]
  }
  const connectMethod = {
    name: 'Connect',
    returns: 'int32',
    helperFlat: 'SteamAPI_IGameLibWire_Connect',
    params: [
      {
        name: 'id',
        type: 'const SteamNetworkingIdentity*',
        kind: 'in-struct',
        structSize: 136
      }
    ] as ParamSignature[]
  }

  describe('validateManifest', () => {
    it('accepts in-buffer with an integer sibling lenParam', () => {
      expect(validateManifest(wireManifest([sendMethod]))).toEqual([])
    })

    it('rejects in-buffer with a missing or non-integer lenParam', () => {
      const missing = wireManifest([
        {
          ...sendMethod,
          params: [
            {
              ...at(sendMethod.params, 0, 'sendMethod.params'),
              lenParam: undefined
            },
            at(sendMethod.params, 1, 'sendMethod.params')
          ]
        }
      ])
      expect(validateManifest(missing).join('\n')).toMatch(
        /in-buffer.*lenParam/
      )
      const floaty = wireManifest([
        {
          ...sendMethod,
          params: [
            at(sendMethod.params, 0, 'sendMethod.params'),
            { name: 'cb', type: 'float' }
          ]
        }
      ])
      expect(validateManifest(floaty).join('\n')).toMatch(/in-buffer.*lenParam/)
      const bogus = wireManifest([
        {
          ...sendMethod,
          params: [
            {
              ...at(sendMethod.params, 0, 'sendMethod.params'),
              lenParam: 'nope'
            },
            at(sendMethod.params, 1, 'sendMethod.params')
          ]
        }
      ])
      expect(validateManifest(bogus).join('\n')).toMatch(/in-buffer.*lenParam/)
    })

    it('accepts out-messages with a typed pointer, an integer countParam and a helperCustom', () => {
      expect(validateManifest(wireManifest([recvMethod]))).toEqual([])
    })

    it('rejects out-messages with a missing or non-integer countParam, a wrong type, a non-int32 return or no helperCustom', () => {
      const bad = (m: Record<string, unknown>): string =>
        validateManifest(
          wireManifest([m as unknown as typeof recvMethod])
        ).join('\n')
      expect(
        bad({
          ...recvMethod,
          params: [
            recvMethod.params[0],
            {
              ...at(recvMethod.params, 1, 'recvMethod.params'),
              countParam: undefined
            },
            recvMethod.params[2]
          ]
        })
      ).toMatch(/out-messages.*countParam/)
      expect(
        bad({
          ...recvMethod,
          params: [
            recvMethod.params[0],
            {
              ...at(recvMethod.params, 1, 'recvMethod.params'),
              countParam: 'nope'
            },
            recvMethod.params[2]
          ]
        })
      ).toMatch(/out-messages.*countParam/)
      expect(
        bad({
          ...recvMethod,
          params: [
            recvMethod.params[0],
            recvMethod.params[1],
            { name: 'nMax', type: 'float' }
          ]
        })
      ).toMatch(/out-messages.*countParam/)
      expect(
        bad({
          ...recvMethod,
          params: [
            recvMethod.params[0],
            {
              ...at(recvMethod.params, 1, 'recvMethod.params'),
              type: 'void**'
            },
            recvMethod.params[2]
          ]
        })
      ).toMatch(/must be of type SteamNetworkingMessage_t\*\*/)
      expect(
        bad({ ...recvMethod, returns: 'void', returnKind: 'void' })
      ).toMatch(/must return int32/)
      expect(bad({ ...recvMethod, helperCustom: undefined })).toMatch(
        /needs a helperCustom/
      )
    })

    it('accepts in-struct/out-struct on a struct with identical x64 and mac layouts', () => {
      expect(validateManifest(wireManifest([connectMethod]))).toEqual([])
      expect(validateManifest(wireManifest([getMethod]))).toEqual([])
    })

    it('repack, elemSize and in-string-array are accepted only where they mean something', () => {
      const errorsFor = (p: Record<string, unknown>, type = 'LobbyEnter_t*') =>
        validateManifest(
          wireManifest([
            {
              ...connectMethod,
              params: [{ name: 'p', type, ...p }]
            } as unknown as typeof connectMethod
          ])
        ).join('\n')
      expect(
        errorsFor({ kind: 'out-struct', structSize: 24, repack: true })
      ).not.toMatch(/repack/)
      expect(errorsFor({ kind: 'out-struct', structSize: 24 })).toMatch(
        /needs repack/
      )
      expect(
        errorsFor({ kind: 'in-struct', structSize: 24, repack: true })
      ).toMatch(/repack .* only valid on an out-struct/)
      expect(
        errorsFor({ kind: 'out-buffer', sizeParam: 'n', elemSize: 8 }, 'char*')
      ).toMatch(/elemSize/)
      expect(errorsFor({ kind: 'in-string-array' }, 'uint32')).toMatch(
        /in-string-array .* must be a pointer/
      )
    })

    it('rejects a struct whose x64 and mac layouts differ with "needs repack"', () => {
      const bad = wireManifest([
        {
          ...connectMethod,
          params: [
            {
              name: 'p',
              type: 'const LobbyEnter_t*',
              kind: 'in-struct',
              structSize: 24
            }
          ]
        }
      ])
      expect(validateManifest(bad).join('\n')).toMatch(/needs repack/)
    })

    it('rejects a struct absent from CALLBACK_LAYOUTS, or with the wrong structSize', () => {
      const unknown = wireManifest([
        {
          ...getMethod,
          params: [
            { name: 'p', type: 'Nope_t*', kind: 'out-struct', structSize: 8 }
          ]
        }
      ])
      expect(validateManifest(unknown).join('\n')).toMatch(/CALLBACK_LAYOUTS/)
      const wrongSize = wireManifest([
        {
          ...getMethod,
          params: [
            { ...at(getMethod.params, 0, 'getMethod.params'), structSize: 100 }
          ]
        }
      ])
      expect(validateManifest(wrongSize).join('\n')).toMatch(
        /measured x64 size 696/
      )
    })

    it('requires x86 identity too when the manifest also targets x86', () => {
      const x86Diff = wireManifest(
        [
          {
            ...getMethod,
            params: [
              {
                name: 'p',
                type: 'SteamNetworkingMessage_t*',
                kind: 'out-struct',
                structSize: 216
              }
            ]
          }
        ],
        ['x86', 'x64']
      )
      expect(validateManifest(x86Diff).join('\n')).toMatch(/needs repack/)
      const x64Only = wireManifest([
        {
          ...getMethod,
          params: [
            {
              name: 'p',
              type: 'SteamNetworkingMessage_t*',
              kind: 'out-struct',
              structSize: 216
            }
          ]
        }
      ])
      expect(validateManifest(x64Only)).toEqual([])
    })

    it('caps an out-buffer capBytes override at WIRE_LARGE_MAX_BYTES', () => {
      const withCap = (capBytes: number) =>
        wireManifest([
          {
            name: 'Recv',
            returns: 'int32',
            helperFlat: 'SteamAPI_IGameLibWire_Recv',
            params: [
              {
                name: 'pBuf',
                type: 'char*',
                kind: 'out-buffer',
                sizeParam: 'cb',
                capBytes
              },
              { name: 'cb', type: 'int32' }
            ]
          }
        ])
      expect(WIRE_LARGE_MAX_BYTES).toBe(61440)
      expect(WIRE_IN_BUFFER_MAX_BYTES).toBe(WIRE_LARGE_MAX_BYTES)
      expect(validateManifest(withCap(61440))).toEqual([])
      expect(validateManifest(withCap(61441)).join('\n')).toMatch(/capBytes/)
    })

    it('rejects shimLocal without a body, and a malformed or flat-less helperCustom', () => {
      const local = wireManifest([
        { ...sendMethod, shimLocal: true, helperFlat: undefined }
      ])
      expect(validateManifest(local).join('\n')).toMatch(/SHIM_LOCAL_BODIES/)
      expect(() => generateShimC([local])).toThrow(/SHIM_LOCAL_BODIES/)

      const badName = wireManifest([
        { ...sendMethod, helperCustom: 'Bad-Name' }
      ])
      expect(validateManifest(badName).join('\n')).toMatch(/helperCustom/)
      const noFlat = wireManifest([
        { ...sendMethod, helperCustom: 'gl_send', helperFlat: undefined }
      ])
      expect(validateManifest(noFlat).join('\n')).toMatch(/helperFlat/)
      const ok = wireManifest([{ ...sendMethod, helperCustom: 'gl_send' }])
      expect(validateManifest(ok)).toEqual([])
    })
  })

  describe('WIRE_LAYOUT_DOC pins', () => {
    it('documents every new kind and mode', () => {
      expect(WIRE_LAYOUT_DOC).toMatch(
        /kind 'in-buffer': \[u32 len\]\[len bytes\]/
      )
      expect(WIRE_LAYOUT_DOC).toMatch(/WIRE_IN_BUFFER_MAX_BYTES \+ 1\]/)
      expect(WIRE_LAYOUT_DOC).toMatch(/never truncated/)
      expect(WIRE_LAYOUT_DOC).toMatch(
        /kind 'in-struct': \[u8 present\]\[structSize bytes/
      )
      expect(WIRE_LAYOUT_DOC).toMatch(/helper passes NULL/)
      expect(WIRE_LAYOUT_DOC).toMatch(/'out-struct' param in declaration order/)
      expect(WIRE_LAYOUT_DOC).toMatch(/non-NULL and present is 1/)
      expect(WIRE_LAYOUT_DOC).toMatch(/capBytes/)
      expect(WIRE_LAYOUT_DOC).toMatch(/shimLocal: the shim answers/)
      expect(WIRE_LAYOUT_DOC).toMatch(
        /helperCustom: the request uses the generic/
      )
      expect(WIRE_LAYOUT_DOC).toMatch(/needs repack/)
      expect(WIRE_LAYOUT_DOC).toMatch(/a 'repack' param is copied field by/)
      expect(WIRE_LAYOUT_DOC).toMatch(/elemSize on an in-buffer or out-buffer/)
      expect(WIRE_LAYOUT_DOC).toMatch(
        /kind 'in-string-array' .*: \[u32 len\]\[len bytes\]/
      )
    })

    it('a manifest set without the new kinds embeds the base text only; one using them embeds all of it', () => {
      const plain = real
        .filter(
          (m) =>
            m.interface !== 'SteamMatchMaking009' &&
            m.interface !== 'SteamNetworking006' &&
            m.interface !== 'SteamNetworkingUtils004' &&
            m.interface !== 'SteamNetworkingSockets013' &&
            m.interface !== 'SteamNetworkingSockets012' &&
            m.interface !== 'SteamNetworkingMessages002' &&
            m.interface !== 'SteamFriends017' &&
            m.interface !== 'SteamMatchMakingServers003' &&
            m.family !== 'SteamUGC'
        )
        .map((m) => ({
          ...m,
          methods: m.methods.filter((x) => !x.shimLocal)
        }))
      expect(generateDispatchHeader(plain)).not.toMatch(
        /Extended kinds and modes/
      )
      const header = generateDispatchHeader([wireManifest([sendMethod])])
      expect(header).toContain('Extended kinds and modes (58-06)')
      expect(generateShimC([wireManifest([sendMethod])])).toContain(
        'Extended kinds and modes (58-06)'
      )
    })
  })

  describe('shim encode', () => {
    it('in-buffer sends [u32 len][bytes] within the cap and the cap+1 marker with no bytes beyond it', () => {
      const shim = generateShimC([wireManifest([sendMethod])])
      expect(shim).toContain('rawLen > 61440')
      expect(shim).toContain('bufLen = 61440 + 1u;')
      expect(shim).toContain('memcpy(argbuf + argOff, pData, bufLen)')
      // the over-limit branch must not copy bytes
      const branch = shim.slice(
        shim.indexOf('bufLen = 61440 + 1u;'),
        shim.indexOf('} else {', shim.indexOf('bufLen = 61440 + 1u;'))
      )
      expect(branch).not.toMatch(/pData,/)
    })

    it('out-messages decodes the records after the int32 count with the pool decoder and sends no bytes for the array', () => {
      const shim = generateShimC([wireManifest([recvMethod])])
      const fn = shim.slice(shim.indexOf('vt_GameLibWire001_Recv('))
      const body = fn.slice(0, fn.indexOf('\n}\n'))
      expect(body).toContain(
        'result = gl_net_decode_messages(retbuf + respOff,'
      )
      expect(body).toContain('(int32_t)ret, (int32_t)nMax, (void **)ppOut)')
      // only hConn and nMax travel in the request
      expect(body).toContain('uint8_t argbuf[8]')
      expect(body).toContain('static uint8_t retbuf[61444]')
      expect(WIRE_LAYOUT_DOC).toMatch(/kind 'out-messages'/)
      expect(WIRE_LAYOUT_DOC).toMatch(/remaining frame bytes before/)
    })

    it('a large in-buffer uses static buffers while g_bridge_lock is held', () => {
      const shim = generateShimC([wireManifest([sendMethod])])
      const fn = shim.slice(shim.indexOf('vt_GameLibWire001_Send('))
      const body = fn.slice(0, fn.indexOf('\n}\n'))
      expect(body).toContain('static uint8_t argbuf[')
      expect(body).toContain('static uint8_t retbuf[')
      const acquire = body.indexOf('AcquireSRWLockExclusive(&g_bridge_lock)')
      const transact = body.indexOf('bridge_transact_locked(')
      const release = body.indexOf('ReleaseSRWLockExclusive(&g_bridge_lock)')
      expect(acquire).toBeGreaterThan(-1)
      expect(acquire).toBeLessThan(body.indexOf('memcpy(argbuf'))
      expect(transact).toBeGreaterThan(acquire)
      expect(release).toBeGreaterThan(transact)
    })

    it('out-struct writes into the game pointer only when non-NULL and present==1', () => {
      const shim = generateShimC([wireManifest([getMethod])])
      expect(shim).toContain('uint8_t present_pInfo = retbuf[respOff]')
      expect(shim).toContain(
        'if (present_pInfo == 1 && retlen >= respOff + 696)'
      )
      expect(shim).toContain(
        'if (pInfo != NULL) memcpy(pInfo, retbuf + respOff, 696)'
      )
    })

    it('in-struct sends present=0 for NULL', () => {
      const shim = generateShimC([wireManifest([connectMethod])])
      expect(shim).toContain('if (id == NULL) {')
      expect(shim).toContain('argbuf[argOff] = 0; argOff += 1;')
      expect(shim).toContain('memcpy(argbuf + argOff, id, 136)')
    })

    it('shimLocal together with helperCustom validates; the shim emits the local body and the helper keeps the custom case (58-14)', () => {
      const bodies = SHIM_LOCAL_BODIES as Record<string, string>
      bodies['GameLibWire.Send'] = '  (void)pData; (void)cb;\n  return 42;'
      try {
        const m = wireManifest([
          { ...sendMethod, shimLocal: true, helperCustom: 'gl_wire_send' },
          getMethod
        ])
        expect(validateManifest(m)).toEqual([])
        const shim = generateShimC([m])
        const fn = shim.slice(shim.indexOf('vt_GameLibWire001_Send('))
        expect(fn.slice(0, fn.indexOf('\n}\n'))).toContain('return 42;')
        const header = generateDispatchHeader([m])
        expect(header).toContain('GameLibWire001.Send')
        expect(header).toContain('gl_wire_send(')
        expect(header).toContain(
          'int gl_wire_send(void *self, const uint8_t *args'
        )
        // the shim and the helper still agree on the table
        expect(shim).toContain(
          `BRIDGE_SHIM_TABLE_HASH "${computeWireTableHash([m])}"`
        )
        expect(header).toContain(
          `BRIDGE_DISPATCH_TABLE_HASH "${computeWireTableHash([m])}"`
        )
      } finally {
        delete bodies['GameLibWire.Send']
      }
    })

    it('shimLocal emits the SHIM_LOCAL_BODIES body and no helper case', () => {
      const bodies = SHIM_LOCAL_BODIES as Record<string, string>
      bodies['GameLibWire.Send'] = '  (void)pData; (void)cb;\n  return 42;'
      try {
        const m = wireManifest([{ ...sendMethod, shimLocal: true }, getMethod])
        expect(validateManifest(m)).toEqual([])
        const shim = generateShimC([m])
        const fn = shim.slice(shim.indexOf('vt_GameLibWire001_Send('))
        expect(fn.slice(0, fn.indexOf('\n}\n'))).toContain('return 42;')
        expect(fn.slice(0, fn.indexOf('\n}\n'))).not.toContain(
          'bridge_transact'
        )
        const header = generateDispatchHeader([m])
        expect(header).not.toContain('GameLibWire001.Send')
        expect(header).toContain('GameLibWire001.Get')
      } finally {
        delete bodies['GameLibWire.Send']
      }
    })
  })

  describe('unmapHandle (58-21)', () => {
    const rel = {
      name: 'Release',
      returns: 'void',
      returnKind: 'void' as const,
      helperFlat: 'SteamAPI_IGameLibWire_Release',
      zeroHandleParam: 'hReq',
      unmapHandle: 'list' as const,
      params: [{ name: 'hReq', type: 'uint64', kind: 'value' as const }]
    }
    it('drops the mapping before the zero guard and the wire call', () => {
      const m = wireManifest([rel])
      expect(validateManifest(m)).toEqual([])
      const shim = generateShimC([m])
      const at = shim.indexOf('vt_GameLibWire001_Release(')
      const body = shim.slice(at, shim.indexOf('\n}\n', at))
      const u = body.indexOf('gl_mms_unmap(GL_MMS_CLS_LIST, (uint32_t)hReq);')
      expect(u).toBeGreaterThan(-1)
      expect(u).toBeLessThan(body.indexOf('if (hReq == 0)'))
      expect(u).toBeLessThan(body.indexOf('bridge_transact'))
    })
    it('query handles use the query class', () => {
      const shim = generateShimC([
        wireManifest([{ ...rel, unmapHandle: 'query' as const }])
      ])
      expect(shim).toContain('gl_mms_unmap(GL_MMS_CLS_QUERY, (uint32_t)hReq);')
    })
    it('requires zeroHandleParam and a known class', () => {
      expect(
        validateManifest(
          wireManifest([{ ...rel, zeroHandleParam: undefined }])
        ).join('\n')
      ).toMatch(/unmapHandle requires zeroHandleParam/)
      expect(
        validateManifest(
          wireManifest([{ ...rel, unmapHandle: 'x' as unknown as 'list' }])
        ).join('\n')
      ).toMatch(/unmapHandle must be "list" or "query"/)
    })
  })

  describe('zeroHandleParam (58-20)', () => {
    const releaseMethod = {
      name: 'Release',
      returns: 'void',
      returnKind: 'void' as const,
      helperFlat: 'SteamAPI_IGameLibWire_Release',
      zeroHandleParam: 'hReq',
      params: [{ name: 'hReq', type: 'uint64', kind: 'value' as const }]
    }
    const countMethod = {
      name: 'Count',
      returns: 'int32',
      helperFlat: 'SteamAPI_IGameLibWire_Count',
      zeroHandleParam: 'hReq',
      params: [{ name: 'hReq', type: 'uint64', kind: 'value' as const }]
    }

    it('emits a local early return before any pack or transact, void and non-void', () => {
      const m = wireManifest([releaseMethod, countMethod])
      expect(validateManifest(m)).toEqual([])
      const shim = generateShimC([m])
      const fnBody = (name: string): string => {
        const at = shim.indexOf(`vt_GameLibWire001_${name}(`)
        return shim.slice(at, shim.indexOf('\n}\n', at))
      }
      const rel = fnBody('Release')
      expect(rel).toContain('if (hReq == 0) { return; }')
      expect(rel.indexOf('if (hReq == 0)')).toBeLessThan(
        rel.indexOf('bridge_transact')
      )
      const cnt = fnBody('Count')
      expect(cnt).toContain('if (hReq == 0) { return 0; }')
      expect(cnt.indexOf('if (hReq == 0)')).toBeLessThan(
        cnt.indexOf('bridge_transact')
      )
    })

    it('a method without zeroHandleParam has no guard', () => {
      const m = wireManifest([{ ...releaseMethod, zeroHandleParam: undefined }])
      expect(generateShimC([m])).not.toContain('zero handle, no wire call')
    })

    it('rejects an unknown, pointer-typed or non-value param, and a stub method', () => {
      expect(
        validateManifest(
          wireManifest([{ ...releaseMethod, zeroHandleParam: 'nope' }])
        ).join('\n')
      ).toMatch(/zeroHandleParam "nope" must name a by-value non-pointer param/)
      expect(
        validateManifest(
          wireManifest([
            {
              ...countMethod,
              params: [
                {
                  name: 'hReq',
                  type: 'uint32*',
                  kind: 'out-value' as const,
                  valueType: 'uint32' as const
                }
              ]
            }
          ])
        ).join('\n')
      ).toMatch(/zeroHandleParam "hReq" must name a by-value non-pointer param/)
      const stub = {
        ...wireManifest([releaseMethod]),
        mode: 'stub' as const
      }
      expect(validateManifest(stub).join('\n')).toMatch(
        /zeroHandleParam requires a wire method/
      )
    })

    it('the real MatchMakingServers003 manifest wires all eighteen methods (nm-verified flat names, 58-21)', () => {
      const m = JSON.parse(
        readFileSync(
          join(SDK_DIR, 'isteammatchmakingservers003.manifest.json'),
          'utf-8'
        )
      ) as InterfaceManifestV2
      const wired = m.methods.filter((x) => x.mode === 'wire')
      expect(wired).toHaveLength(18)
      const handle = wired.filter((x) => x.zeroHandleParam !== undefined)
      expect(handle.map((x) => x.name)).toEqual([
        'ReleaseRequest',
        'CancelQuery',
        'RefreshQuery',
        'IsRefreshing',
        'GetServerCount',
        'RefreshServer',
        'CancelServerQuery'
      ])
      for (const x of handle) {
        expect(x.helperFlat).toBe(`SteamAPI_ISteamMatchmakingServers_${x.name}`)
        expect(x.zeroHandleParam).toBe(at(x.params, 0, `${x.name} params`).name)
      }
      // Release and CancelServerQuery also retire the shim's response mapping.
      expect(
        m.methods
          .filter((x) => x.unmapHandle !== undefined)
          .map((x) => [x.name, x.unmapHandle])
      ).toEqual([
        ['ReleaseRequest', 'list'],
        ['CancelServerQuery', 'query']
      ])
      // The eleven request methods are shim-local and reach the helper only
      // through its custom functions.
      const req = wired.filter((x) => x.shimLocal === true)
      expect(req).toHaveLength(11)
      for (const x of req) {
        expect(x.helperCustom).toMatch(/^gl_mms_/)
        expect(
          SHIM_LOCAL_BODIES[`SteamMatchmakingServers.${x.name}`]
        ).toBeDefined()
      }
      expect(validateManifest(m)).toEqual([])
    })
  })

  describe('helper decode (bridge_dispatch.h)', () => {
    it('in-buffer refuses len > cap before touching bytes, checks remaining bytes, and pins lenParam', () => {
      const header = generateDispatchHeader([wireManifest([sendMethod])])
      expect(header).toContain('arg_pData_len > 61440')
      expect(header).toContain(
        '(uint64_t)argLen < (uint64_t)(0u) + 4u + arg_pData_len'
      )
      const check = header.indexOf('arg_pData_len > 61440')
      expect(header).toContain('(int64_t)arg_cb != (int64_t)arg_pData_len')
      // the refusal precedes the byte copy
      const copy = header.indexOf('_pData_buf, arg +')
      expect(check).toBeLessThan(copy)
    })

    it('in-struct passes NULL when present is 0', () => {
      const header = generateDispatchHeader([wireManifest([connectMethod])])
      expect(header).toContain('const void *arg_id = NULL;')
      expect(header).toContain('if (arg_id_present == 1) {')
    })

    it('out-struct appends [u8 1][bytes] and the scratch grows to hold it', () => {
      const m = wireManifest([getMethod])
      const header = generateDispatchHeader([m])
      expect(header).toContain(
        'resp[respEnd] = 1; memcpy(resp + respEnd + 1, arg_pInfo_buf, 696)'
      )
      expect(computeDispatchRespScratchBytes([m])).toBe(
        BRIDGE_DISPATCH_RESP_SCRATCH_BYTES
      )
    })

    it('BRIDGE_DISPATCH_RESP_SCRATCH_BYTES is max(4096, the largest capBytes response)', () => {
      const recv = (capBytes: number) =>
        wireManifest([
          {
            name: 'Recv',
            returns: 'int32',
            helperFlat: 'SteamAPI_IGameLibWire_Recv',
            params: [
              {
                name: 'pBuf',
                type: 'char*',
                kind: 'out-buffer',
                sizeParam: 'cb',
                capBytes
              },
              { name: 'cb', type: 'int32' }
            ]
          }
        ])
      expect(
        computeDispatchRespScratchBytes(
          real.filter(
            (m) =>
              m.interface !== 'SteamMatchMaking009' &&
              m.interface !== 'SteamNetworking006' &&
              m.family !== 'SteamUGC'
          )
        )
      ).toBe(4096)
      // 58-12: ret 4 + (4 + 256) + (4 + 8192) for GetLobbyDataByIndex.
      expect(
        computeDispatchRespScratchBytes(
          real.filter(
            (m) =>
              m.interface !== 'SteamNetworking006' && m.family !== 'SteamUGC'
          )
        )
      ).toBe(8460)
      // 58-13: ReadP2PPacket/RetrieveData 61440-byte out-buffers plus the
      // return and out-values.
      expect(computeDispatchRespScratchBytes(real)).toBe(61456)
      expect(computeDispatchRespScratchBytes([recv(61440)])).toBe(4 + 4 + 61440)
      const header = generateDispatchHeader([recv(61440)])
      expect(header).toContain(
        '#define BRIDGE_DISPATCH_RESP_SCRATCH_BYTES 61448'
      )
      expect(header).toContain('static uint8_t')
      expect(header).toContain('[61440];')
      expect(header).toContain('cap_pBuf > 61440')
    })

    it('helperCustom calls the named function and emits no generic decode for the method', () => {
      const m = wireManifest([{ ...sendMethod, helperCustom: 'gl_send_blob' }])
      const header = generateDispatchHeader([m])
      expect(header).toContain(
        'int gl_send_blob(void *self, const uint8_t *args, uint32_t argLen, uint8_t *resp, uint32_t respCap, uint32_t *respLen);'
      )
      expect(header).toContain('gl_send_blob(')
      expect(header).toContain('arg, argLen, resp, respCap, &customLen')
      expect(header).not.toContain('arg_pData_len')
    })

    it('real manifests declare exactly the 58-13, 58-14, 58-15, 58-21 and cloud custom prototypes', () => {
      const protos = [
        ...generateDispatchHeader(real).matchAll(
          /^int (gl_[a-z0-9_]+)\(void \*self,/gm
        )
      ].map((m) => m[1])
      expect(protos.sort()).toEqual([
        'gl_friends_invite_dialog',
        'gl_mms_cancel_server_query',
        'gl_mms_get_server_details',
        'gl_mms_ping_server',
        'gl_mms_player_details',
        'gl_mms_release_request',
        'gl_mms_request_list',
        'gl_mms_server_friends',
        'gl_mms_server_rules',
        'gl_net_check_ping_data',
        'gl_net_configure_lanes',
        'gl_net_convert_ping_location',
        'gl_net_get_config_value',
        'gl_net_get_config_value_info',
        'gl_net_get_connection_info',
        'gl_net_get_local_ping_location',
        'gl_net_get_p2p_session_state',
        'gl_net_get_pop_list',
        'gl_net_read_p2p_packet',
        'gl_net_receive_messages',
        'gl_net_receive_messages_ch',
        'gl_net_receive_messages_pg',
        'gl_net_rt_status',
        'gl_net_session_info',
        'gl_net_set_config_value',
        'gl_net_sockets_open',
        'gl_nets_close_connection',
        'gl_nets_destroy_poll_group',
        // quick 261230-vn4: ISteamRemoteStorage.
        'gl_rs_file_name_and_size',
        'gl_rs_file_read',
        'gl_rs_file_read_async',
        'gl_rs_file_read_async_complete',
        'gl_rs_file_write',
        'gl_rs_file_write_async',
        'gl_rs_get_quota',
        'gl_rs_local_file_change',
        'gl_rs_stream_cancel',
        'gl_rs_stream_chunk',
        'gl_rs_stream_close',
        'gl_rs_stream_open'
      ])
    })
  })

  it('gates every ISteamRemoteStorage dispatch case, in every version, on --cloud ready (261230-vn4 D-04)', () => {
    const manifests = loadAllManifests()
    const cases = generateDispatchHeader(manifests)
      .split(/\n(?= {4}case )/)
      .filter((block) => /^ {4}case .*\/\/ STEAMREMOTESTORAGE_/.test(block))
    const wired = manifests
      .filter((m) => m.family === 'SteamRemoteStorage')
      .flatMap((m) =>
        m.methods.filter((x) => (x.mode ?? m.mode) === 'wire')
      ).length
    expect(wired).toBeGreaterThan(100)
    expect(cases).toHaveLength(wired)
    for (const block of cases) {
      const gate = block.indexOf('if (!g_bd_cloud_ready) {')
      expect(gate).toBeGreaterThan(-1)
      // The gate comes before anything that could reach Steam.
      expect(block.indexOf('g_bd_flat_')).toBeGreaterThan(gate)
    }
  })

  it('the committed generated files are exactly what the committed manifests regenerate (58-11 uses shimLocal only)', () => {
    const inventory = realInventory
    const shim = readFileSync(
      join(
        __dirname,
        '..',
        '..',
        'native',
        'steam-bridge',
        'generated',
        'bridge_dispatch.h'
      ),
      'utf-8'
    )
    expect(generateDispatchHeader(real)).toBe(shim)
    expect(inventory).toBeDefined()
  })
})

describe('58-10 callResult and evidence policy fields', () => {
  function netManifest(
    methods: Array<
      Omit<MethodSignature, 'slot' | 'stackBytes' | 'returnKind'> & {
        returnKind?: MethodSignature['returnKind']
      }
    >,
    family = 'SteamNetworkingMessages'
  ): InterfaceManifestV2 {
    return {
      schemaVersion: 2,
      interface: `${family}002`,
      family,
      ordinal: 9101,
      arches: ['x64'],
      mode: 'wire',
      complete: false,
      helperInterface: 'SteamAPI_GameLibNet_v002',
      source: { kind: 'synthetic', ref: '58-10 unit test', file: 'n/a' },
      methods: methods.map((m, slot) => {
        const withKind = {
          returnKind: 'int32',
          ...m,
          slot
        } as MethodSignature
        return { ...withKind, stackBytes: computeRetN(withKind) }
      })
    }
  }

  const createLobby = {
    name: 'CreateLobby',
    returns: 'uint64',
    returnKind: 'int64' as const,
    helperFlat: 'SteamAPI_ISteamMatchmaking_CreateLobby',
    callResult: 513,
    params: [{ name: 'eType', type: 'int32' }] as ParamSignature[]
  }
  const sendBool = {
    name: 'SendP2P',
    returns: 'bool',
    helperFlat: 'SteamAPI_ISteamNetworking_SendP2PPacket',
    evidence: { kind: 'send' as const, iface: 'Networking' as const },
    params: [
      {
        name: 'pData',
        type: 'const void*',
        kind: 'in-buffer',
        lenParam: 'cb'
      },
      { name: 'cb', type: 'uint32' }
    ] as ParamSignature[]
  }
  const recvInt = {
    name: 'ReceiveMessages',
    returns: 'int32',
    helperFlat: 'SteamAPI_ISteamNetworkingMessages_ReceiveMessagesOnChannel',
    evidence: { kind: 'recv' as const, iface: 'Messages' as const },
    params: [{ name: 'nChannel', type: 'int32' }] as ParamSignature[]
  }
  const sendBare = {
    name: 'Poke',
    returns: 'bool',
    helperFlat: 'SteamAPI_ISteamNetworking_Poke',
    evidence: { kind: 'send' as const, iface: 'Networking' as const },
    params: [{ name: 'a', type: 'int32' }] as ParamSignature[]
  }

  it('callResult tracks the handle after a nonzero return', () => {
    const header = generateDispatchHeader([
      netManifest([createLobby], 'SteamMatchmaking')
    ])
    expect(header).toContain(
      'if (__ret != 0) gl_helper_cr_track((uint64_t)__ret, 513);'
    )
    expect(header.indexOf('__ret = ')).toBeLessThan(
      header.indexOf('gl_helper_cr_track((uint64_t)__ret')
    )
  })

  it('evidence on a bool return fires on success with the in-buffer length', () => {
    const header = generateDispatchHeader([
      netManifest([sendBool], 'SteamNetworking')
    ])
    expect(header).toContain(
      'if (__ret) gl_net_evidence(1, GL_NET_KIND_SEND, GL_NET_IFACE_NETWORKING, 0, arg_pData_len, GL_NET_PATH_UNKNOWN);'
    )
    const bare = generateDispatchHeader([
      netManifest([sendBare], 'SteamNetworking')
    ])
    expect(bare).toContain(
      'if (__ret) gl_net_evidence(1, GL_NET_KIND_SEND, GL_NET_IFACE_NETWORKING, 0, 1u, GL_NET_PATH_UNKNOWN);'
    )
  })

  it('evidence on an int return fires only for a positive count', () => {
    const header = generateDispatchHeader([netManifest([recvInt])])
    expect(header).toContain(
      'if (__ret > 0) gl_net_evidence(1, GL_NET_KIND_RECV, GL_NET_IFACE_MESSAGES, 0, (uint32_t)__ret, GL_NET_PATH_UNKNOWN);'
    )
  })

  it('an in-buffer oversize refusal logs NET OVERSIZE for a networking family only', () => {
    const noEvidence = { ...sendBool, evidence: undefined }
    const net = generateDispatchHeader([
      netManifest([noEvidence], 'SteamNetworking')
    ])
    const oversize = net.indexOf(
      'if (arg_pData_len > 61440) { gl_net_evidence(1, GL_NET_KIND_OVERSIZE, GL_NET_IFACE_NETWORKING, 0, arg_pData_len, GL_NET_PATH_UNKNOWN); *respLen = 0; return 1; }'
    )
    expect(oversize).toBeGreaterThan(-1)
    // the NET call precedes the generic refusal and the byte copy
    expect(oversize).toBeLessThan(net.indexOf('_pData_buf, arg +'))
    const other = generateDispatchHeader([
      netManifest([noEvidence], 'SteamUtils')
    ])
    expect(other).not.toContain('GL_NET_KIND_OVERSIZE')
  })

  it('validation rejects a bad callResult or evidence', () => {
    expect(
      validateManifest(
        netManifest([{ ...createLobby, returnKind: 'int32' }])
      ).join('\n')
    ).toMatch(/callResult requires returnKind 'int64'/)
    expect(
      validateManifest(netManifest([{ ...createLobby, callResult: 168 }])).join(
        '\n'
      )
    ).toMatch(/callResult 168 is not a CALL_RESULT_TABLE id/)
    const badKind = {
      ...recvInt,
      evidence: { kind: 'poll', iface: 'Messages' }
    } as unknown as typeof recvInt
    expect(validateManifest(netManifest([badKind])).join('\n')).toMatch(
      /evidence\.kind must be 'send' or 'recv'/
    )
    const badIface = {
      ...recvInt,
      evidence: { kind: 'recv', iface: 'Lobby' }
    } as unknown as typeof recvInt
    expect(validateManifest(netManifest([badIface])).join('\n')).toMatch(
      /evidence\.iface must be one of/
    )
    expect(validateManifest(netManifest([createLobby])).join('\n')).not.toMatch(
      /callResult/
    )
  })

  it('the dispatch header includes the call-result hook header once', () => {
    const header = generateDispatchHeader(loadAllManifests())
    expect(header.split('#include "gamelib_callresult.h"').length - 1).toBe(1)
  })
})

describe('58-12 SteamMatchMaking009 wire', () => {
  const mm = real.find((m) => m.interface === 'SteamMatchMaking009')!
  const method = (name: string) => mm.methods.find((x) => x.name === name)!
  const header = generateDispatchHeader(real)
  const shim = generateShimC(real)

  it('wires all 38 methods with a helperFlat', () => {
    expect(mm.methods).toHaveLength(38)
    for (const m of mm.methods) {
      expect(m.mode).toBe('wire')
      expect(m.helperFlat).toBe(`SteamAPI_ISteamMatchmaking_${m.name}`)
    }
    expect(mm.helperInterface).toBe('SteamAPI_SteamMatchmaking_v009')
    expect(mm.flatAccessorAliases).toEqual(['SteamAPI_SteamMatchMaking_v009'])
  })

  it('tracks the call results CreateLobby 513, JoinLobby 504, RequestLobbyList 510', () => {
    expect(method('CreateLobby').callResult).toBe(513)
    expect(method('JoinLobby').callResult).toBe(504)
    expect(method('RequestLobbyList').callResult).toBe(510)
    for (const id of [513, 504, 510]) {
      expect(header).toMatch(
        new RegExp(`gl_helper_cr_track\\(\\(uint64_t\\)__ret, ${id}\\)`)
      )
    }
  })

  it('decodes a uint16 out-value as 2 bytes into a uint16_t pointer', () => {
    expect(paramWidth('uint16_t*')).toBeGreaterThan(0)
    const port = method('GetLobbyGameServer').params.find(
      (p) => p.name === 'punGameServerPort'
    )!
    expect(port.valueType).toBe('uint16')
    expect(header).toContain('uint16_t arg_punGameServerPort = 0;')
    expect(header).toContain('memcpy(resp + 8, &arg_punGameServerPort, 2);')
    expect(shim).toContain(
      'uint16_t outVal; memcpy(&outVal, retbuf + respOff, 2);'
    )
  })

  it('sends the chat body as in-buffer and bounds both lobby-data out-buffers', () => {
    expect(
      method('SendLobbyChatMsg').params.find((p) => p.name === 'pvMsgBody')!
        .kind
    ).toBe('in-buffer')
    const byIndex = method('GetLobbyDataByIndex').params.filter(
      (p) => p.kind === 'out-buffer'
    )
    expect(byIndex.map((p) => [p.sizeParam, p.capBytes])).toEqual([
      ['cchKeyBufferSize', 256],
      ['cchValueBufferSize', 8192]
    ])
    expect(header).toContain('cap_pchKey > 256')
    expect(header).toContain('cap_pchValue > 8192')
    expect(header).toContain('bufOff += 4 + outLen_pchValue;')
    expect(validateManifest(mm)).toEqual([])
  })

  it('refuses several out-buffers when one lacks a capBytes', () => {
    const bad: InterfaceManifestV2 = JSON.parse(JSON.stringify(mm))
    const m = bad.methods.find((x) => x.name === 'GetLobbyDataByIndex')!
    delete m.params.find((p) => p.name === 'pchKey')!.capBytes
    expect(() => generateDispatchHeader([bad])).toThrow(/capBytes/)
  })
})

describe('58-14 networking local block and registry hook', () => {
  it('the shim places the networking block before the callback registry, x64 only', () => {
    const c = generateShimC(real)
    const net = c.indexOf(
      'networking value types, message pool and config store'
    )
    const reg = c.indexOf('callback registry (generated by meta/gen_vtables.ts')
    expect(net).toBeGreaterThan(0)
    expect(reg).toBeGreaterThan(net)
    expect(c.slice(net, reg)).toContain('#if !defined(__i386__)')
    expect(c.slice(net, reg)).toContain('#define GL_NET_CB_INTERCEPT(')
  })

  it('the registry consults the hook in deliver, the drain gate and the manual-dispatch push, and defaults it inert', () => {
    const reg = generateCallbackRegistryC()
    expect(reg).toContain('#ifndef GL_NET_CB_INTERCEPT')
    expect(reg).toContain('#define GL_NET_CB_INTERCEPT(id, param) 0')
    expect(reg).toContain('#define GL_NET_CB_ANY() 0')
    const deliver = reg.slice(reg.indexOf('static uint32_t gl_cb_deliver('))
    expect(deliver.slice(0, deliver.indexOf('GL_CB_LOCK();'))).toContain(
      'if (GL_NET_CB_INTERCEPT(id, param)) return 1;'
    )
    expect(reg).toContain('!GL_NET_CB_ANY()')
    expect(reg).toContain('if (GL_NET_CB_INTERCEPT(id, buf + 12)) {')
    // the push is skipped for a consumed callback
    expect(reg.indexOf('GL_NET_CB_INTERCEPT(id, buf + 12)')).toBeLessThan(
      reg.indexOf('gl_md_push_locked(id, buf + 12')
    )
  })

  it('float is a float in the shim and in the helper typedefs (Win64 passes it in XMM)', () => {
    const c = generateShimC(real)
    expect(c).toMatch(
      /static float THISCALL vt_STEAMMUSIC_INTERFACE_VERSION001_GetVolume\(/
    )
    expect(c).toMatch(
      /vt_STEAMUSERSTATS_INTERFACE_VERSION012_SetStat_2\(void \*self, const char \* pchName, float fData\)/
    )
  })

  it('a versioned Proton struct type resolves to its measured layout', () => {
    const m = real.find((x) => x.interface === 'SteamNetworkingUtils004')!
    expect(m.methods.find((x) => x.name === 'SetConfigValue')).toBeDefined()
    const bad: InterfaceManifestV2 = JSON.parse(JSON.stringify(m))
    const method = bad.methods.find(
      (x) => x.name === 'GetRealIdentityForFakeIP'
    )!
    method.mode = 'wire'
    method.helperFlat =
      'SteamAPI_ISteamNetworkingUtils_GetRealIdentityForFakeIP'
    method.params[0] = {
      ...at(method.params, 0, 'method.params'),
      kind: 'in-struct',
      structSize: 18
    }
    method.params[1] = {
      ...at(method.params, 1, 'method.params'),
      kind: 'out-struct',
      structSize: 136
    }
    expect(
      validateManifest(bad).filter((e) => /GetRealIdentityForFakeIP/.test(e))
    ).toEqual([])
    method.params[1] = {
      ...at(method.params, 1, 'method.params'),
      structSize: 144
    }
    expect(
      validateManifest(bad).some((e) =>
        /differs from the measured x64 size 136/.test(e)
      )
    ).toBe(true)
  })
})

describe('58-14 helper networking-utils handlers (source pins)', () => {
  const helper = readFileSync(
    join('native', 'steam-bridge', 'helper', 'bridge_helper.c'),
    'utf-8'
  )
  function body(name: string): string {
    const start = helper.indexOf(`int ${name}(void *self`)
    expect(start).toBeGreaterThan(0)
    const end = helper.indexOf('\n}\n', start)
    return helper.slice(start, end)
  }

  it('defines the three custom functions the manifest names, non-static', () => {
    for (const name of [
      'gl_net_set_config_value',
      'gl_net_get_config_value',
      'gl_net_get_pop_list'
    ]) {
      expect(helper).toMatch(new RegExp(`^int ${name}\\(void \\*self`, 'm'))
    }
  })

  it('gl_net_set_config_value refuses Ptr (5) and ids 201..207 before it reads the value', () => {
    const b = body('gl_net_set_config_value')
    const ptr = b.indexOf('if (type == GL_NETU_CFG_PTR) return 1;')
    const cb = b.indexOf(
      'if (e >= GL_NETU_CFG_CB_FIRST && e <= GL_NETU_CFG_CB_LAST) return 1;'
    )
    const read = b.indexOf('val = args + 24;')
    expect(ptr).toBeGreaterThan(0)
    expect(cb).toBeGreaterThan(0)
    expect(read).toBeGreaterThan(ptr)
    expect(read).toBeGreaterThan(cb)
    expect(helper).toContain('#define GL_NETU_CFG_CB_FIRST 201')
    expect(helper).toContain('#define GL_NETU_CFG_CB_LAST 207')
    expect(helper).toContain('#define GL_NETU_CFG_PTR 5')
  })

  it('gl_net_set_config_value checks the exact length per type before the read', () => {
    const b = body('gl_net_set_config_value')
    const read = b.indexOf('val = args + 24;')
    for (const pin of [
      'if (len > GL_NETU_STRING_MAX || argLen != 24u + len) return 1;',
      'if ((type == 1 || type == 3) && len != 4) return 1;',
      'if (type == 2 && len != 8) return 1;',
      'if (type == 4 && args[24 + len - 1] != 0) return 1;'
    ]) {
      const at = b.indexOf(pin)
      expect(at).toBeGreaterThan(0)
      expect(at).toBeLessThan(read)
    }
    expect(helper).toContain('#define GL_NETU_STRING_MAX 4096')
  })

  it('gl_net_get_config_value refuses callback ids up front and a Ptr reply', () => {
    const b = body('gl_net_get_config_value')
    const cb = b.indexOf(
      'if (e >= GL_NETU_CFG_CB_FIRST && e <= GL_NETU_CFG_CB_LAST) return 1;'
    )
    const call = b.indexOf('ret = fn(self')
    expect(cb).toBeGreaterThan(0)
    expect(cb).toBeLessThan(call)
    expect(b).toContain('if (type == GL_NETU_CFG_PTR) {')
    expect(b).toContain('gl_cbq_secure_zero(buf, sizeof buf);')
  })

  it('gl_net_get_pop_list caps the list at 256 entries before calling', () => {
    const b = body('gl_net_get_pop_list')
    expect(helper).toContain('#define GL_NETU_POP_MAX 256')
    expect(b.indexOf('want > GL_NETU_POP_MAX')).toBeGreaterThan(0)
    expect(b.indexOf('want > GL_NETU_POP_MAX')).toBeLessThan(
      b.indexOf('ret = fn(self')
    )
  })

  it('logs no string from the NET or CBQ channels', () => {
    expect(helper).not.toMatch(/logts_f\("(NET|CBQ)",[^)]*%s/)
  })
})

describe('58-14 SteamNetworkingUtils004 wire policy and served flip', () => {
  const utils = real.find((m) => m.interface === 'SteamNetworkingUtils004')!
  const header = generateDispatchHeader(real)
  const shim = generateShimC(real)
  const method = (name: string) =>
    defined(
      utils.methods.find((m) => m.name === name),
      `method ${name}`
    )

  it('every virtual but the destructor is wire; SetDebugOutputFunction and AllocateMessage are shim-local with no helper case', () => {
    const wired = utils.methods.filter((m) => (m.mode ?? utils.mode) === 'wire')
    expect(wired.map((m) => m.name)).not.toContain('destructor')
    expect(wired).toHaveLength(utils.methods.length - 1)
    for (const name of ['SetDebugOutputFunction', 'AllocateMessage'] as const) {
      expect(method(name).shimLocal).toBe(true)
      expect(method(name).helperCustom).toBeUndefined()
      expect(header).not.toContain(`SteamNetworkingUtils004.${name}`)
    }
    expect(method('AllocateMessage').returnKind).toBe('pointer')
    expect(validateManifest(utils)).toEqual([])
  })

  it('SetConfigValue, GetConfigValue and GetPOPList combine shimLocal with helperCustom and keep their helper cases', () => {
    for (const [name, fn] of [
      ['SetConfigValue', 'gl_net_set_config_value'],
      ['GetConfigValue', 'gl_net_get_config_value'],
      ['GetPOPList', 'gl_net_get_pop_list']
    ] as const) {
      expect(method(name).shimLocal).toBe(true)
      expect(method(name).helperCustom).toBe(fn)
      expect(header).toContain(`SteamNetworkingUtils004.${name}`)
      expect(header).toContain(`${fn}(g_bd_self_steamnetworkingutils004`)
    }
    // the shim body never packs those params: it reaches the helper itself
    const setFn = shim.slice(
      shim.indexOf('vt_SteamNetworkingUtils004_SetConfigValue(')
    )
    expect(setFn.slice(0, setFn.indexOf('\n}\n'))).toContain(
      'gl_net_set_config_value('
    )
  })

  it('struct and float methods use measured layouts or a custom handler', () => {
    expect(method('GetRelayNetworkStatus').params[0]).toMatchObject({
      kind: 'out-struct',
      structSize: 272
    })
    expect(method('GetRealIdentityForFakeIP').params).toMatchObject([
      { kind: 'in-struct', structSize: 18 },
      { kind: 'out-struct', structSize: 136 }
    ])
    expect(method('GetLocalPingLocation').helperCustom).toBe(
      'gl_net_get_local_ping_location'
    )
    expect(method('CheckPingDataUpToDate').helperCustom).toBe(
      'gl_net_check_ping_data'
    )
  })

  it('the five identity and address helpers are shim-local and share the networking block', () => {
    for (const name of [
      'SteamNetworkingIPAddr_ToString',
      'SteamNetworkingIPAddr_ParseString',
      'SteamNetworkingIPAddr_GetFakeIPType',
      'SteamNetworkingIdentity_ToString',
      'SteamNetworkingIdentity_ParseString'
    ]) {
      expect(method(name).shimLocal).toBe(true)
      expect(header).not.toContain(`SteamNetworkingUtils004.${name}`)
    }
    expect(
      SHIM_LOCAL_BODIES['SteamNetworkingUtils.SteamNetworkingIPAddr_ToString']
    ).toContain('gl_ip_to_string(')
  })

  it('the x64 def exports the six SetGlobalCallback_* names and InitRelayNetworkAccess exactly once, none on x86', () => {
    const x64 = generateDefFile(real, 'x64').split('\n')
    const x86 = generateDefFile(real, 'x86').split('\n')
    expect(
      x64.filter((l) =>
        l.startsWith('SteamAPI_ISteamNetworkingUtils_SetGlobalCallback_')
      )
    ).toHaveLength(6)
    expect(
      x64.filter(
        (l) => l === 'SteamAPI_ISteamNetworkingUtils_InitRelayNetworkAccess'
      )
    ).toHaveLength(1)
    expect(x86.filter((l) => l.includes('ISteamNetworkingUtils'))).toEqual([])
  })

  it('a wire param named like a stub local is refused at validation', () => {
    const bad: InterfaceManifestV2 = JSON.parse(JSON.stringify(utils))
    const m = bad.methods.find((x) => x.name === 'ParsePingLocationString')!
    m.params[1] = { ...at(m.params, 1, 'm.params'), name: 'result' }
    expect(
      validateManifest(bad).some((e) =>
        /collides with a generated stub local/.test(e)
      )
    ).toBe(true)
  })
})

describe('58-15 SteamNetworkingSockets013 wire policy and served flip', () => {
  const sockets = real.find((m) => m.interface === 'SteamNetworkingSockets013')!
  const header = generateDispatchHeader(real)
  const shim = generateShimC(real)
  const method = (name: string) => sockets.methods.find((m) => m.name === name)!
  const isWire = (name: string) =>
    (method(name).mode ?? sockets.mode) === 'wire'

  const STAYS_LOCAL = [
    'ReceivedRelayAuthTicket',
    'FindRelayAuthTicketForServer',
    'ConnectToHostedDedicatedServer',
    'GetHostedDedicatedServerPort',
    'GetHostedDedicatedServerPOPID',
    'GetHostedDedicatedServerAddress',
    'CreateHostedDedicatedServerListenSocket',
    'GetGameCoordinatorServerLogin',
    'ConnectP2PCustomSignaling',
    'ReceivedP2PCustomSignal',
    'GetCertificateRequest',
    'SetCertificate',
    'BeginAsyncRequestFakeIP',
    'GetFakeIP',
    'CreateListenSocketP2PFakeIP',
    'GetRemoteFakeIPForConnection',
    'CreateFakeUDPPort',
    'destructor'
  ]

  it('validates and wires 30 of 48 virtuals; the dedicated-server, signaling, certificate and FakeIP methods stay stubs with no helper case', () => {
    expect(validateManifest(sockets)).toEqual([])
    expect(sockets.methods).toHaveLength(48)
    const wired = sockets.methods.filter((m) => isWire(m.name))
    expect(wired).toHaveLength(30)
    for (const name of STAYS_LOCAL) {
      expect(isWire(name)).toBe(false)
      expect(header).not.toContain(`SteamNetworkingSockets013.${name}`)
      expect(method(name).helperCustom).toBeUndefined()
    }
  })

  it('the four open methods and the lane and status methods are shimLocal with a helperCustom function', () => {
    for (const name of [
      'CreateListenSocketIP',
      'ConnectByIPAddress',
      'CreateListenSocketP2P',
      'ConnectP2P'
    ]) {
      expect(method(name).shimLocal).toBe(true)
      expect(method(name).helperCustom).toBe('gl_net_sockets_open')
      expect(SHIM_LOCAL_BODIES[`SteamNetworkingSockets.${name}`]).toContain(
        'gl_net_open('
      )
    }
    expect(method('GetConnectionRealTimeStatus')).toMatchObject({
      shimLocal: true,
      helperCustom: 'gl_net_rt_status'
    })
    expect(method('ConfigureConnectionLanes')).toMatchObject({
      shimLocal: true,
      helperCustom: 'gl_net_configure_lanes'
    })
  })

  it('RunCallbacks and SendMessages are shim-local with no helper case', () => {
    for (const name of ['RunCallbacks', 'SendMessages']) {
      expect(method(name).shimLocal).toBe(true)
      expect(method(name).helperCustom).toBeUndefined()
      expect(header).not.toContain(`SteamNetworkingSockets013.${name}`)
    }
    const run = SHIM_LOCAL_BODIES['SteamNetworkingSockets.RunCallbacks']
    expect(run).toContain('gl_cb_run_callbacks()')
    expect(run).toContain('gl_md_run_frame()')
    const send = SHIM_LOCAL_BODIES['SteamNetworkingSockets.SendMessages']
    expect(send).toContain(
      'vt_SteamNetworkingSockets013_SendMessageToConnection('
    )
    // a sent message is always released, a failed one only on request
    expect(send).toContain('gl_msg_release_via_fn(m)')
    expect(send).toContain('if (del) gl_msg_release_via_fn(m);')
    expect(send).toContain('bDeleteFailedMessages')
  })

  it('both receive methods use out-messages with nMaxMessages and their own helper function', () => {
    for (const [name, fn] of [
      ['ReceiveMessagesOnConnection', 'gl_net_receive_messages'],
      ['ReceiveMessagesOnPollGroup', 'gl_net_receive_messages_pg']
    ] as const) {
      const m = method(name)
      expect(m.helperCustom).toBe(fn)
      expect(m.returnKind).toBe('int32')
      expect(m.params.map((p) => p.kind ?? 'value')).toEqual([
        'value',
        'out-messages',
        'value'
      ])
      expect(at(m.params, 1, `${name} params`).countParam).toBe('nMaxMessages')
      expect(header).toContain(`${fn}(g_bd_self_steamnetworkingsockets013`)
      expect(shim).toContain(`vt_SteamNetworkingSockets013_${name}(`)
    }
    expect(shim).toContain('gl_net_decode_messages(retbuf + respOff')
  })

  it('SendMessageToConnection logs send evidence on Sockets and GetConnectionInfo goes through the path-logging helper', () => {
    expect(method('SendMessageToConnection').evidence).toEqual({
      kind: 'send',
      iface: 'Sockets'
    })
    expect(method('GetConnectionInfo').helperCustom).toBe(
      'gl_net_get_connection_info'
    )
    expect(method('GetConnectionInfo').params[1]).toMatchObject({
      kind: 'out-struct',
      structSize: 696
    })
  })

  it('every wired helperFlat is a SteamAPI_ISteamNetworkingSockets_ export', () => {
    for (const m of sockets.methods.filter((x) => isWire(x.name))) {
      if (m.shimLocal && m.helperCustom === undefined) continue
      expect(m.helperFlat).toBe(`SteamAPI_ISteamNetworkingSockets_${m.name}`)
    }
  })
})

describe('58-16 SteamNetworkingMessages002 wire policy', () => {
  const messages = real.find(
    (m) => m.interface === 'SteamNetworkingMessages002'
  )!
  const header = generateDispatchHeader(real)
  const method = (name: string) =>
    messages.methods.find((m) => m.name === name)!

  it('validates and wires all six methods to SteamAPI_ISteamNetworkingMessages_ exports', () => {
    expect(validateManifest(messages)).toEqual([])
    expect(messages.methods).toHaveLength(6)
    for (const m of messages.methods) {
      expect(m.mode ?? messages.mode).toBe('wire')
      expect(m.helperFlat).toBe(`SteamAPI_ISteamNetworkingMessages_${m.name}`)
    }
  })

  it('ReceiveMessagesOnChannel is an out-messages custom receive; send logs send/Messages', () => {
    const recv = method('ReceiveMessagesOnChannel')
    expect(recv.helperCustom).toBe('gl_net_receive_messages_ch')
    expect(recv.returnKind).toBe('int32')
    expect(recv.params.map((p) => p.kind)).toEqual([
      'value',
      'out-messages',
      'value'
    ])
    expect(at(recv.params, 1, 'recv params').countParam).toBe('nMaxMessages')
    expect(method('SendMessageToUser').evidence).toEqual({
      kind: 'send',
      iface: 'Messages'
    })
    expect(method('GetSessionConnectionInfo').helperCustom).toBe(
      'gl_net_session_info'
    )
    expect(header).toContain('gl_net_receive_messages_ch')
  })

  it('no method auto-accepts a session on the helper side', () => {
    expect(method('AcceptSessionWithUser').helperCustom).toBeUndefined()
    expect(at(method('AcceptSessionWithUser').params, 0, 'params').kind).toBe(
      'in-struct'
    )
  })
})

describe('58-18 older-version signature equality (T-58-56)', () => {
  const sockets012 = real.find(
    (m) => m.interface === 'SteamNetworkingSockets012'
  )!
  const sockets013 = real.find(
    (m) => m.interface === 'SteamNetworkingSockets013'
  )!

  test('the real older manifest passes validation against the newest', () => {
    expect(validateManifest(sockets012, real)).toEqual([])
  })

  test('SteamNetworkingSockets012 is built from its own Proton block, not aliased', () => {
    expect(sockets012.ordinal).not.toBe(sockets013.ordinal)
    expect(sockets012.source.file).toBe(
      'lsteamclient/winISteamNetworkingSockets.c'
    )
    expect(sockets012.helperInterface).toBe(sockets013.helperInterface)
    expect(sockets012.flatAccessor).toBe(
      'SteamAPI_SteamNetworkingSockets_SteamAPI_v012'
    )
    // SendMessages gained a parameter in 013: it must not be wired on 012
    const send = sockets012.methods.find((m) => m.name === 'SendMessages')!
    expect(send.mode).not.toBe('wire')
  })

  test('refuses an older wired method whose params differ, naming both versions', () => {
    const bad = JSON.parse(JSON.stringify(sockets012)) as InterfaceManifestV2
    const send = bad.methods.find((m) => m.name === 'SendMessages')!
    send.mode = 'wire'
    send.helperFlat = 'SteamAPI_ISteamNetworkingSockets_SendMessages'
    const errors = validateManifest(bad, real)
    const hit = errors.find((e) => e.includes('SendMessages'))
    expect(hit).toContain('SteamNetworkingSockets012')
    expect(hit).toContain('SteamNetworkingSockets013')
  })

  test('SteamFriends017 wires exactly the measured invite dialog method added by 58-18', () => {
    const f = real.find((m) => m.interface === 'SteamFriends017')!
    const inv = f.methods.find(
      (m) => m.name === 'ActivateGameOverlayInviteDialog'
    )!
    expect(inv.mode).toBe('wire')
    expect(inv.helperFlat).toBe(
      'SteamAPI_ISteamFriends_ActivateGameOverlayInviteDialog'
    )
    // 58-29: the helper remembers the lobby the game asked to invite to
    expect(inv.helperCustom).toBe('gl_friends_invite_dialog')
    // rich presence was not observed: nothing wired for it
    for (const n of ['SetRichPresence', 'GetFriendRichPresence']) {
      expect(f.methods.find((m) => m.name === n)?.mode).not.toBe('wire')
    }
  })
})

describe('stub methods that return a SteamAPICall_t complete as a failure', () => {
  // Core Keeper (1621690) hung before its first frame once Facepunch Steam init
  // succeeded: ISteamUGC SendQueryUGCRequest was a plain stub answering the
  // invalid handle 0, which Facepunch awaits forever through IsAPICallCompleted.
  const ugc016 = JSON.parse(
    readFileSync(join(SDK_DIR, 'isteamugc016.manifest.json'), 'utf-8')
  ) as InterfaceManifestV2

  function body(c: string, fn: string): string {
    const start = c.indexOf(`THISCALL ${fn}(`)
    expect(start).toBeGreaterThan(-1)
    return c.slice(start, c.indexOf('\n}\n', start))
  }

  it('a stubbed SendQueryUGCRequest returns a minted handle completed as k_EResultFail', () => {
    const stubbed: InterfaceManifestV2 = {
      ...ugc016,
      methods: ugc016.methods.map((m) => ({ ...m, mode: 'stub' as const }))
    }
    const c = generateShimC([stubbed])
    const fn = body(c, 'vt_STEAMUGC_INTERFACE_VERSION016_SendQueryUGCRequest')
    expect(fn).toContain('return gl_stub_fail_call_result(3401, 280u, 8u);')
    expect(fn).not.toContain('return 0LL;')
    expect(c).toContain('uint32_t fail = 2;')
    // the stub still reports itself, and the handle is never the invalid 0
    expect(fn).toContain('gamelib_stubcall_note(')
    expect(c).toContain('0x474C000000000000ULL')
  })

  it('the wired SendQueryUGCRequest forwards, and completes as the same failure when refused', () => {
    const fn = body(
      generateShimC([ugc016]),
      'vt_STEAMUGC_INTERFACE_VERSION016_SendQueryUGCRequest'
    )
    expect(fn).toContain('bridge_transact(49, 4,')
    expect(fn).toContain(
      'return ret != 0 ? ret : gl_stub_fail_call_result(3401, 280u, 8u);'
    )
    expect(fn).not.toContain('return 0;')
  })

  it('stores for polling, announces in manual dispatch, holds otherwise', () => {
    const c = generateShimC([ugc016])
    const start = c.indexOf('static uint64_t gl_stub_fail_call_result(')
    const fn = c.slice(start, c.indexOf('\n}\n', start))
    expect(fn).toContain('gl_md_store_result(h, id, failed, cub, body, now);')
    expect(fn).toContain(
      'if (!gl_md_enabled) gl_cr_hold(h, id, failed, cub, body, now);'
    )
    // the result buffer is big enough for the 280-byte struct
    const held = /#define GL_CR_HELD_MAX_BYTES (\d+)/.exec(c)
    expect(Number(held?.[1])).toBeGreaterThanOrEqual(280)
  })

  it('CheckFileSignature completes as a failed call in every served SteamUtils version (261230-k7s)', () => {
    const utils = real.filter((m) => m.family === 'SteamUtils')
    expect(utils.length).toBeGreaterThan(0)
    const c = generateShimC(utils)
    for (const m of utils) {
      expect(body(c, `vt_${m.interface}_CheckFileSignature`)).toContain(
        'return gl_stub_fail_call_result(705, 4u, GL_STUB_CR_IO_FAILURE);'
      )
    }
  })

  it('other stub methods keep answering zero', () => {
    const c = generateShimC([ugc016])
    const fn = body(c, 'vt_STEAMUGC_INTERFACE_VERSION016_SubscribeItem')
    expect(fn).toContain('return 0LL;')
  })

  // 261223-vkt: All Will Fall awaits DoesEventRecordingExist and
  // DoesGamePhaseRecordingExist (SteamTimeline v004) the same way. Neither
  // result struct has an m_eResult, so an all-zero body ("no recording") is
  // the truthful answer.
  describe('SteamTimeline v004 recording-exists calls (261223-vkt)', () => {
    const timeline004 = real.find(
      (x) => x.interface === 'STEAMTIMELINE_INTERFACE_V004'
    ) as InterfaceManifestV2

    it('DoesEventRecordingExist and DoesGamePhaseRecordingExist complete at once with no m_eResult', () => {
      const c = generateShimC([timeline004])
      const ev = body(
        c,
        'vt_STEAMTIMELINE_INTERFACE_V004_DoesEventRecordingExist'
      )
      expect(ev).toContain(
        'return gl_stub_fail_call_result(6002, 16u, GL_STUB_CR_NO_ERESULT);'
      )
      expect(ev).not.toContain('return 0LL;')
      const ph = body(
        c,
        'vt_STEAMTIMELINE_INTERFACE_V004_DoesGamePhaseRecordingExist'
      )
      expect(ph).toContain(
        'return gl_stub_fail_call_result(6001, 88u, GL_STUB_CR_NO_ERESULT);'
      )
      expect(ph).not.toContain('return 0LL;')
    })

    it('the three event-creating methods still return the invalid handle 0', () => {
      const c = generateShimC([timeline004])
      for (const n of [
        'AddInstantaneousTimelineEvent',
        'AddRangeTimelineEvent',
        'StartRangeTimelineEvent'
      ]) {
        expect(body(c, `vt_STEAMTIMELINE_INTERFACE_V004_${n}`)).toContain(
          'return 0LL;'
        )
      }
    })

    it('the sentinel is defined and the m_eResult write is skipped and overflow-safe', () => {
      const c = generateShimC([timeline004])
      expect(c).toContain('#define GL_STUB_CR_NO_ERESULT 0xFFFFFFFFu')
      const start = c.indexOf('static uint64_t gl_stub_fail_call_result(')
      const fn = c.slice(start, c.indexOf('\n}\n', start))
      expect(fn).toContain('eresult_off != GL_STUB_CR_NO_ERESULT')
      expect(fn).toContain('eresult_off > cub - 4')
      expect(fn).not.toContain('eresult_off + 4')
    })

    it('the 88-byte phase struct fits the held buffer', () => {
      const c = generateShimC([timeline004])
      const held = /#define GL_CR_HELD_MAX_BYTES (\d+)/.exec(c)
      expect(Number(held?.[1])).toBeGreaterThanOrEqual(280)
    })
  })
})

describe('quick 261120-rdo: x86 modern lookup family and manifest-backed x86 null objects (D-53-09 tier 1)', () => {
  const x86Only: InterfaceManifestV2 = {
    schemaVersion: 2,
    interface: 'GameLibRdoX86001',
    family: 'GameLibRdoX86',
    ordinal: 9101,
    arches: ['x86'],
    mode: 'stub',
    complete: true,
    flatAccessor: 'SteamAPI_GameLibRdoX86_v001',
    source: { kind: 'synthetic', ref: 'unit test', file: 'n/a' },
    methods: [
      {
        slot: 0,
        name: 'Noop_TESTONLY',
        returns: 'void',
        returnKind: 'void',
        stackBytes: 0,
        params: []
      }
    ]
  }
  const x64Only: InterfaceManifestV2 = {
    schemaVersion: 2,
    interface: 'GameLibRdoX64001',
    family: 'GameLibRdoX64',
    ordinal: 9102,
    arches: ['x64'],
    mode: 'stub',
    complete: true,
    flatAccessor: 'SteamAPI_GameLibRdoX64_v001',
    source: { kind: 'synthetic', ref: 'unit test', file: 'n/a' },
    methods: [
      {
        slot: 0,
        name: 'Wide_TESTONLY',
        returns: 'uint64',
        returnKind: 'int64',
        stackBytes: 12,
        params: []
      },
      {
        slot: 1,
        name: 'Sret_TESTONLY',
        returns: 'Big_t',
        returnKind: 'class',
        structSize: 40,
        stackBytes: 12,
        params: [{ name: 'h', type: 'uint64' }]
      }
    ]
  }

  it('(a) the x86 .def lists each of the 9 modern names exactly once', () => {
    const lines = generateDefFile([x86Only, x64Only], 'x86').split('\n')
    expect(MODERN_LOOKUP_FLAT_EXPORTS).toHaveLength(9)
    for (const name of MODERN_LOOKUP_FLAT_EXPORTS) {
      expect(lines.filter((l) => l === name)).toHaveLength(1)
    }
  })

  it('(b) generateShimC has an i386 modern block whose bodies use x86_null_object_for_version and never x64_', () => {
    const c = generateShimC([x86Only, x64Only])
    const start = c.indexOf(
      '#if defined(__i386__)\nstatic uintptr_t g_gamelib_context_counter = 1;'
    )
    expect(start).toBeGreaterThan(-1)
    const end = c.indexOf('\n#endif\n', start)
    const block = c.slice(start, end)
    expect(block).toContain('x86_null_object_for_version(pszVersion)')
    expect(block).not.toContain('x64_')
    expect(block).not.toContain('x86_64')
    for (const name of MODERN_LOOKUP_FLAT_EXPORTS) {
      expect(block).toMatch(new RegExp(`\\b${name}\\(`))
    }
  })

  it('(c) an x64-only manifest gets an arity-exact x86 null clone: 12 stack bytes = 3 dummies, sret keeps the real pointer', () => {
    const c = generateShimC([x86Only, x64Only])
    expect(c).toContain('g_x86null_gamelibrdox64001_vtbl')
    expect(c).toContain(
      '{ "GameLibRdoX64001", &g_x86null_gamelibrdox64001_instance }'
    )
    const wide = c.match(/vt_X86Null_GameLibRdoX64001_Wide_TESTONLY\(([^)]*)\)/)
    expect(wide).not.toBeNull()
    expect(
      (
        at(wide as RegExpMatchArray, 1, 'wide params').match(
          /uint32_t dummy/g
        ) ?? []
      ).length
    ).toBe(3)
    const sret = c.match(/vt_X86Null_GameLibRdoX64001_Sret_TESTONLY\(([^)]*)\)/)
    expect(sret).not.toBeNull()
    const sretParams = at(sret as RegExpMatchArray, 1, 'sret params')
    expect(sretParams).toContain('void *sretOut')
    expect((sretParams.match(/uint32_t dummy/g) ?? []).length).toBe(2)
    expect(c).toContain('memset(sretOut, 0, 40);')
    // an x86-served manifest never gets a null clone, and the table is only in the i386 block
    expect(c).not.toContain('X86Null_GameLibRdoX86001')
    expect(c).not.toContain('g_x86null_gamelibrdox86001')
    expect(emitX86NullObjects([x86Only, x64Only])).toMatch(
      /^[\s\S]*#if defined\(__i386__\)\n[\s\S]*#endif\n\n$/
    )
  })

  it('(c2) the null clones are a fallback only: never rows of g_iface_table', () => {
    const c = generateShimC([x86Only, x64Only])
    const tableAt = c.indexOf('g_iface_table[] =')
    expect(tableAt).toBeGreaterThan(-1)
    const tableEnd = c.indexOf('};', tableAt)
    expect(c.slice(tableAt, tableEnd)).not.toContain('x86null')
  })

  it('(d) the generator fails closed on an x64-only method whose stackBytes is not a multiple of 4, or an sret below 4', () => {
    const bad = (stackBytes: number, kind: 'int64' | 'class') => ({
      ...x64Only,
      methods: [
        {
          slot: 0,
          name: 'Bad_TESTONLY',
          returns: kind === 'class' ? 'Big_t' : 'uint64',
          returnKind: kind,
          ...(kind === 'class' ? { structSize: 16 } : {}),
          stackBytes,
          params: []
        }
      ]
    })
    expect(() => emitX86NullObjects([bad(10, 'int64')])).toThrow(
      /multiple of 4/
    )
    expect(() => emitX86NullObjects([bad(-4, 'int64')])).toThrow(
      /multiple of 4/
    )
    expect(() => emitX86NullObjects([bad(0, 'class')])).toThrow(/sret/)
    expect(() => emitX86NullObjects([bad(8, 'int64')])).not.toThrow()
  })

  it('(d2) with no x64-only manifest the lookup still compiles to a NULL answer', () => {
    const c = emitX86NullObjects([x86Only])
    expect(c).toContain('static void *x86_null_object_for_version')
    expect(c).not.toContain('g_x86_null_table')
  })

  it('(e) the x64 modern block literal and the x64 .def are unchanged by the x86 block', () => {
    const c = generateShimC([x86Only, x64Only])
    expect(c).toContain(
      '#if defined(__x86_64__)\nvoid *SteamInternal_CreateInterface'
    )
    const all = loadAllManifests()
    expect(generateDefFile(all, 'x64')).toBe(
      readFileSync(
        join(
          __dirname,
          '..',
          '..',
          'native/steam-bridge/generated/steam_api64.def'
        ),
        'utf-8'
      )
    )
  })
})
