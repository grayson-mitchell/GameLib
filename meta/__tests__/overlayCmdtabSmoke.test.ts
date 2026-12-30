/**
 * Smoke proof of overlay_cmdtab.dylib: Cmd+Tab still reaches winemac's handleCommandTab
 * while Steam's renderer keeps every key event. The fake renderer exchanges
 * nextEventMatchingMask: at load as Steam's does; the driver carries a fake
 * WineApplicationController and posts events to its own queue only. No window, no cursor
 * and no system-wide input, so this runs on any macOS desktop session.
 */
import { spawnSync } from 'node:child_process'
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

import { createFakeHomeProfile } from '../testUtils/fakeHomeProfile'
import { buildOverlayCmdtabCompileArgv } from '../buildSteamBridgeShims'

// argv: <keyCode> <modifierFlags> <captured 0|1> <dequeue 0|1>
const DRIVER_SOURCE = `
#import <AppKit/AppKit.h>
#import <objc/runtime.h>
static BOOL captured;
static int switches;
@interface WineApplicationController : NSObject
@end
@implementation WineApplicationController
+ (id)sharedController { static id c; if (!c) c = [self new]; return c; }
- (BOOL)areDisplaysCaptured { return captured; }
- (void)handleCommandTab { switches++; captured = NO; }
@end
int main(int argc, char **argv) {
  @autoreleasepool {
    if (argc != 5) return 2;
    unsigned short key = (unsigned short)atoi(argv[1]);
    NSEventModifierFlags flags = strtoul(argv[2], NULL, 0);
    captured = atoi(argv[3]) != 0;
    [NSApplication sharedApplication];
    NSEvent *down = [NSEvent keyEventWithType:NSEventTypeKeyDown location:NSZeroPoint
        modifierFlags:flags timestamp:0 windowNumber:0 context:nil characters:@"\\t"
        charactersIgnoringModifiers:@"\\t" isARepeat:NO keyCode:key];
    [NSApp postEvent:down atStart:NO];
    NSEvent *got = [NSApp nextEventMatchingMask:NSEventMaskKeyDown
        untilDate:[NSDate dateWithTimeIntervalSinceNow:0.2]
        inMode:NSDefaultRunLoopMode dequeue:atoi(argv[4]) != 0];
    // Overlay closed: winemac's own didSendEvent: handles it before the next queue turn.
    if (got != nil && [got keyCode] == 48 && captured) [[WineApplicationController sharedController] handleCommandTab];
    CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.2, false);
    printf("delivered=%d switches=%d\\n", got != nil, switches);
  }
  return 0;
}
`

const RENDERER_SOURCE = `
#import <AppKit/AppKit.h>
#import <objc/runtime.h>
@interface NSApplication (FakeSteam)
@end
@implementation NSApplication (FakeSteam)
- (NSEvent *)fakesteam_next:(NSEventMask)m untilDate:(NSDate *)d inMode:(NSRunLoopMode)o dequeue:(BOOL)q {
  NSEvent *e = [self fakesteam_next:m untilDate:d inMode:o dequeue:q];
  return getenv("FAKE_OVERLAY_OPEN") && [e type] == NSEventTypeKeyDown ? nil : e;
}
@end
__attribute__((constructor)) static void init(void) {
  Class c = [NSApplication class];
  method_exchangeImplementations(
      class_getInstanceMethod(c, @selector(nextEventMatchingMask:untilDate:inMode:dequeue:)),
      class_getInstanceMethod(c, @selector(fakesteam_next:untilDate:inMode:dequeue:)));
}
`

const COMMAND = '0x100000'
const COMMAND_SHIFT = '0x120000'
const COMMAND_OPTION = '0x180000'

