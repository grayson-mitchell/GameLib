import { dialogAsyncArgs } from 'common/types/ipc/dialog'
import {
  expectFixtureCoverage,
  runFixtureTable,
  type FixtureTable
} from 'backend/testUtils/ipcSchemaFixtures'

const dialogTable: FixtureTable<typeof dialogAsyncArgs> = {
  openDialog: {
    valid: [
      [
        {
          buttonLabel: 'Choose',
          properties: ['openDirectory'],
          title: 'Move install',
          defaultPath: '/home/user/Games'
        }
      ],
      [
        {
          properties: ['openFile'],
          filters: [{ name: 'Executables', extensions: ['exe', 'bat'] }]
        }
      ],
      [{}]
    ],
    invalid: [
      [{ title: 'x', smuggled: true }],
      [{ properties: ['openEverything'] }],
      [{ filters: [{ name: 'x', extensions: ['a'], extra: 1 }] }],
      []
    ]
  }
}

// `clipboardReadText` and `clipboardWriteText` are native `app-shell` channels since Phase 98 (98-01): their vectors are pinned in
// nativeChannels.json and run by the Rust router's manifest test (`native_manifest_vectors_valid_accept_invalid_reject`).

describe('dialog and clipboard IPC schemas', () => {
  it('has a fixture for every channel', () => {
    expectFixtureCoverage(dialogAsyncArgs, dialogTable)
  })
  runFixtureTable(dialogAsyncArgs, dialogTable)
})
