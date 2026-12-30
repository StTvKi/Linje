// AppKit owns the controls. Rust owns the source, layout and undo history.
#import <Cocoa/Cocoa.h>

typedef void (*Notify)(void);

static bool useBokmal;
void FolioSetLanguage(bool bokmal) { useBokmal = bokmal; }
static NSString *localized(NSString *english, NSString *bokmal) {
    return useBokmal ? bokmal : english;
}

static NSTextField *label(NSString *text) {
    return [NSTextField labelWithString:text];
}

static NSTextField *note(NSString *text) {
    NSTextField *field = [NSTextField wrappingLabelWithString:text];
    field.font = [NSFont systemFontOfSize:NSFont.smallSystemFontSize];
    field.textColor = NSColor.secondaryLabelColor;
    return field;
}

static NSTextField *statusLabel(void) {
    NSTextField *field = label(@"");
    field.font = [NSFont systemFontOfSize:NSFont.smallSystemFontSize];
    field.lineBreakMode = NSLineBreakByTruncatingTail;
    [field setContentHuggingPriority:1 forOrientation:NSLayoutConstraintOrientationHorizontal];
    [field setContentCompressionResistancePriority:500 forOrientation:NSLayoutConstraintOrientationHorizontal];
    return field;
}

static void inset(NSView *parent, NSView *view, CGFloat margin) {
    view.translatesAutoresizingMaskIntoConstraints = NO;
    [parent addSubview:view];
    [NSLayoutConstraint activateConstraints:@[
        [view.leadingAnchor constraintEqualToAnchor:parent.leadingAnchor constant:margin],
        [view.trailingAnchor constraintEqualToAnchor:parent.trailingAnchor constant:-margin],
        [view.topAnchor constraintEqualToAnchor:parent.topAnchor constant:margin],
        [view.bottomAnchor constraintEqualToAnchor:parent.bottomAnchor constant:-margin],
    ]];
}

static NSStackView *stack(NSArray<NSView *> *views, BOOL vertical) {
    NSStackView *s = [NSStackView stackViewWithViews:views];
    s.orientation = vertical ? NSUserInterfaceLayoutOrientationVertical : NSUserInterfaceLayoutOrientationHorizontal;
    s.alignment = vertical ? NSLayoutAttributeLeading : NSLayoutAttributeCenterY;
    s.spacing = vertical ? 14 : 8;
    if (vertical) {
        for (NSView *child in views) {
            [child.widthAnchor constraintEqualToAnchor:s.widthAnchor].active = YES;
        }
    }
    return s;
}

static NSView *spacer(void) {
    NSView *view = [NSView new];
    [view setContentHuggingPriority:1 forOrientation:NSLayoutConstraintOrientationHorizontal];
    [view setContentHuggingPriority:1 forOrientation:NSLayoutConstraintOrientationVertical];
    return view;
}

// Capture defaults from the very menu items AppKit will dispatch. Include
// commands without a key and submenus such as New from Template.
static NSString *const shortcutKey = @"FolioKeyboardShortcuts";
static const NSEventModifierFlags modifiers = NSEventModifierFlagCommand |
    NSEventModifierFlagControl | NSEventModifierFlagOption | NSEventModifierFlagShift;

static NSString *shortcut(NSString *key, NSEventModifierFlags flags) {
    if (!key.length) return @"";
    NSMutableString *text = [NSMutableString string];
    if (flags & NSEventModifierFlagControl) [text appendString:@"⌃"];
    if (flags & NSEventModifierFlagOption) [text appendString:@"⌥"];
    if (flags & NSEventModifierFlagShift) [text appendString:@"⇧"];
    if (flags & NSEventModifierFlagCommand) [text appendString:@"⌘"];
    unichar c = [key characterAtIndex:0];
    if (c >= NSF1FunctionKey && c <= NSF20FunctionKey) {
        [text appendFormat:@"F%d", c - NSF1FunctionKey + 1];
    } else {
        [text appendString:key.uppercaseString];
    }
    return text;
}

@interface FolioBinding : NSObject
@property NSMenuItem *item;
@property NSString *identifier;
@property NSString *key;
@property NSEventModifierFlags flags;
@end

@implementation FolioBinding
- (NSString *)original { return shortcut(self.key, self.flags); }
- (NSString *)current { return shortcut(self.item.keyEquivalent, self.item.keyEquivalentModifierMask); }
- (void)setKey:(NSString *)key modifiers:(NSEventModifierFlags)flags {
    self.item.keyEquivalent = key;
    self.item.keyEquivalentModifierMask = flags;
}
- (void)reset { [self setKey:self.key modifiers:self.flags]; }
@end

