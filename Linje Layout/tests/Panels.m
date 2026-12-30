// Desktop checks use isolated preferences and a private menu.
#import "../macOS/Panels.m"

@interface TestTarget : NSObject
@property NSInteger calls;
@end
@implementation TestTarget
- (void)invoke:(id)sender { self.calls++; }
@end

static int updates;
static void changed(void) { updates++; }
static NSPanel *window(NSString *name, CGFloat width, CGFloat height) {
    NSPanel *panel = [[NSPanel alloc] initWithContentRect:NSMakeRect(0, 0, width, height)
        styleMask:NSWindowStyleMaskTitled | NSWindowStyleMaskClosable | NSWindowStyleMaskResizable
        backing:NSBackingStoreBuffered defer:NO];
    panel.title = name;
    panel.floatingPanel = YES;
    panel.releasedWhenClosed = NO;
    [panel center];
    return panel;
}

static void capture(NSPanel *panel, NSString *name) {
    [panel makeKeyAndOrderFront:nil];
    [panel display];
    NSView *view = panel.contentView;
    [view layoutSubtreeIfNeeded];
    NSBitmapImageRep *bitmap = [view bitmapImageRepForCachingDisplayInRect:view.bounds];
    [view cacheDisplayInRect:view.bounds toBitmapImageRep:bitmap];
    NSBitmapImageRep *opaque = [view bitmapImageRepForCachingDisplayInRect:view.bounds];
    [NSGraphicsContext saveGraphicsState];
    NSGraphicsContext.currentContext = [NSGraphicsContext graphicsContextWithBitmapImageRep:opaque];
    [view.effectiveAppearance performAsCurrentDrawingAppearance:^{
        [NSColor.windowBackgroundColor setFill];
        NSRectFill(view.bounds);
    }];
    [bitmap drawInRect:view.bounds fromRect:NSZeroRect operation:NSCompositingOperationSourceOver fraction:1 respectFlipped:NO hints:nil];
    [NSGraphicsContext restoreGraphicsState];
    NSData *png = [opaque representationUsingType:NSBitmapImageFileTypePNG properties:@{}];
    assert([png writeToFile:[name stringByAppendingString:@".png"] atomically:YES]);
}

static NSEvent *key(NSString *key, NSEventModifierFlags flags) {
    return [NSEvent keyEventWithType:NSEventTypeKeyDown location:NSZeroPoint modifierFlags:flags
        timestamp:0 windowNumber:0 context:nil characters:key charactersIgnoringModifiers:key
        isARepeat:NO keyCode:0];
}

static NSMenu *menu(void) {
    NSMenu *bar = [[NSMenu alloc] initWithTitle:@"File"];
    for (NSArray *row in @[@[@"New", @"n"], @[@"Open…", @"o"], @[@"Save", @"s"], @[@"Open Example", @""],
        @[@"Export PDF…", @"e"], @[@"Close", @"w"], @[@"New from Template", @""], @[@"Save As…", @"S"],
        @[@"Syntax Cheat Sheet", @""], @[@"Linje Layout User Guide", @""], @[@"Typography…", @""],
        @[@"Navigator", @"3"], @[@"Document Errors", @"4"], @[@"Format Selection", @""],
        @[@"Styles & Values", @"5"], @[@"Shape…", @""]]) {
        NSMenuItem *item = [bar addItemWithTitle:row[0] action:nil keyEquivalent:row[1]];
        item.keyEquivalentModifierMask = NSEventModifierFlagCommand |
            ([row[1] isEqual:@"S"] ? NSEventModifierFlagShift : 0);
    }
    return bar;
}

