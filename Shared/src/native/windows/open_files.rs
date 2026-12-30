//! Explorer normally launches one process per file. Forward paths to a receptive
//! Linje Writer window on this desktop. Fall back to normal startup without an acknowledgement.
use eframe::egui;
use std::{cell::RefCell, collections::VecDeque, path::PathBuf};
use windows::{
    Win32::{
        Foundation::{CloseHandle, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM},
        System::{DataExchange::COPYDATASTRUCT, LibraryLoader::GetModuleHandleW, Threading::*},
        UI::WindowsAndMessaging::*,
    },
    core::{PCWSTR, PWSTR, w},
};

const CLASS: PCWSTR = w!("Linje.Writer.OpenFiles.1");
const LIMIT: usize = 1024 * 1024;

thread_local! {
    static OPEN: RefCell<VecDeque<PathBuf>> = const {RefCell::new(VecDeque::new())};
    static CONTEXT: RefCell<Option<egui::Context>> = const {RefCell::new(None)};
}

pub fn next_open_file() -> Option<PathBuf> {
    OPEN.with_borrow_mut(VecDeque::pop_front)
}

pub struct OpenFiles(HWND);

impl OpenFiles {
    pub fn listen(ctx: &egui::Context) -> Option<Self> {
        // The message-only window lives and dies on the editor's event thread.
        unsafe {
            let instance = HINSTANCE(GetModuleHandleW(None).ok()?.0);
            RegisterClassW(&WNDCLASSW {
                hInstance: instance,
                lpfnWndProc: Some(receive),
                lpszClassName: CLASS,
                ..Default::default()
            });
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                CLASS,
                None,
                WINDOW_STYLE::default(),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                Some(instance),
                None,
            )
            .ok()?;
            CONTEXT.with_borrow_mut(|c| *c = Some(ctx.clone()));
            Some(Self(hwnd))
        }
    }
}
impl Drop for OpenFiles {
    fn drop(&mut self) {
        CONTEXT.with_borrow_mut(|c| *c = None);
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}

unsafe extern "system" fn receive(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if message != WM_COPYDATA {
        return unsafe { DefWindowProcW(hwnd, message, w, l) };
    }
    // Windows owns the copied bytes only until this synchronous callback returns.
    let Some(data) = (unsafe { (l.0 as *const COPYDATASTRUCT).as_ref() }) else {
        return LRESULT(0);
    };
    if data.dwData != 1 || data.cbData as usize > LIMIT || data.lpData.is_null() {
        return LRESULT(0);
    }
    let bytes =
        unsafe { std::slice::from_raw_parts(data.lpData.cast::<u8>(), data.cbData as usize) };
    let Ok(paths) = serde_json::from_slice::<Vec<PathBuf>>(bytes) else {
        return LRESULT(0);
    };
    if paths.is_empty()
        || paths.iter().any(|p| {
            !p.is_absolute()
                || !p.extension().and_then(|e| e.to_str()).is_some_and(|ext| {
                    crate::native::Product::Linje
                        .extensions()
                        .iter()
                        .any(|e| e.eq_ignore_ascii_case(ext))
                })
        })
    {
        return LRESULT(0);
    }
    let Some(ctx) = CONTEXT.with_borrow(Clone::clone) else {
        return LRESULT(0);
    };
    OPEN.with_borrow_mut(|q| q.extend(paths));
    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    ctx.request_repaint();
    LRESULT(1)
}

pub(crate) fn forward(paths: &VecDeque<PathBuf>) -> bool {
    let paths: std::io::Result<Vec<_>> = paths.iter().map(std::path::absolute).collect();
    let Ok(paths) = paths else { return false };
    let Ok(bytes) = serde_json::to_vec(&paths) else {
        return false;
    };
    if bytes.len() > LIMIT {
        return false;
    }
    let payload = COPYDATASTRUCT {
        dwData: 1,
        cbData: bytes.len() as u32,
        lpData: bytes.as_ptr().cast_mut().cast(),
    };
    unsafe {
        let Ok(hwnd) = FindWindowExW(Some(HWND_MESSAGE), None, CLASS, None) else {
            return false;
        };
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        // Never send filenames to a different executable with a matching window class.
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return false;
        };
        let mut name = vec![0u16; 32768];
        let mut len = name.len() as u32;
        let result = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(name.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(handle);
        use std::os::windows::ffi::OsStringExt;
        if result.is_err()
            || !std::env::current_exe().is_ok_and(|p| {
                crate::file_io::same_path(
                    &p,
                    &PathBuf::from(std::ffi::OsString::from_wide(&name[..len as usize])),
                )
            })
        {
            return false;
        }
        let _ = AllowSetForegroundWindow(pid);
        let mut answer = 0;
        SendMessageTimeoutW(
            hwnd,
            WM_COPYDATA,
            WPARAM(0),
            LPARAM(&payload as *const _ as isize),
            SMTO_ABORTIFHUNG,
            1500,
            Some(&mut answer),
        )
        .0 != 0
            && answer == 1
    }
}