static void collect(NSMenu *menu, NSMutableArray<FolioBinding *> *list) {
    for (NSMenuItem *item in menu.itemArray) {
        if (item.submenu) {
            collect(item.submenu, list);
        } else if (!item.separatorItem && item.title.length) {
            FolioBinding *binding = [FolioBinding new];
            // Preferences use the original English command names, before localization.
            NSDictionary *savedNames = @{@"Close Window": @"Close",
                                         @"Navigator": @"Document Outline",
                                         @"Styles & Values": @"Shared Values"};
            NSString *title = savedNames[item.title] ?: item.title;
            binding.identifier = [NSString stringWithFormat:@"%@/%@", menu.title, title];
            binding.item = item;
            binding.key = item.keyEquivalent;
            binding.flags = item.keyEquivalentModifierMask & modifiers;
            [list addObject:binding];
        }
    }
}

static BOOL validKey(NSString *key, NSEventModifierFlags flags) {
    if (key.length != 1 || (flags & ~modifiers)) return NO;
    unichar c = [key characterAtIndex:0];
    if (c >= NSF1FunctionKey && c <= NSF20FunctionKey) return YES;
    return (flags & ~NSEventModifierFlagShift) && c > 32 && c != 127 &&
        c < 0xD800 && key.uppercaseString.length == 1;
}

@interface FolioSettings : NSViewController <NSTableViewDataSource, NSTableViewDelegate, NSWindowDelegate, NSSearchFieldDelegate>
@property NSUserDefaults *defaults;
@property NSArray<FolioBinding *> *bindings, *filtered;
@property FolioBinding *recording;
@property id monitor;
@property NSTableView *table;
@property NSSearchField *search;
@property NSTextField *status;
@property NSButton *restore;
@end

@implementation FolioSettings

- (void)loadBindings:(NSMenu *)bar {
    NSMutableArray *list = [NSMutableArray array];
    collect(bar, list);
    self.bindings = self.filtered = list;
    NSDictionary *overrides = [self.defaults dictionaryForKey:shortcutKey];
    NSMutableSet *seen = [NSMutableSet set];
    // Apply the saved set together so two exchanged keys reload correctly.
    for (FolioBinding *b in list) {
        id value = overrides[b.identifier];
        if ([value isKindOfClass:NSArray.class] && [value count] == 2 &&
            [value[0] isKindOfClass:NSString.class] && [value[1] isKindOfClass:NSNumber.class]) {
            NSUInteger flags = [value[1] unsignedIntegerValue];
            if (![value[0] length] || validKey(value[0], flags)) {
                [b setKey:value[0] modifiers:flags];
            }
        }
        if (!b.current.length) continue;
        if ([seen containsObject:b.current]) {
            for (FolioBinding *entry in list) [entry reset];
            return;
        }
        [seen addObject:b.current];
    }
}

- (void)saveBindings {
    NSMutableDictionary *changes = [NSMutableDictionary dictionary];
    for (FolioBinding *b in self.bindings) {
        if (![b.original isEqual:b.current]) {
            changes[b.identifier] = @[b.item.keyEquivalent, @(b.item.keyEquivalentModifierMask & modifiers)];
        }
    }
    if (changes.count) [self.defaults setObject:changes forKey:shortcutKey];
    else [self.defaults removeObjectForKey:shortcutKey];
    self.restore.enabled = changes.count > 0;
}

- (void)stopRecording {
    if (self.monitor) [NSEvent removeMonitor:self.monitor];
    self.monitor = nil;
    self.recording = nil;
    self.status.textColor = NSColor.secondaryLabelColor;
    self.status.stringValue = localized(@"Click a shortcut to change it. Delete clears it. Escape cancels.", @"Klikk på en snarvei for å endre den. Delete fjerner den. Esc avbryter.");
    self.status.toolTip = self.status.stringValue;
    [self.table reloadData];
}

- (void)warning:(NSString *)message {
    self.status.textColor = NSColor.systemRedColor;
    self.status.stringValue = message;
    self.status.toolTip = message;
}

