// GameLib-owned Cmd+Tab fix for bridged games with the Steam overlay open. Not NotProton code.
//
// While a fullscreen game has the displays captured (winemac captures them for any display mode
// change), macOS does not do Cmd+Tab: the key goes to the game, and winemac does the switch itself
// (-[WineApplicationController didSendEvent:] -> handleCommandTab, which releases the displays and
// activates the previous app). Steam's renderer hooks
// -[NSApplication nextEventMatchingMask:untilDate:inMode:dequeue:] and keeps every key event while
// its overlay is open, so winemac never sees the Cmd+Tab and the player cannot leave the game.
//
// This module hooks the same method and must be inserted BEFORE Steam's dylibs: Steam exchanges the
// implementation it finds at load, so ours is the one it calls, and we see the event before it is
// kept. Events are never changed or dropped. After a Cmd+Tab was taken from the queue we ask winemac
// to do its switch, on the next main queue turn and only if the displays are still captured. With the
// overlay closed winemac has handled the key by then and holds no capture, so nothing happens twice.
//
// It needs no overlay open/closed signal, so it works on the DRM route too, which has no bridge
// helper to publish one. In a process without winemac it does nothing.

#import <AppKit/AppKit.h>
#import <dispatch/dispatch.h>
#import <objc/message.h>
#import <objc/runtime.h>
#import <stdio.h>
#import <string.h>
#import <unistd.h>

#define KEYCODE_TAB 48
#define LOG_CAP 32

typedef NSEvent *(*next_event_fn)(id, SEL, NSEventMask, NSDate *, NSRunLoopMode, BOOL);
static next_event_fn real_next_event;

// Main queue only.
static void cmdtab_log(const char *line)
{
	static int lines;
	if (lines++ < LOG_CAP)
		(void)!write(STDERR_FILENO, line, strlen(line));
}

// The same test as winemac's didSendEvent:, Cmd+Shift+Tab included.
static int is_command_tab(NSEvent *event)
{
	if ([event type] != NSEventTypeKeyDown || [event keyCode] != KEYCODE_TAB || [event isARepeat])
		return 0;
	NSEventModifierFlags flags = [event modifierFlags] &
	                             (NSEventModifierFlagCommand | NSEventModifierFlagControl |
	                              NSEventModifierFlagOption);
	return flags == NSEventModifierFlagCommand;
}

static void switch_if_captured(void)
{
	Class cls = objc_getClass("WineApplicationController");
	SEL shared = sel_registerName("sharedController");
	SEL captured = sel_registerName("areDisplaysCaptured");
	SEL command_tab = sel_registerName("handleCommandTab");
	if (cls == Nil || !class_getClassMethod(cls, shared) ||
	    !class_getInstanceMethod(cls, captured) || !class_getInstanceMethod(cls, command_tab))
		return;
	id controller = ((id (*)(id, SEL))objc_msgSend)((id)cls, shared);
	if (controller == nil || !((BOOL (*)(id, SEL))objc_msgSend)(controller, captured))
		return;
	cmdtab_log("overlay_cmdtab switch\n");
	((void (*)(id, SEL))objc_msgSend)(controller, command_tab);
}

static NSEvent *hook_next_event(id self, SEL cmd, NSEventMask mask, NSDate *date,
                                NSRunLoopMode mode, BOOL dequeue)
{
	NSEvent *event = real_next_event(self, cmd, mask, date, mode, dequeue);
	if (dequeue && event != nil && is_command_tab(event))
		dispatch_async(dispatch_get_main_queue(), ^{
			switch_if_captured();
		});
	return event;
}

__attribute__((constructor)) static void overlay_cmdtab_init(void)
{
	Method method = class_getInstanceMethod(
	    objc_getClass("NSApplication"),
	    sel_registerName("nextEventMatchingMask:untilDate:inMode:dequeue:"));
	if (method == NULL)
		return;
	real_next_event = (next_event_fn)method_getImplementation(method);
	method_setImplementation(method, (IMP)hook_next_event);
}
