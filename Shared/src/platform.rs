// Bound temporary Foundation objects to one parse, layout or batch item.
pub fn pool<T>(work: impl FnOnce() -> T) -> T {
    #[cfg(target_os = "macos")]
    {
        objc2::rc::autoreleasepool(|_| work())
    }
    #[cfg(windows)]
    {
        work()
    }
}

pub const fn shortcut(mac: &'static str, windows: &'static str) -> &'static str {
    if cfg!(windows) { windows } else { mac }
}