- (BOOL)assign:(FolioBinding *)binding key:(NSString *)key flags:(NSEventModifierFlags)flags {
    NSString *next = shortcut(key, flags);
    for (FolioBinding *other in self.bindings) {
        if (other != binding && next.length && [other.current isEqual:next]) {
            [self warning:[NSString stringWithFormat:localized(@"%@ is assigned to %@. Choose another shortcut.", @"%@ brukes av %@. Velg en annen snarvei."), next, other.item.title]];
            return NO;
        }
    }
    [binding setKey:key modifiers:flags];
    [self saveBindings];
    [self stopRecording];
    return YES;
}

- (void)recordEvent:(NSEvent *)event {
    if (event.isARepeat) return;
    NSString *key = event.charactersIgnoringModifiers;
    if ([key isEqual:@"\e"]) { [self stopRecording]; return; }
    if ([key isEqual:@"\x7f"] || [key isEqual:@"\uf728"]) {
        [self assign:self.recording key:@"" flags:0];
        return;
    }
    NSEventModifierFlags flags = event.modifierFlags & modifiers;
    if (!validKey(key, flags)) {
        [self warning:localized(@"Use Command, Control or Option with a character, or press a function key.", @"Bruk Kommando, Kontroll eller Tilvalg med et tegn, eller trykk på en funksjonstast.")];
        return;
    }
    key = flags & NSEventModifierFlagShift ? key.uppercaseString : key.lowercaseString;
    [self assign:self.recording key:key flags:flags];
}

- (void)record:(NSButton *)button {
    FolioBinding *binding = self.filtered[button.tag];
    BOOL cancel = self.recording == binding;
    [self stopRecording];
    if (cancel) return;
    self.recording = binding;
    [self.view.window makeFirstResponder:self.table];
    self.status.stringValue = localized(@"Press the new shortcut. Delete clears it. Escape cancels.", @"Trykk på den nye snarveien. Delete fjerner den. Esc avbryter.");
    self.status.toolTip = self.status.stringValue;
    [self.table reloadData];
    // A local monitor receives events only in this app. It runs before
    // menu dispatch so a conflicting key cannot quit or modify a document.
    __weak FolioSettings *weakSelf = self;
    self.monitor = [NSEvent addLocalMonitorForEventsMatchingMask:NSEventMaskKeyDown handler:^NSEvent *(NSEvent *event) {
        FolioSettings *owner = weakSelf;
        if (!owner.recording || !owner.view.window.keyWindow) return event;
        if (owner.search.currentEditor) {
            [owner stopRecording];
            return event;
        }
        [owner recordEvent:event];
        return nil;
    }];
}

- (void)windowDidResignKey:(NSNotification *)notification { [self stopRecording]; }
- (void)windowWillClose:(NSNotification *)notification { [self stopRecording]; }

- (void)resetOne:(NSButton *)sender {
    FolioBinding *b = self.filtered[sender.tag];
    [self stopRecording];
    [self assign:b key:b.key flags:b.flags];
}

- (void)resetAll:(id)sender {
    for (FolioBinding *b in self.bindings) [b reset];
    [self saveBindings];
    [self stopRecording];
}

- (NSInteger)numberOfRowsInTableView:(NSTableView *)table { return self.filtered.count; }

- (NSView *)tableView:(NSTableView *)table viewForTableColumn:(NSTableColumn *)column row:(NSInteger)index {
    FolioBinding *b = self.filtered[index];
    NSString *name = column.identifier;
    if ([name isEqual:@"Command"] || [name isEqual:@"Menu"] || [name isEqual:@"Default"]) {
        NSString *value = [name isEqual:@"Command"] ? b.item.title :
            [name isEqual:@"Menu"] ? b.item.menu.title : (b.original.length ? b.original : @"—");
        NSTextField *field = label(value);
        if ([name isEqual:@"Menu"]) field.textColor = NSColor.secondaryLabelColor;
        field.lineBreakMode = NSLineBreakByTruncatingTail;
        NSTableCellView *cell = [NSTableCellView new];
        cell.toolTip = value;
        cell.textField = field;
        field.translatesAutoresizingMaskIntoConstraints = NO;
        [cell addSubview:field];
        [NSLayoutConstraint activateConstraints:@[
            [field.leadingAnchor constraintEqualToAnchor:cell.leadingAnchor],
            [field.trailingAnchor constraintEqualToAnchor:cell.trailingAnchor],
            [field.centerYAnchor constraintEqualToAnchor:cell.centerYAnchor],
        ]];
        return cell;
    }
    BOOL reset = [name isEqual:@"Reset"];
    NSString *title = reset ? localized(@"Reset", @"Nullstill") : (self.recording == b ? localized(@"Press keys…", @"Trykk taster…") : (b.current.length ? b.current : localized(@"Set…", @"Angi…")));
    NSButton *button = [NSButton buttonWithTitle:title target:self action:reset ? @selector(resetOne:) : @selector(record:)];
    button.tag = index;
    button.enabled = !reset || ![b.original isEqual:b.current];
    button.bezelStyle = NSBezelStyleRounded;
    button.controlSize = NSControlSizeSmall;
    button.toolTip = [NSString stringWithFormat:@"%@ %@", reset ? localized(@"Restore", @"Gjenopprett") : localized(@"Change", @"Endre"), b.item.title];
    [button setAccessibilityLabel:button.toolTip];
    return button;
}

