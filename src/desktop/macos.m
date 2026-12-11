#import <AppKit/AppKit.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

static CGFloat desktop_top(void) {
    return NSMaxY(NSScreen.screens.firstObject.frame);
}

static CGFloat window_scale(NSScreen *screen) {
    return screen ? screen.backingScaleFactor : 1;
}

void snazz_cursor(int32_t *x, int32_t *y) {
    @autoreleasepool {
        NSPoint p = NSEvent.mouseLocation;
        for (NSScreen *screen in NSScreen.screens) {
            if (NSPointInRect(p, screen.frame)) {
                CGFloat scale = window_scale(screen);
                *x = lround(p.x * scale);
                *y = lround((desktop_top() - p.y) * scale);
                return;
            }
        }
    }
}

void snazz_work_area(int32_t x, int32_t y, int32_t *rect) {
    @autoreleasepool {
        NSScreen *nearest = NSScreen.screens.firstObject;
        CGFloat distance = INFINITY;
        CGFloat top = desktop_top();
        for (NSScreen *screen in NSScreen.screens) {
            CGFloat scale = window_scale(screen);
            NSRect f = screen.frame;
            CGFloat px = x / scale;
            CGFloat py = top - y / scale;
            CGFloat dx = fmax(0, fmax(NSMinX(f) - px, px - NSMaxX(f)));
            CGFloat dy = fmax(0, fmax(NSMinY(f) - py, py - NSMaxY(f)));
            if (dx * dx + dy * dy < distance) {
                distance = dx * dx + dy * dy;
                nearest = screen;
            }
        }
        if (nearest) {
            NSRect f = nearest.visibleFrame;
            CGFloat scale = window_scale(nearest);
            rect[0] = lround(f.origin.x * scale);
            rect[1] = lround((top - NSMaxY(f)) * scale);
            rect[2] = lround(f.size.width * scale);
            rect[3] = lround(f.size.height * scale);
        }
    }
}

char *snazz_clipboard(void) {
    @autoreleasepool {
        const char *text = [NSPasteboard.generalPasteboard stringForType:NSPasteboardTypeString].UTF8String;
        return text ? strdup(text) : NULL;
    }
}

void snazz_clipboard_free(char *text) {
    free(text);
}

@interface SnazzMenuTarget : NSObject
@property uint32_t selected;
- (void)choose:(NSMenuItem *)item;
@end

@implementation SnazzMenuTarget
- (void)choose:(NSMenuItem *)item {
    self.selected = (uint32_t)item.tag;
}
@end

void *snazz_menu_new(void) {
    NSMenu *menu = [[NSMenu alloc] initWithTitle:@""];
    menu.autoenablesItems = NO;
    return (__bridge_retained void *)menu;
}

void snazz_menu_free(void *menu) {
    (void)CFBridgingRelease(menu);
}

void snazz_menu_append(void *ptr, const char *label, uint32_t id, int32_t check, void *sub) {
    NSMenu *menu = (__bridge NSMenu *)ptr;
    if (!label) {
        [menu addItem:NSMenuItem.separatorItem];
        return;
    }
    NSString *title = [NSString stringWithUTF8String:label];
    NSMenuItem *item = [[NSMenuItem alloc] initWithTitle:title action:NULL keyEquivalent:@""];
    item.tag = id;
    if (check >= 0) item.state = check ? NSControlStateValueOn : NSControlStateValueOff;
    if (sub) item.submenu = (__bridge NSMenu *)sub;
    [menu addItem:item];
}

static void connect_items(NSMenu *menu, SnazzMenuTarget *target) {
    for (NSMenuItem *item in menu.itemArray) {
        if (item.submenu) {
            connect_items(item.submenu, target);
        } else if (item.tag) {
            item.target = target;
            item.action = @selector(choose:);
        }
    }
}

uint32_t snazz_menu_show(void *ptr) {
    @autoreleasepool {
        NSMenu *menu = (__bridge NSMenu *)ptr;
        SnazzMenuTarget *target = [SnazzMenuTarget new];
        connect_items(menu, target);
        [menu popUpMenuPositioningItem:nil atLocation:NSEvent.mouseLocation inView:nil];
        return target.selected;
    }
}
