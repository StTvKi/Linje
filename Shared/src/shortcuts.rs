use eframe::egui::{Key, KeyboardShortcut, Modifiers};
const COMMAND: Modifiers = if cfg!(windows) {
    Modifiers::CTRL
} else {
    Modifiers::MAC_CMD
};
pub const TOGGLE: KeyboardShortcut = KeyboardShortcut::new(COMMAND.plus(Modifiers::SHIFT), Key::K);
pub const EXIT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::NONE, Key::Escape);
pub const PREVIOUS: KeyboardShortcut = KeyboardShortcut::new(COMMAND, Key::ArrowUp);
pub const NEXT: KeyboardShortcut = KeyboardShortcut::new(COMMAND, Key::ArrowDown);