- (void)controlTextDidBeginEditing:(NSNotification *)notification { [self stopRecording]; }
- (void)controlTextDidChange:(NSNotification *)notification {
    NSString *query = self.search.stringValue;
    self.filtered = [self.bindings filteredArrayUsingPredicate:[NSPredicate predicateWithBlock:^BOOL(FolioBinding *b, NSDictionary *vars) {
        return !query.length || [b.item.title localizedCaseInsensitiveContainsString:query] ||
            [b.item.menu.title localizedCaseInsensitiveContainsString:query];
    }]];
    [self.table reloadData];
    if (self.filtered.count) [self.table scrollRowToVisible:0];
}

- (NSView *)shortcuts {
    self.search = [NSSearchField new];
    self.search.placeholderString = localized(@"Search commands or menus", @"Søk i kommandoer eller menyer");
    self.search.delegate = self;
    self.table = [NSTableView new];
    self.table.rowHeight = 31;
    self.table.usesAlternatingRowBackgroundColors = YES;
    self.table.selectionHighlightStyle = NSTableViewSelectionHighlightStyleNone;
    self.table.columnAutoresizingStyle = NSTableViewFirstColumnOnlyAutoresizingStyle;
    for (NSString *name in @[@"Command", @"Menu", @"Default", @"Shortcut", @"Reset"]) {
        NSTableColumn *column = [[NSTableColumn alloc] initWithIdentifier:name];
        NSDictionary *titles = @{@"Command": @"Kommando", @"Menu": @"Meny", @"Default": @"Standard", @"Shortcut": @"Snarvei"};
        column.title = [name isEqual:@"Reset"] ? @"" : localized(name, titles[name]);
        column.width = [name isEqual:@"Command"] ? 196 : [name isEqual:@"Shortcut"] ? 116 : [name isEqual:@"Reset"] ? 64 : 85;
        column.minWidth = [name isEqual:@"Command"] ? 140 : column.width;
        column.resizingMask = [name isEqual:@"Command"] ? NSTableColumnAutoresizingMask : NSTableColumnNoResizing;
        [self.table addTableColumn:column];
    }
    self.table.delegate = self;
    self.table.dataSource = self;
    NSScrollView *scroll = [NSScrollView new];
    scroll.hasVerticalScroller = YES;
    scroll.borderType = NSBezelBorder;
    scroll.documentView = self.table;
    self.status = statusLabel();
    self.restore = [NSButton buttonWithTitle:localized(@"Restore All Defaults", @"Gjenopprett standardvalg") target:self action:@selector(resetAll:)];
    self.restore.enabled = [self.defaults dictionaryForKey:shortcutKey].count > 0;
    [self stopRecording];
    NSStackView *footer = stack(@[self.status, self.restore], NO);
    [self.restore.trailingAnchor constraintEqualToAnchor:footer.trailingAnchor].active = YES;
    return stack(@[self.search, scroll, footer], YES);
}

- (void)setup:(NSPanel *)panel menu:(NSMenu *)bar {
    [self loadBindings:bar];
    self.view = [[NSView alloc] initWithFrame:panel.contentView.bounds];
    inset(self.view, [self shortcuts], 20);
    panel.contentViewController = self;
    panel.delegate = self;
}
@end

void FolioSetupSettings(NSPanel *panel, NSMenu *bar) {
    FolioSettings *settings = [FolioSettings new];
    settings.defaults = NSUserDefaults.standardUserDefaults;
    [settings setup:panel menu:bar];
}