function hasWindowServer(): boolean {
  if (process.platform !== 'darwin') return false
  const profile = createFakeHomeProfile({ prefix: 'gamelib-cmdtab-ws-' })
  try {
    const r = spawnSync('launchctl', ['managername'], {
      encoding: 'utf8',
      env: profile.childEnv(process.env),
      timeout: 10_000
    })
    return r.status === 0 && r.stdout.trim() === 'Aqua'
  } finally {
    profile.dispose()
  }
}
const windowServer = hasWindowServer()
if (process.platform === 'darwin' && !windowServer) {
  console.warn(
    'overlay_cmdtab smoke: SKIPPED, no window server (launchctl managername is not Aqua)'
  )
}

;(windowServer ? describe : describe.skip)('overlay_cmdtab.dylib smoke', () => {
  jest.setTimeout(120_000)
  const slice = process.arch === 'arm64' ? 'arm64' : 'x86_64'
  let tmp = ''
  let cmdtab = ''
  let renderer = ''
  let driver = ''

  function exec(command: string, args: string[], extra = {}): string {
    const profile = createFakeHomeProfile({ prefix: 'gamelib-cmdtab-' })
    try {
      const r = spawnSync(command, args, {
        encoding: 'utf8',
        env: profile.childEnv({ ...process.env, ...extra }),
        timeout: 60_000
      })
      if (r.status !== 0) {
        throw new Error(
          `${command} exited ${r.status}:\n${r.stdout}${r.stderr}`
        )
      }
      return r.stdout.trim()
    } finally {
      profile.dispose()
    }
  }

  beforeAll(() => {
    tmp = mkdtempSync(join(tmpdir(), 'cmdtab-smoke-'))
    cmdtab = join(tmp, 'overlay_cmdtab.dylib')
    renderer = join(tmp, 'renderer.dylib')
    driver = join(tmp, 'driver')
    const cc = buildOverlayCmdtabCompileArgv(slice, cmdtab)
    exec(cc.command, [...cc.args, '-Werror'])
    writeFileSync(join(tmp, 'renderer.m'), RENDERER_SOURCE)
    writeFileSync(join(tmp, 'driver.m'), DRIVER_SOURCE)
    const base = ['-arch', slice, '-framework', 'AppKit']
    exec('clang', [
      ...base,
      '-dynamiclib',
      '-o',
      renderer,
      join(tmp, 'renderer.m')
    ])
    exec('clang', [...base, '-o', driver, join(tmp, 'driver.m')])
  })

  afterAll(() => {
    if (tmp) rmSync(tmp, { recursive: true, force: true })
  })

  const play = (opts: {
    open: boolean
    fix?: boolean
    key?: number
    flags?: string
    captured?: boolean
    dequeue?: boolean
  }): string =>
    exec(
      driver,
      [
        String(opts.key ?? 48),
        opts.flags ?? COMMAND,
        opts.captured === false ? '0' : '1',
        opts.dequeue === false ? '0' : '1'
      ],
      {
        DYLD_INSERT_LIBRARIES:
          opts.fix === false ? renderer : `${cmdtab}:${renderer}`,
        ...(opts.open ? { FAKE_OVERLAY_OPEN: '1' } : {})
      }
    )

  it('reproduces the defect without the module', () => {
    expect(play({ open: true, fix: false })).toBe('delivered=0 switches=0')
  })

  it.each([COMMAND, COMMAND_SHIFT])(
    'overlay open: winemac switches once (flags %s), the event stays kept',
    (flags) => {
      expect(play({ open: true, flags })).toBe('delivered=0 switches=1')
    }
  )

  it('overlay closed: winemac switches once, not twice', () => {
    expect(play({ open: false })).toBe('delivered=1 switches=1')
  })

  it('does nothing when no display is captured (macOS does the switch)', () => {
    expect(play({ open: true, captured: false })).toBe('delivered=0 switches=0')
  })

  it('ignores other keys, Cmd+Option+Tab, and a peek', () => {
    expect(play({ open: true, key: 12 })).toBe('delivered=0 switches=0')
    expect(play({ open: true, flags: COMMAND_OPTION })).toBe(
      'delivered=0 switches=0'
    )
    expect(play({ open: true, dequeue: false })).toBe('delivered=0 switches=0')
  })
})
