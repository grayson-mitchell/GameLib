/**
 * Phase 51 Plan 11 Task 2: unit tests for the one-shot Proton inventory
 * extractor. `parseProtonThunks` is exercised against a synthetic fixture
 * (`fixtures/protonThunkExcerpt.txt`) carrying the three real Proton thunk
 * shapes under INVENTED family/version/method names -- no vendored Valve
 * Steamworks SDK header text anywhere in this file or the fixture (D-09).
 */

import { readFileSync, rmSync, writeFileSync } from 'fs'
import { join } from 'path'

import {
  ALLOWED_PROTON_REFS,
  applyWirePolicy,
  demoteSignatureMismatches,
  buildNullSretInventory,
  classifyProtonReturn,
  computeFlatAccessor,
  manifestFilenameFor,
  mapProtonCType,
  parseProtonThunks,
  preserveAccessorFields,
  LSTEAMCLIENT_PROTON_SHA,
  parseArgvProtonRef,
  PINNED_PROTON_SHA,
  resolveOrdinal,
  splitProtonParam,
  type WirePolicy
} from '../extractProtonInventory'
import { at, defined } from './fixtures/indexed'

const FIXTURE_PATH = join(__dirname, 'fixtures', 'protonThunkExcerpt.txt')
const fixtureText = readFileSync(FIXTURE_PATH, 'utf-8')

describe('parseProtonThunks (synthetic fixture, D-09 -- no vendored SDK text)', () => {
  const methods = parseProtonThunks(fixtureText, 'AbiFamily', 'AbiFamily002')

  it('returns methods in VTABLE_ADD_FUNC order with contiguous slot indices 0..n-1', () => {
    expect(methods.map((m) => m.name)).toEqual([
      'GetWidgetCount',
      'GetWidgetID',
      'SetWidgetName'
    ])
    expect(methods.map((m) => m.slot)).toEqual([0, 1, 2])
  })

  it('a zero-arg int32_t-returning method: stackBytes = wrapper size (4) - 4 = 0, returnKind int32', () => {
    const m = methods.find((x) => x.name === 'GetWidgetCount')!
    expect(m.stackBytes).toBe(0)
    expect(m.returnKind).toBe('int32')
    expect(m.params).toEqual([])
  })

  it('an sret CSteamID-returning method: returnKind class, structSize 8, stackBytes = 8 - 4 = 4, no synthetic _ret param leaks through', () => {
    const m = methods.find((x) => x.name === 'GetWidgetID')!
    expect(m.returnKind).toBe('class')
    expect(m.structSize).toBe(8)
    expect(m.stackBytes).toBe(4)
    expect(m.params).toEqual([])
  })

  it('a void-returning method with two real params: both params captured with mapped types, the synthetic leading `this` stripped, stackBytes = 8 - 4 = 4', () => {
    const m = methods.find((x) => x.name === 'SetWidgetName')!
    expect(m.returnKind).toBe('void')
    expect(m.stackBytes).toBe(4)
    expect(m.params).toEqual([
      { name: 'widgetID', type: 'uint32' },
      { name: 'pchName', type: 'const char*' }
    ])
  })

  it('throws a clear error when the requested version has no __ASM_VTABLE block in the text', () => {
    expect(() =>
      parseProtonThunks(fixtureText, 'AbiFamily', 'AbiFamily999')
    ).toThrow(/__ASM_VTABLE/)
  })
})

describe('mapProtonCType', () => {
  it('maps every scalar type the 51-11 action text names', () => {
    expect(mapProtonCType('int32_t')).toBe('int32')
    expect(mapProtonCType('uint32_t')).toBe('uint32')
    expect(mapProtonCType('uint64_t')).toBe('uint64')
    expect(mapProtonCType('int8_t')).toBe('bool')
    expect(mapProtonCType('uint16_t')).toBe('uint32')
    expect(mapProtonCType('float')).toBe('float')
    expect(mapProtonCType('double')).toBe('double')
    expect(mapProtonCType('CSteamID')).toBe('CSteamID')
  })

  it('maps the dedicated out-value pointer tokens', () => {
    expect(mapProtonCType('int32_t *')).toBe('int32*')
    expect(mapProtonCType('float *')).toBe('float*')
    expect(mapProtonCType('int8_t *')).toBe('bool*')
    expect(mapProtonCType('const char *')).toBe('const char*')
  })

  it('drops a top-level const on a by-value scalar (261223-vkt: Proton spells ulEvent const uint64_t)', () => {
    expect(mapProtonCType('const uint64_t')).toBe('uint64')
    expect(mapProtonCType('const float')).toBe('float')
    expect(mapProtonCType('const uint32_t')).toBe('uint32')
  })

  it('keeps const on a pointer type', () => {
    expect(mapProtonCType('const char *')).toBe('const char*')
    expect(mapProtonCType('const void *')).toBe('const void*')
  })

  it('normalizes an unrecognized pointer type to end with a single *, never duplicating it', () => {
    expect(mapProtonCType('FriendGameInfo_t *')).toBe('FriendGameInfo_t*')
  })
})