void FolioAppearance(NSInteger theme) {
    NSApp.appearance = theme == 0 ? nil : [NSAppearance appearanceNamed:theme == 1 ? NSAppearanceNameAqua : NSAppearanceNameDarkAqua];
}

// Only tagged Linje Layout commands supply editor hints. Use words for modifier
// keys because the source editor's text font lacks some AppKit symbols.
NSString *FolioShortcut(NSPanel *panel, NSInteger tag) {
    FolioSettings *settings = (FolioSettings *)panel.contentViewController;
    for (FolioBinding *b in settings.bindings) {
        if (b.item.tag != tag || b.item.action != @selector(runFolioItem:)) continue;
        NSString *text = [b.current stringByReplacingOccurrencesOfString:@"⌃" withString:@"Ctrl-"];
        text = [text stringByReplacingOccurrencesOfString:@"⌥" withString:@"Opt-"];
        text = [text stringByReplacingOccurrencesOfString:@"⇧" withString:@"Shift-"];
        return [text stringByReplacingOccurrencesOfString:@"⌘" withString:@"Cmd-"];
    }
    return @"";
}

// Typography edits stay in these fields until Rust validates and applies
// the change to the same document and header that opened the panel.
@interface FolioTypography : NSViewController <NSComboBoxDelegate, NSWindowDelegate>
@property NSArray<NSTextField *> *fields, *sizes;
@property NSTextField *message;
@property (copy) NSString *problem;
@property NSButton *apply;
@property Notify notify;
@property BOOL applying, closed, editing, fieldError;
@end

@implementation FolioTypography
- (void)showStatus {
    BOOL pending = self.fieldError && self.editing;
    BOOL visible = self.problem.length && !pending;
    self.message.textColor = visible ? NSColor.systemRedColor : NSColor.secondaryLabelColor;
    self.message.stringValue = visible ? self.problem : pending ? localized(@"Editing…", @"Redigerer…") : localized(@"Ready", @"Klar");
    self.message.toolTip = self.message.stringValue;
}
- (void)controlTextDidChange:(NSNotification *)notification {
    self.editing = YES;
    [self showStatus];
    self.notify();
}
- (void)controlTextDidEndEditing:(NSNotification *)notification {
    self.editing = NO;
    [self showStatus];
}
- (void)comboBoxSelectionDidChange:(NSNotification *)notification {
    self.editing = NO;
    self.notify();
}
- (void)windowWillClose:(NSNotification *)notification { self.closed = YES; self.notify(); }
- (void)automatic:(NSButton *)sender {
    self.editing = NO;
    self.fields[sender.tag].stringValue = @"auto";
    self.notify();
}
- (void)accept:(id)sender {
    self.editing = NO;
    self.applying = YES;
    self.notify();
}
- (void)cancel:(id)sender { [self.view.window performClose:nil]; }
- (void)setup:(NSPanel *)panel title:(NSString *)title values:(NSArray *)values hints:(NSArray *)hints fonts:(NSArray *)fonts {
    NSTextField *header = label(title);
    header.font = [NSFont boldSystemFontOfSize:15];
    header.lineBreakMode = NSLineBreakByTruncatingTail;
    NSMutableArray *fields = [NSMutableArray array], *sizes = [NSMutableArray array], *rows = [NSMutableArray array];
    for (NSInteger i = 0; i < 7; i++) {
        NSString *name = i ? [NSString stringWithFormat:localized(@"Heading %ld", @"Overskrift %ld"), (long)i] : localized(@"Body size", @"Brødtekststørrelse");
        NSTextField *input = [NSTextField textFieldWithString:values[i]];
        input.placeholderString = hints[i];
        input.delegate = self;
        [input setAccessibilityLabel:name];
        [input.widthAnchor constraintEqualToConstant:94].active = YES;
        NSTextField *size = label(@"");
        size.alignment = NSTextAlignmentRight;
        [size.widthAnchor constraintGreaterThanOrEqualToConstant:70].active = YES;
        NSButton *automatic = [NSButton buttonWithTitle:@"Auto" target:self action:@selector(automatic:)];
        automatic.tag = i;
        [fields addObject:input];
        [sizes addObject:size];
        [rows addObject:@[label(name), input, i ? automatic : NSGridCell.emptyContentView, size]];
    }
    NSMutableArray *fontRows = [NSMutableArray array];
    for (NSInteger i = 7; i < 9; i++) {
        NSString *name = i == 7 ? localized(@"Body font", @"Brødtekstskrift") : localized(@"Heading font", @"Overskriftsskrift");
        NSComboBox *input = [NSComboBox new];
        if (i == 8) [input addItemWithObjectValue:@"auto"];
        [input addItemsWithObjectValues:fonts];
        input.completes = YES;
        input.numberOfVisibleItems = 10;
        input.placeholderString = hints[i];
        input.stringValue = values[i];
        input.delegate = self;
        [input setAccessibilityLabel:name];
        [input setContentHuggingPriority:NSLayoutPriorityDefaultLow forOrientation:NSLayoutConstraintOrientationHorizontal];
        [input setContentCompressionResistancePriority:NSLayoutPriorityDefaultLow forOrientation:NSLayoutConstraintOrientationHorizontal];
        NSTextField *sample = label(@"Aa");
        sample.alignment = NSTextAlignmentCenter;
        [sample.widthAnchor constraintEqualToConstant:64].active = YES;
        [sample.heightAnchor constraintEqualToConstant:30].active = YES;
        [fields addObject:input];
        [sizes addObject:sample];
        [fontRows addObject:@[label(name), input, sample]];
    }
    NSGridView *fontGrid = [NSGridView gridViewWithViews:fontRows];
    fontGrid.yPlacement = NSGridCellPlacementCenter;
    fontGrid.rowSpacing = 8;
    self.fields = fields;
    self.sizes = sizes;
    self.message = statusLabel();
    [self showStatus];
    self.apply = [NSButton buttonWithTitle:localized(@"Apply", @"Bruk") target:self action:@selector(accept:)];
    self.apply.keyEquivalent = @"\r";
    self.apply.enabled = NO;
    NSButton *cancel = [NSButton buttonWithTitle:localized(@"Cancel", @"Avbryt") target:self action:@selector(cancel:)];
    cancel.keyEquivalent = @"\e";
    NSStackView *footer = stack(@[self.message, cancel, self.apply], NO);
    [self.apply.trailingAnchor constraintEqualToAnchor:footer.trailingAnchor].active = YES;
    NSGridView *grid = [NSGridView gridViewWithViews:rows];
    grid.yPlacement = NSGridCellPlacementCenter;
    grid.rowSpacing = 10;
    [grid columnAtIndex:3].xPlacement = NSGridCellPlacementTrailing;
    self.view = [[NSView alloc] initWithFrame:panel.contentView.bounds];
    inset(self.view, stack(@[header,
        fontGrid,
        note(localized(@"Clear a field to inherit. Auto follows the body font or size. Enter sizes from 5 to 120 points.", @"Tøm feltet for å arve verdien. Auto følger brødtekstens skrift eller størrelse. Bruk 5 til 120 punkter.")),
        grid, spacer(), footer
    ], YES), 20);
    panel.contentViewController = self;
    panel.delegate = self;
    panel.initialFirstResponder = self.fields.firstObject;
}
@end

