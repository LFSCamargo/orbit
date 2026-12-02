// Exercise the real hooks without opening windows or starting Steam.
#import <AppKit/AppKit.h>
#import <objc/runtime.h>
#include <assert.h>
#include <dlfcn.h>
#include <stdlib.h>

@interface WindowProbe : NSObject
@property(copy) NSString *title;
@property BOOL visible;
@property NSUInteger orders;
@end

@implementation WindowProbe
- (BOOL)isVisible { return self.visible; }
- (void)orderOut:(id)sender { self.visible = NO; }
@end

static void count_order(WindowProbe *window, SEL selector, NSWindowOrderingMode mode, NSInteger number)
{
    window.orders++;
}

static void count_order_front(WindowProbe *window, SEL selector, id sender)
{
    window.orders++;
}

static void count_order_regardless(WindowProbe *window, SEL selector)
{
    window.orders++;
}

static void set_title(WindowProbe *window, SEL selector, NSString *title)
{
    window.title = title;
}

int main(int argc, const char *argv[])
{
    @autoreleasepool
    {
        assert(argc == 2);
        Class cls = [NSWindow class];
        SEL order = @selector(orderWindow:relativeTo:);
        SEL front = @selector(orderFront:);
        SEL regardless = @selector(orderFrontRegardless);
        SEL make_key = @selector(makeKeyAndOrderFront:);
        SEL title = @selector(setTitle:);
        method_setImplementation(class_getInstanceMethod(cls, order), (IMP)count_order);
        method_setImplementation(class_getInstanceMethod(cls, front), (IMP)count_order_front);
        method_setImplementation(class_getInstanceMethod(cls, regardless), (IMP)count_order_regardless);
        method_setImplementation(class_getInstanceMethod(cls, make_key), (IMP)count_order_front);
        method_setImplementation(class_getInstanceMethod(cls, title), (IMP)set_title);
        assert(dlopen(argv[1], RTLD_NOW | RTLD_LOCAL));

        void (*order_window)(id, SEL, NSWindowOrderingMode, NSInteger) =
            (void *)class_getMethodImplementation(cls, order);
        void (*order_front)(id, SEL, id) = (void *)class_getMethodImplementation(cls, front);
        void (*order_regardless)(id, SEL) = (void *)class_getMethodImplementation(cls, regardless);
        void (*make_key_and_order)(id, SEL, id) = (void *)class_getMethodImplementation(cls, make_key);
        void (*rename_window)(id, SEL, NSString *) = (void *)class_getMethodImplementation(cls, title);
        WindowProbe *window = [WindowProbe new];

        setprogname("steamwebhelper.exe");
        window.title = @"notificationtoasts_123_desktop";
        order_window(window, order, NSWindowAbove, 0);
        order_front(window, front, nil);
        order_regardless(window, regardless);
        make_key_and_order(window, make_key, nil);
        assert(window.orders == 0);
        order_window(window, order, NSWindowOut, 0);
        assert(window.orders == 1);

        window.title = @"Steam Sign In";
        order_front(window, front, nil);
        assert(window.orders == 2);

        window.visible = YES;
        rename_window(window, title, @"notificationtoasts_uid730-9");
        assert(!window.visible);

        setprogname("game.exe");
        window.visible = YES;
        rename_window(window, title, @"notificationtoasts_123_desktop");
        order_regardless(window, regardless);
        assert(window.visible && window.orders == 3);
        return 0;
    }
}