describe('splitProtonParam', () => {
  it('splits a normal "type name" declaration', () => {
    expect(splitProtonParam('const char *pchName')).toEqual({
      name: 'pchName',
      type: 'const char*'
    })
  })

  it('normalizes a function-pointer param to a generic void* with its real name extracted', () => {
    expect(
      splitProtonParam('void (*W_CDECL pFunction)(int32_t, const char *)')
    ).toEqual({ name: 'pFunction', type: 'void*' })
  })
})

describe('classifyProtonReturn', () => {
  it('void -> void', () => {
    expect(classifyProtonReturn('void')).toEqual({
      returnKind: 'void',
      returns: 'void',
      sret: false
    })
  })

  it('const char * -> string (never the sret path)', () => {
    expect(classifyProtonReturn('const char *')).toEqual({
      returnKind: 'string',
      returns: 'const char*',
      sret: false
    })
  })

  it('CSteamID * -> class/sret, structBaseType CSteamID', () => {
    expect(classifyProtonReturn('CSteamID *')).toEqual({
      returnKind: 'class',
      returns: 'CSteamID',
      sret: true,
      structBaseType: 'CSteamID'
    })
  })

  it('int8_t -> int32/bool (Steamworks bool convention)', () => {
    expect(classifyProtonReturn('int8_t')).toEqual({
      returnKind: 'int32',
      returns: 'bool',
      sret: false
    })
  })

  it('uint64_t -> int64/uint64 (8-byte register return, never sret)', () => {
    expect(classifyProtonReturn('uint64_t')).toEqual({
      returnKind: 'int64',
      returns: 'uint64',
      sret: false
    })
  })
})

describe('applyWirePolicy', () => {
  const policy: WirePolicy = {
    AbiFamily: {
      GetWidgetCount: { helperFlat: 'SteamAPI_IAbiFamily_GetWidgetCount' },
      SetWidgetName: {
        helperFlat: 'SteamAPI_IAbiFamily_SetWidgetName',
        params: { pchName: { kind: 'in-string' } }
      }
    }
  }

  it('marks a listed method mode wire, attaching helperFlat, and leaves unlisted methods untouched', () => {
    const methods = parseProtonThunks(fixtureText, 'AbiFamily', 'AbiFamily002')
    const wired = applyWirePolicy(methods, 'AbiFamily', policy)

    const getWidgetCount = wired.find((m) => m.name === 'GetWidgetCount')!
    expect(getWidgetCount.mode).toBe('wire')
    expect(getWidgetCount.helperFlat).toBe('SteamAPI_IAbiFamily_GetWidgetCount')

    const getWidgetId = wired.find((m) => m.name === 'GetWidgetID')!
    expect(getWidgetId.mode).toBeUndefined()
    expect(getWidgetId.helperFlat).toBeUndefined()
  })

  it('overrides a named param kind without disturbing its type or other params', () => {
    const methods = parseProtonThunks(fixtureText, 'AbiFamily', 'AbiFamily002')
    const wired = applyWirePolicy(methods, 'AbiFamily', policy)

    const setWidgetName = wired.find((m) => m.name === 'SetWidgetName')!
    expect(setWidgetName.params).toEqual([
      { name: 'widgetID', type: 'uint32' },
      { name: 'pchName', type: 'const char*', kind: 'in-string' }
    ])
  })

  it('is a no-op when the family has no policy entries at all', () => {
    const methods = parseProtonThunks(fixtureText, 'AbiFamily', 'AbiFamily002')
    expect(applyWirePolicy(methods, 'OtherFamily', policy)).toEqual(methods)
  })

  it('silently ignores a policy entry whose method name is absent from this version (forward-compat for a later version)', () => {
    const methods = parseProtonThunks(fixtureText, 'AbiFamily', 'AbiFamily002')
    const widerPolicy: WirePolicy = {
      AbiFamily: {
        NotInThisVersion: { helperFlat: 'SteamAPI_IAbiFamily_NotInThisVersion' }
      }
    }
    expect(applyWirePolicy(methods, 'AbiFamily', widerPolicy)).toEqual(methods)
  })
})

