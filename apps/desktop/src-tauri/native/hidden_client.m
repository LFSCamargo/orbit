// Loaded by Orbit (DYLD_INSERT_LIBRARIES) into every Steam client Orbit
// starts: the Wine processes of the Windows Steam client that signs a game in,
// and Steam for Mac (`steam_osx`) when it downloads a macOS build. Wine's Mac driver turns a process
// into a regular app (Dock icon, app menu, Cmd-Tab entry) the first time one of
// its windows is ordered in, and asks every other Wine app, the game included,
// to yield focus to it. Steam only has to run, never to be seen, so:
//
// - Steam's own processes (named by Wine after their Windows executable) never
//   become regular apps and never activate themselves.
// - Steam notification windows stay off screen.
// - Status items (Wine's tray icons in the menu bar) stay hidden in every
//   process that loads this library; explorer.exe hosts Steam's tray icon.
//
// - Steam for Mac is a regular app in its Info.plist, so it is switched to an
//   accessory app (no Dock icon, no Cmd-Tab entry, no menu bar) as it
//   launches, and TransformProcessType cannot bring it back.
//
// The game is never started with this library, so it behaves as before.

#import <AppKit/AppKit.h>
#import <objc/runtime.h>
#include <mach-o/dyld.h>
#include <stdatomic.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>

static const char *const kHiddenExecutables[] = {
    "steam.exe",
    "steamwebhelper.exe",
    "steamwebhelper-orbit-original.exe",
    "steamservice.exe",
    "steamerrorreporter.exe",
    "steamerrorreporter64.exe",
    "steamsysinfo.exe",
    "gameoverlayui.exe",
    "gameoverlayui64.exe",
    "orbit-steam-agent.exe",
    "SteamSetup.exe",
    "steam_osx",
    "steamwebhelper",
    NULL,
};

// Steam for Mac's main process. Its Chromium helpers ("Steam Helper",
// "Steam Helper (GPU)", ...) are already UI elements.
static const char *const kMacClient = "steam_osx";
static const char *const kMacHelperPrefix = "Steam Helper";

// Wine sets the program name to the Windows executable while the process
// starts, before it creates any window. O(n) over a short fixed list.
static BOOL orbit_is_hidden_process(void)
{
    const char *name = getprogname();
    if (!name) return NO;
    for (int i = 0; kHiddenExecutables[i]; i++)
    {
        if (strcasecmp(name, kHiddenExecutables[i]) == 0) return YES;
    }
    return strncmp(name, kMacHelperPrefix, strlen(kMacHelperPrefix)) == 0;
}

static BOOL orbit_is_mac_client(void)
{
    const char *name = getprogname();
    return name && strcmp(name, kMacClient) == 0;
}

static IMP orbit_replace(Class cls, SEL selector, id block)
{
    Method method = cls ? class_getInstanceMethod(cls, selector) : NULL;
    if (!method) return NULL;
    return method_setImplementation(method, imp_implementationWithBlock(block));
}

// Steam uses this internal title namespace for controller, friends, and
// other notification popups. Match it only in Orbit's hidden Steam processes.
static BOOL orbit_is_steam_toast(NSString *title)
{
    return orbit_is_hidden_process() && [title hasPrefix:@"notificationtoasts_"];
}

static void orbit_hook_toast_windows(void)
{
    Class windowClass = objc_getClass("NSWindow");
    static IMP order_window, order_front, order_regardless, make_key_and_order, set_title;

    order_window = orbit_replace(windowClass, @selector(orderWindow:relativeTo:),
        ^(NSWindow *window, NSWindowOrderingMode mode, NSInteger number) {
            if (mode != NSWindowOut && orbit_is_steam_toast(window.title)) return;
            ((void (*)(id, SEL, NSWindowOrderingMode, NSInteger))order_window)(
                window, @selector(orderWindow:relativeTo:), mode, number);
        });
    order_front = orbit_replace(windowClass, @selector(orderFront:),
        ^(NSWindow *window, id sender) {
            if (orbit_is_steam_toast(window.title)) return;
            ((void (*)(id, SEL, id))order_front)(window, @selector(orderFront:), sender);
        });
    order_regardless = orbit_replace(windowClass, @selector(orderFrontRegardless),
        ^(NSWindow *window) {
            if (orbit_is_steam_toast(window.title)) return;
            ((void (*)(id, SEL))order_regardless)(window, @selector(orderFrontRegardless));
        });
    make_key_and_order = orbit_replace(windowClass, @selector(makeKeyAndOrderFront:),
        ^(NSWindow *window, id sender) {
            if (orbit_is_steam_toast(window.title)) return;
            ((void (*)(id, SEL, id))make_key_and_order)(
                window, @selector(makeKeyAndOrderFront:), sender);
        });
    set_title = orbit_replace(windowClass, @selector(setTitle:),
        ^(NSWindow *window, NSString *title) {
            ((void (*)(id, SEL, NSString *))set_title)(window, @selector(setTitle:), title);
            // A window can be ordered in before Wine passes its final title.
            if (orbit_is_steam_toast(title) && window.isVisible) [window orderOut:nil];
        });
}