void FolioSetupType(NSPanel *panel, NSString *title, NSArray *values, NSArray *hints, NSArray *fonts, Notify notify) {
    FolioTypography *type = [FolioTypography new];
    type.notify = notify;
    [type setup:panel title:title values:values hints:hints fonts:fonts];
}

NSString *FolioTypeValue(NSPanel *panel, NSUInteger index) {
    FolioTypography *type = (FolioTypography *)panel.contentViewController;
    return type.fields[index].stringValue;
}

bool FolioTypeClosed(NSPanel *panel) {
    FolioTypography *type = (FolioTypography *)panel.contentViewController;
    return type.closed;
}

bool FolioTypeApply(NSPanel *panel) {
    FolioTypography *type = (FolioTypography *)panel.contentViewController;
    BOOL apply = type.applying;
    type.applying = NO;
    return apply;
}

void FolioTypeStatus(NSPanel *panel, NSArray *sizes, NSString *message, bool ready, bool fieldError) {
    FolioTypography *type = (FolioTypography *)panel.contentViewController;
    for (NSInteger i = 0; i < 7; i++) type.sizes[i].stringValue = sizes[i];
    for (NSInteger i = 7; i < 9; i++) {
        NSFont *font = [sizes[i] length] ? [NSFont fontWithName:sizes[i] size:20] : nil;
        type.sizes[i].stringValue = font ? @"Aa" : @"";
        type.sizes[i].font = font;
    }
    type.problem = message;
    type.fieldError = fieldError;
    [type showStatus];
    type.apply.enabled = ready;
}