describe('applyWirePolicy 58-06 passthrough', () => {
  it('copies elemSize, and takes a repack struct size from the measured layout of its own type', () => {
    const struct = (type: string) =>
      applyWirePolicy(
        [
          {
            slot: 0,
            name: 'Get',
            returns: 'bool',
            returnKind: 'int32',
            stackBytes: 8,
            params: [
              { name: 'out', type },
              { name: 'ids', type: 'uint64*' }
            ]
          }
        ],
        'AbiFamily',
        {
          AbiFamily: {
            Get: {
              helperFlat: 'SteamAPI_IAbiFamily_Get',
              params: {
                out: { kind: 'out-struct', repack: true },
                ids: { kind: 'out-buffer', sizeParam: 'n', elemSize: 8 }
              }
            }
          }
        }
      )[0]?.params
    expect(struct('w_SteamUGCDetails_t_128x*')?.[0]?.structSize).toBe(9776)
    const newer = struct('w_SteamUGCDetails_t_160*')
    expect(newer?.[0]?.structSize).toBe(9784)
    expect(newer?.[1]?.elemSize).toBe(8)
    expect(() => struct('w_Unmeasured_t*')).toThrow(/no measured layout/)
  })

  it('copies structSize, capBytes, shimLocal and helperCustom into the manifest methods', () => {
    const methods = parseProtonThunks(fixtureText, 'AbiFamily', 'AbiFamily002')
    const policy: WirePolicy = {
      AbiFamily: {
        SetWidgetName: {
          helperFlat: 'SteamAPI_IAbiFamily_SetWidgetName',
          helperCustom: 'gl_set_widget_name',
          params: {
            pchName: {
              kind: 'out-buffer',
              sizeParam: 'widgetID',
              capBytes: 61440
            },
            widgetID: {
              kind: 'value',
              structSize: 136,
              countParam: 'widgetCount'
            }
          }
        },
        GetWidgetID: { shimLocal: true }
      }
    }
    const wired = applyWirePolicy(methods, 'AbiFamily', policy)

    const set = wired.find((m) => m.name === 'SetWidgetName')!
    expect(set.helperCustom).toBe('gl_set_widget_name')
    expect(set.shimLocal).toBeUndefined()
    expect(set.params.find((p) => p.name === 'pchName')!.capBytes).toBe(61440)
    expect(set.params.find((p) => p.name === 'widgetID')!.structSize).toBe(136)
    expect(set.params.find((p) => p.name === 'widgetID')!.countParam).toBe(
      'widgetCount'
    )

    // a shimLocal entry needs no helperFlat
    const local = wired.find((m) => m.name === 'GetWidgetID')!
    expect(local.mode).toBe('wire')
    expect(local.shimLocal).toBe(true)
    expect(local.helperFlat).toBeUndefined()
  })
})

describe('computeFlatAccessor', () => {
  it('modern "<Family><digits>" versions get SteamAPI_<Family>_v<digits>', () => {
    expect(computeFlatAccessor('SteamUser016', 'SteamUser')).toBe(
      'SteamAPI_SteamUser_v016'
    )
  })

  it('old-style "<WHATEVER>_INTERFACE_VERSION0NN" versions synthesize from the family + trailing digits', () => {
    expect(
      computeFlatAccessor('STEAMAPPS_INTERFACE_VERSION004', 'SteamApps')
    ).toBe('SteamAPI_SteamApps_v004')
  })
})

describe('manifestFilenameFor', () => {
  it('keeps the pre-51-11 bare-family filenames for SteamUser023/SteamFriends018', () => {
    expect(manifestFilenameFor('SteamUser023', 'SteamUser')).toBe(
      'isteamuser.manifest.json'
    )
    expect(manifestFilenameFor('SteamFriends018', 'SteamFriends')).toBe(
      'isteamfriends.manifest.json'
    )
  })

  it('derives i<family><digits>.manifest.json for every other version', () => {
    expect(manifestFilenameFor('SteamUser016', 'SteamUser')).toBe(
      'isteamuser016.manifest.json'
    )
    expect(
      manifestFilenameFor('STEAMAPPS_INTERFACE_VERSION004', 'SteamApps')
    ).toBe('isteamapps004.manifest.json')
  })
})