static IMP original_transform;
static IMP original_try_activate;
static IMP original_set_policy;
static IMP original_activate_ignoring;
static IMP original_activate;
static IMP original_status_item;
static atomic_bool wine_hooked;

// Wine's controller lives in winemac.so, loaded after this library, so its
// methods are replaced as soon as the class exists.
static void orbit_hook_wine_controller(void)
{
    if (atomic_load(&wine_hooked)) return;
    Class controller = objc_getClass("WineApplicationController");
    if (!controller) return;
    if (atomic_exchange(&wine_hooked, true)) return;

    original_transform = orbit_replace(controller, sel_registerName("transformProcessToForeground:"),
        ^(id self, BOOL activate) {
            if (orbit_is_hidden_process()) return;
            ((void (*)(id, SEL, BOOL))original_transform)(self, sel_registerName("transformProcessToForeground:"), activate);
        });
    original_try_activate = orbit_replace(controller, sel_registerName("tryToActivateIgnoringOtherApps:"),
        ^(id self, BOOL ignore) {
            // Activating would also ask the game to give up focus.
            if (orbit_is_hidden_process()) return;
            ((void (*)(id, SEL, BOOL))original_try_activate)(self, sel_registerName("tryToActivateIgnoringOtherApps:"), ignore);
        });
}

// Steam for Mac starts as a regular app (its Info.plist has no LSUIElement);
// as soon as AppKit has launched it, it becomes an accessory app.
static void orbit_force_accessory(void)
{
    NSApplication *app = [NSApplication sharedApplication];
    if (!app || !original_set_policy) return;
    ((BOOL (*)(id, SEL, NSApplicationActivationPolicy))original_set_policy)(
        app, @selector(setActivationPolicy:), NSApplicationActivationPolicyAccessory);
}

// Carbon's way to become a foreground app; Steam's client must not use it.
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
static OSStatus orbit_transform_process_type(const ProcessSerialNumber *psn,
                                             ProcessApplicationTransformState state)
{
    if (state == kProcessTransformToForegroundApplication && orbit_is_hidden_process()) return noErr;
    return TransformProcessType(psn, state);
}

__attribute__((used)) static const struct
{
    const void *replacement;
    const void *replacee;
} orbit_interposers[] __attribute__((section("__DATA,__interpose"))) = {
    {(const void *)orbit_transform_process_type, (const void *)TransformProcessType},
};
#pragma clang diagnostic pop

static void orbit_image_added(const struct mach_header *header, intptr_t slide)
{
    (void)header;
    (void)slide;
    orbit_hook_wine_controller();
}

__attribute__((constructor)) static void orbit_hidden_client_init(void)
{
    @autoreleasepool
    {
        Class application = objc_getClass("NSApplication");

        // Safety net for any other path that asks for a regular app.
        original_set_policy = orbit_replace(application, @selector(setActivationPolicy:),
            ^BOOL(id self, NSApplicationActivationPolicy policy) {
                orbit_hook_wine_controller();
                if (policy == NSApplicationActivationPolicyRegular && orbit_is_hidden_process())
                    policy = NSApplicationActivationPolicyAccessory;
                return ((BOOL (*)(id, SEL, NSApplicationActivationPolicy))original_set_policy)(
                    self, @selector(setActivationPolicy:), policy);
            });
        original_activate_ignoring = orbit_replace(application, @selector(activateIgnoringOtherApps:),
            ^(id self, BOOL ignore) {
                if (orbit_is_hidden_process()) return;
                ((void (*)(id, SEL, BOOL))original_activate_ignoring)(self, @selector(activateIgnoringOtherApps:), ignore);
            });
        original_activate = orbit_replace(application, sel_registerName("activate"),
            ^(id self) {
                if (orbit_is_hidden_process()) return;
                ((void (*)(id, SEL))original_activate)(self, sel_registerName("activate"));
            });
        original_status_item = orbit_replace(objc_getClass("NSStatusBar"), @selector(statusItemWithLength:),
            ^NSStatusItem *(id self, CGFloat length) {
                NSStatusItem *item = ((NSStatusItem * (*)(id, SEL, CGFloat))original_status_item)(
                    self, @selector(statusItemWithLength:), length);
                if ([item respondsToSelector:@selector(setVisible:)]) item.visible = NO;
                return item;
            });

        orbit_hook_toast_windows();
        _dyld_register_func_for_add_image(orbit_image_added);

        if (orbit_is_mac_client())
        {
            NSNotificationCenter *center = [NSNotificationCenter defaultCenter];
            for (NSNotificationName name in @[ NSApplicationWillFinishLaunchingNotification,
                                               NSApplicationDidFinishLaunchingNotification ])
            {
                [center addObserverForName:name
                                    object:nil
                                     queue:nil
                                usingBlock:^(NSNotification *note) {
                                    orbit_force_accessory();
                                    // Steam re-launches itself while it starts, so the library stays
                                    // in the environment until AppKit has launched the final client.
                                    // After that, games Steam starts must not inherit it.
                                    if ([note.name isEqualToString:NSApplicationDidFinishLaunchingNotification])
                                        unsetenv("DYLD_INSERT_LIBRARIES");
                                }];
            }
        }
    }
}