int main(void) {
    @autoreleasepool {
        [NSApplication sharedApplication];
        NSString *suite = [@"Linje Layout.PanelCheck." stringByAppendingString:NSUUID.UUID.UUIDString];
        NSUserDefaults *prefs = [[NSUserDefaults alloc] initWithSuiteName:suite];
        NSPanel *settings = window(@"Keyboard Shortcuts", 1040, 780);
        FolioSettings *controller = [FolioSettings new];
        controller.defaults = prefs;
        NSMenu *bar = menu();
        [controller setup:settings menu:bar];
        [settings setContentSize:NSMakeSize(600, 460)];
        capture(settings, @"Shortcuts");
        assert(controller.bindings.count == bar.numberOfItems);
        assert([controller.bindings[11].identifier isEqual:@"File/Document Outline"]);
        assert([controller.bindings[14].identifier isEqual:@"File/Shared Values"]);
        FolioBinding *b = controller.bindings[3];
        NSButton *button = [NSButton new];
        button.tag = 3;
        [controller record:button];
        [controller recordEvent:key(@"n", NSEventModifierFlagCommand)];
        assert(!b.current.length && controller.recording == b);
        assert([controller.status.stringValue containsString:@"New"]);
        capture(settings, @"Conflict");
        [controller recordEvent:key(@"t", 0)];
        assert(!b.current.length && controller.recording == b);
        [controller recordEvent:key(@"t", NSEventModifierFlagCommand | NSEventModifierFlagOption)];
        assert(!controller.recording && [b.current isEqual:@"⌥⌘T"]);
        TestTarget *target = [TestTarget new];
        b.item.target = target;
        b.item.action = @selector(invoke:);
        assert([bar performKeyEquivalent:key(@"t", NSEventModifierFlagCommand | NSEventModifierFlagOption)]);
        assert(target.calls == 1);
        FolioSettings *next = [FolioSettings new];
        next.defaults = prefs;
        [next loadBindings:menu()];
        assert([next.bindings[3].current isEqual:@"⌥⌘T"]);
        FolioSetLanguage(true);
        NSPanel *localizedPanel = window(@"Tastatursnarveier", 1040, 780);
        NSMenu *translated = menu();
        [next setup:localizedPanel menu:translated];
        translated.title = @"Arkiv";
        next.bindings[3].item.title = @"Åpne eksempel";
        assert([next.bindings[3].identifier isEqual:@"File/Open Example"]);
        assert([next.bindings[3].current isEqual:@"⌥⌘T"]);
        assert([next.table.tableColumns.firstObject.title isEqual:@"Kommando"]);
        capture(localizedPanel, @"Snarveier");
        [localizedPanel close];
        FolioSetLanguage(false);
        [controller record:button];
        [controller recordEvent:key(@"\e", 0)];
        assert([b.current isEqual:@"⌥⌘T"]);
        [controller resetOne:button];
        assert(!b.current.length);
        assert(![bar performKeyEquivalent:key(@"t", NSEventModifierFlagCommand | NSEventModifierFlagOption)]);
        assert(target.calls == 1);
        button.tag = 0;
        [controller record:button];
        [controller recordEvent:key(@"\x7f", 0)];
        assert(!controller.bindings[0].current.length);
        // A swapped pair must survive reload, even though the first
        // saved shortcut temporarily matches the second default.
        assert([controller assign:controller.bindings[1] key:@"n" flags:NSEventModifierFlagCommand]);
        assert([controller assign:controller.bindings[0] key:@"o" flags:NSEventModifierFlagCommand]);
        [next loadBindings:menu()];
        assert([next.bindings[0].current isEqual:@"⌘O"]);
        assert([next.bindings[1].current isEqual:@"⌘N"]);
        [controller resetOne:button];
        assert([controller.bindings[0].current isEqual:@"⌘O"]);
        [controller resetAll:nil];
        assert([controller.bindings[0].current isEqual:@"⌘N"]);
        assert(![prefs objectForKey:shortcutKey]);
        [controller record:button];
        [controller recordEvent:key(@"T", NSEventModifierFlagCommand | NSEventModifierFlagShift)];
        assert([controller.bindings[0].current isEqual:@"⇧⌘T"]);
        [controller resetAll:nil];
        controller.search.stringValue = @"navigator";
        [controller controlTextDidChange:[NSNotification notificationWithName:NSControlTextDidChangeNotification object:controller.search]];
        assert(controller.filtered.count == 1);
        controller.search.stringValue = @"Test with no results";
        [controller controlTextDidChange:[NSNotification notificationWithName:NSControlTextDidChangeNotification object:controller.search]];
        assert(!controller.filtered.count);
        [settings close];

        NSPanel *panel = window(@"Typography", 760, 560);
        FolioSetupType(panel, @"Box  ·  Line 39", @[@"13", @"30", @"", @"", @"", @"", @"", @"Avenir Next", @"Baskerville"],
            @[@"11", @"auto", @"auto", @"auto", @"auto", @"auto", @"auto", @"Helvetica Neue", @"auto"],
            @[@"Avenir Next", @"Baskerville", @"Georgia"], changed);
        NSArray *sizes = @[@"13 pt", @"30 pt", @"18.32 pt", @"14.18 pt", @"13 pt", @"13 pt", @"13 pt", @"AvenirNext-Regular", @"Baskerville-SemiBold"];
        FolioTypeStatus(panel, sizes, @"", false, false);
        capture(panel, @"Typography");
        FolioTypography *type = (FolioTypography *)panel.contentViewController;
        for (NSValue *value in @[[NSValue valueWithSize:NSMakeSize(760, 560)],
                                 [NSValue valueWithSize:NSMakeSize(440, 540)]]) {
            [panel setContentSize:value.sizeValue];
            [panel.contentView layoutSubtreeIfNeeded];
            NSRect buttonFrame = [type.apply convertRect:type.apply.bounds toView:panel.contentView];
            assert(NSContainsRect(NSInsetRect(panel.contentView.bounds, 6, 6), buttonFrame));
            NSRect fieldFrame = [type.fields[0] convertRect:type.fields[0].bounds toView:panel.contentView];
            NSString *problem = @"Use a number between 5 and 120 points. Clear this field to inherit the default body size.";
            [type controlTextDidChange:[NSNotification notificationWithName:NSControlTextDidChangeNotification object:type.fields[0]]];
            NSMutableArray *invalid = [sizes mutableCopy];
            invalid[0] = @"—";
            invalid[7] = @"";
            FolioTypeStatus(panel, invalid, problem, false, true);
            assert(!type.apply.enabled && ![type.message.stringValue isEqual:problem]);
            [type controlTextDidEndEditing:[NSNotification notificationWithName:NSControlTextDidEndEditingNotification object:type.fields[0]]];
            [panel.contentView layoutSubtreeIfNeeded];
            assert([type.message.stringValue isEqual:problem]);
            assert(NSEqualRects(buttonFrame, [type.apply convertRect:type.apply.bounds toView:panel.contentView]));
            assert(NSEqualRects(fieldFrame, [type.fields[0] convertRect:type.fields[0].bounds toView:panel.contentView]));
            FolioTypeStatus(panel, sizes, @"", false, false);
        }
        NSComboBox *body = (NSComboBox *)type.fields[7];
        assert(body.completes && body.numberOfItems == 3);
        assert([type.sizes[7].font.fontName isEqual:@"AvenirNext-Regular"]);
        assert([FolioTypeValue(panel, 8) isEqual:@"Baskerville"]);
        [body selectItemWithObjectValue:@"Georgia"];
        assert([FolioTypeValue(panel, 7) isEqual:@"Georgia"]);
        button.tag = 1;
        [type automatic:button];
        assert([FolioTypeValue(panel, 1) isEqual:@"auto"]);
        [type accept:nil];
        assert(FolioTypeApply(panel) && !FolioTypeApply(panel));
        [type cancel:nil];
        assert(!panel.visible && FolioTypeClosed(panel));
        [prefs removePersistentDomainForName:suite];
        puts("AppKit shortcut recording, preferences and typography passed.");
    }
    return 0;
}