describe('resolveOrdinal (append-only)', () => {
  it('assigns max+1 for a new version and never reassigns an existing one', () => {
    const scratchPath = join(
      __dirname,
      '..',
      '..',
      'node_modules',
      '.gamelib-ordinals-test.json'
    )
    writeFileSync(scratchPath, JSON.stringify({ A: 1, B: 2 }))
    try {
      expect(resolveOrdinal('A', scratchPath)).toBe(1)
      expect(resolveOrdinal('C', scratchPath)).toBe(3)
      const persisted = JSON.parse(readFileSync(scratchPath, 'utf-8'))
      expect(persisted).toEqual({ A: 1, B: 2, C: 3 })
      // Re-resolving C again must return the SAME value, never bump it.
      expect(resolveOrdinal('C', scratchPath)).toBe(3)
    } finally {
      rmSync(scratchPath, { force: true })
    }
  })
})

describe('53-12: struct-pointer returns never emit pointer + synthetic _ret', () => {
  const thunk = (ret: string, params: string): string =>
    [
      'DEFINE_THISCALL_WRAPPER(winIAbiFamily_AbiFamily003_GetThing, 12)',
      `${ret} __thiscall winIAbiFamily_AbiFamily003_GetThing(struct w_steam_iface *_this${params})`,
      '{',
      '}',
      '__ASM_BLOCK_BEGIN(winIAbiFamily_AbiFamily003_vtables)',
      '    __ASM_VTABLE(winIAbiFamily_AbiFamily003,',
      '        VTABLE_ADD_FUNC(winIAbiFamily_AbiFamily003_GetThing)',
      '    );',
      '__ASM_BLOCK_END'
    ].join('\n')

  it('a measured struct pointer return is class + structSize with `_ret` stripped', () => {
    const [maybeM] = parseProtonThunks(
      thunk(
        'InputAnalogActionData_t *',
        ', InputAnalogActionData_t *_ret, uint64_t h'
      ),
      'AbiFamily',
      'AbiFamily003'
    )
    const m = defined(maybeM, 'parsed thunk')
    expect(m.returnKind).toBe('class')
    expect(m.structSize).toBe(16)
    expect(m.params).toEqual([{ name: 'h', type: 'uint64' }])
  })

  it('classifyProtonReturn maps InputAnalogActionData_t * to class/sret', () => {
    expect(classifyProtonReturn('InputAnalogActionData_t *')).toEqual({
      returnKind: 'class',
      returns: 'InputAnalogActionData_t',
      sret: true,
      structBaseType: 'InputAnalogActionData_t'
    })
  })

  it('an unknown struct pointer return with a leading `_ret` param throws', () => {
    expect(() =>
      parseProtonThunks(
        thunk('MysteryStruct_t *', ', MysteryStruct_t *_ret, uint64_t h'),
        'AbiFamily',
        'AbiFamily003'
      )
    ).toThrow(/unrecognized struct type "MysteryStruct_t"/)
  })

  it('a genuine void * return keeps its params and stays pointer (51-14 regression)', () => {
    const [maybeM] = parseProtonThunks(
      thunk('void *', ', uint32_t a, uint32_t b'),
      'AbiFamily',
      'AbiFamily003'
    )
    const m = defined(maybeM, 'parsed thunk')
    expect(m.returnKind).toBe('pointer')
    expect(m.params).toHaveLength(2)
  })
})

describe('buildNullSretInventory (synthetic fixture, D-09)', () => {
  it('records the one sret version with its slot count and sret slots', () => {
    const inv = buildNullSretInventory({ AbiFamily: fixtureText })
    expect(Object.keys(inv.versions)).toEqual(['AbiFamily002'])
    expect(inv.versions.AbiFamily002).toEqual({
      family: 'AbiFamily',
      slotCount: 3,
      sret: [{ slot: 1, name: 'GetWidgetID', structSize: 8 }]
    })
    expect(inv.source.ref).toBe(PINNED_PROTON_SHA)
  })

  it('yields no entry for a version without any _ret thunk param', () => {
    const text = [
      'DEFINE_THISCALL_WRAPPER(winIAbiFamily_AbiFamily003_GetCount, 4)',
      'int32_t __thiscall winIAbiFamily_AbiFamily003_GetCount(struct w_steam_iface *_this)',
      '{',
      '}',
      '__ASM_VTABLE(winIAbiFamily_AbiFamily003,',
      '    VTABLE_ADD_FUNC(winIAbiFamily_AbiFamily003_GetCount));'
    ].join('\n')
    expect(buildNullSretInventory({ AbiFamily: text }).versions).toEqual({})
  })

  it('emits version keys in sorted order', () => {
    const inv = buildNullSretInventory({ AbiFamily: fixtureText })
    const keys = Object.keys(inv.versions)
    expect(keys).toEqual([...keys].sort())
  })
})

describe('parseArgvProtonRef (58-03, T-58-06)', () => {
  it('defaults to the proton_9.0 pin', () => {
    expect(parseArgvProtonRef([])).toBe(PINNED_PROTON_SHA)
  })
  it('accepts the lsteamclient pin', () => {
    expect(parseArgvProtonRef(['--proton-ref', LSTEAMCLIENT_PROTON_SHA])).toBe(
      LSTEAMCLIENT_PROTON_SHA
    )
    expect(ALLOWED_PROTON_REFS).toEqual([
      PINNED_PROTON_SHA,
      LSTEAMCLIENT_PROTON_SHA
    ])
  })
  it('rejects unlisted refs and branch names', () => {
    expect(() => parseArgvProtonRef(['--proton-ref', 'proton_9.0'])).toThrow()
    expect(() => parseArgvProtonRef(['--proton-ref', 'a'.repeat(40)])).toThrow()
    expect(() => parseArgvProtonRef(['--proton-ref'])).toThrow()
  })
})

describe('preserveAccessorFields (58-12)', () => {
  const entry = { family: 'F', arches: ['x64' as const], titles: [] }
  it('keeps hand-set accessor fields from the existing manifest', () => {
    expect(
      preserveAccessorFields(
        { helperInterface: 'H', flatAccessor: 'A', flatAccessorAliases: ['B'] },
        entry
      )
    ).toEqual({
      helperInterface: 'H',
      flatAccessor: 'A',
      flatAccessorAliases: ['B']
    })
  })
  it('lets the acceptance entry override, and tolerates no manifest', () => {
    expect(
      preserveAccessorFields(
        { helperInterface: 'H' },
        { ...entry, helperInterface: 'X' }
      ).helperInterface
    ).toBe('X')
    expect(preserveAccessorFields(null, entry)).toEqual({})
  })
})

describe('applyWirePolicy 58-14 return and param type overrides', () => {
  it('replaces a return type, a param type and a param name when the policy says so', () => {
    const methods = parseProtonThunks(fixtureText, 'AbiFamily', 'AbiFamily002')
    const policy: WirePolicy = {
      AbiFamily: {
        SetWidgetName: {
          shimLocal: true,
          returns: { type: 'void*', kind: 'pointer' },
          params: {
            widgetID: { kind: 'value', type: 'int32', name: 'cbWidget' }
          }
        }
      }
    }
    const wired = applyWirePolicy(methods, 'AbiFamily', policy)
    const set = wired.find((m) => m.name === 'SetWidgetName')!
    expect(set.returns).toBe('void*')
    expect(set.returnKind).toBe('pointer')
    expect(set.params[0]).toEqual({
      name: 'cbWidget',
      type: 'int32',
      kind: 'value'
    })
    // an unlisted method keeps Proton's parsed return untouched
    const other = wired.find((m) => m.name === 'GetWidgetID')!
    expect(other.returns).toBe(
      methods.find((m) => m.name === 'GetWidgetID')!.returns
    )
  })
})

describe('demoteSignatureMismatches (58-18, T-58-56)', () => {
  const sig = (name: string, types: string[], mode: 'wire' | 'stub') =>
    ({
      slot: 0,
      name,
      returns: 'void',
      returnKind: 'void',
      stackBytes: 0,
      params: types.map((type, i) => ({ name: `p${i}`, type })),
      mode
    }) as unknown as Parameters<typeof demoteSignatureMismatches>[0][number]

  test('keeps a wired method with identical params and demotes a changed one', () => {
    const raw = [
      sig('Same', ['int32'], 'stub'),
      sig('Changed', ['int32'], 'stub')
    ]
    const wired = [
      sig('Same', ['int32'], 'wire'),
      sig('Changed', ['int32'], 'wire')
    ]
    const ref = [
      sig('Same', ['int32'], 'wire'),
      sig('Changed', ['int32', 'bool'], 'wire')
    ]
    const out = demoteSignatureMismatches(
      wired,
      raw,
      'SteamNetworkingSockets',
      ref
    )
    expect(at(out, 0, 'out').mode).toBe('wire')
    expect(at(out, 1, 'out').mode).toBe('stub')
  })

  test('is a no-op for the newest version and for unchecked families', () => {
    const wired = [sig('A', ['int32'], 'wire')]
    const raw = [sig('A', ['int32'], 'stub')]
    expect(
      demoteSignatureMismatches(wired, raw, 'SteamNetworkingSockets', null)
    ).toBe(wired)
    expect(
      demoteSignatureMismatches(wired, raw, 'SteamUser', [sig('A', [], 'wire')])
    ).toBe(wired)
  })
})
