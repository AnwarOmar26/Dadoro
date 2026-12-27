//! All native handles belong to the Slint event-loop thread. Windows callbacks enqueue
//! work instead of borrowing application state during a nested Win32 message loop.
use crate::{schedule::Local, timer::Now};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    cell::Cell,
    ffi::OsString,
    io,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::PathBuf,
    ptr::{null, null_mut},
    time::{SystemTime, UNIX_EPOCH},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        Media::Audio::*,
        System::{
            LibraryLoader::GetModuleHandleW, Registry::*, SystemInformation::*,
            Threading::CreateMutexW,
        },
        UI::{Controls::Dialogs::*, HiDpi::*, Shell::*, WindowsAndMessaging::*},
    },
    w,
};

pub fn now() -> Now {
    // GetTickCount64 counts suspended time and ignores adjustments to the calendar clock.
    Now {
        ticks: unsafe { GetTickCount64() },
        utc: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64,
    }
}
pub fn local() -> Local {
    let mut t = SYSTEMTIME::default();
    // SAFETY: t is writable for the entire call.
    unsafe { GetLocalTime(&mut t) };
    Local {
        date: t.wYear as u32 * 10000 + t.wMonth as u32 * 100 + t.wDay as u32,
        minute: t.wHour as u32 * 60 + t.wMinute as u32,
        within_minute: t.wSecond as u32 * 1000 + t.wMilliseconds as u32,
    }
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn copy_wide(dst: &mut [u16], s: &str) {
    let n = dst.len() - 1;
    for (out, c) in dst.iter_mut().take(n).zip(s.encode_utf16()) {
        *out = c;
    }
    if (0xd800..=0xdbff).contains(&dst[n - 1]) {
        dst[n - 1] = 0;
    }
}
pub fn error(text: &str) {
    // SAFETY: The temporary string is valid through the synchronous call.
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(text).as_ptr(),
            w!("Dadoro"),
            MB_OK | MB_ICONERROR,
        );
    }
}
pub fn alarm() {
    // SAFETY: Windows resolves the alias and owns playback. No borrowed audio buffer.
    unsafe {
        PlaySoundW(w!("SystemNotification"), null_mut(), SND_ASYNC | SND_ALIAS);
    }
}
pub fn set_startup(on: bool) -> io::Result<()> {
    let key = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    let name = w!("Dadoro");
    // SAFETY: Only the named current-user value is updated. REG_SZ includes the terminator.
    let result = unsafe {
        if on {
            let path = std::env::current_exe()?;
            let cmd: Vec<u16> = [34]
                .into_iter()
                .chain(path.as_os_str().encode_wide())
                .chain([34, 0])
                .collect();
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key,
                name,
                REG_SZ,
                cmd.as_ptr().cast(),
                (cmd.len() * 2) as u32,
            )
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, key, name)
        }
    };
    if result == 0 || (!on && result == ERROR_FILE_NOT_FOUND) {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(result as i32))
    }
}

fn hwnd(window: &slint::Window) -> HWND {
    let handle = window.window_handle();
    if let Ok(h) = handle.window_handle()
        && let RawWindowHandle::Win32(w) = h.as_raw()
    {
        return w.hwnd.get() as HWND;
    }
    null_mut()
}
pub fn choose(window: &slint::Window) -> Option<PathBuf> {
    let mut buf = vec![0u16; 32768];
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as _,
        hwndOwner: hwnd(window),
        lpstrFilter: w!("Pictures (*.png, *.jpg, *.jpeg)\0*.png;*.jpg;*.jpeg\0"),
        lpstrFile: buf.as_mut_ptr(),
        nMaxFile: buf.len() as _,
        Flags: OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST,
        ..Default::default()
    };
    // SAFETY: The owner and destination buffer live through the modal call.
    if unsafe { GetOpenFileNameW(&mut dialog) } == 0 {
        return None;
    }
    Some(OsString::from_wide(&buf[..buf.iter().position(|c| *c == 0)?]).into())
}
pub fn activate(window: &slint::Window) {
    // SAFETY: called after show() while the Slint window is alive.
    unsafe {
        SetForegroundWindow(hwnd(window));
    }
}
pub fn cursor() -> (i32, i32) {
    let mut p = POINT::default();
    // SAFETY: p is a writable output parameter.
    unsafe {
        GetCursorPos(&mut p);
    }
    (p.x, p.y)
}
pub fn work_area((x, y): (i32, i32)) -> RECT {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as _,
        ..Default::default()
    };
    // SAFETY: the monitor handle is used synchronously, including negative virtual coordinates.
    unsafe {
        GetMonitorInfoW(
            MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST),
            &mut info,
        );
    }
    info.rcWork
}
pub fn setup_mini(window: &slint::Window, opacity: u32, pass: bool) {
    let h = hwnd(window);
    // SAFETY: modify only the live mini HWND. WS_EX_TRANSPARENT on a layered window
    // routes clicks through to underlying applications, NOACTIVATE keeps typing there.
    unsafe {
        let mut flags = GetWindowLongW(h, GWL_EXSTYLE) as u32
            | WS_EX_TOOLWINDOW
            | WS_EX_NOACTIVATE
            | WS_EX_LAYERED;
        if pass {
            flags |= WS_EX_TRANSPARENT
        } else {
            flags &= !WS_EX_TRANSPARENT
        }
        SetWindowLongW(h, GWL_EXSTYLE, flags as i32);
        SetLayeredWindowAttributes(h, 0, (opacity * 255 / 100) as u8, LWA_ALPHA);
    }
}
pub struct Placement {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub left: bool,
    pub anchor: (i32, i32),
}
pub fn placement(area: RECT, pos: Option<(i32, i32)>, scale: f64, expand: bool) -> Placement {
    let px = |n: f64| (n * scale).round() as i32;
    let (base, h) = (px(130.), px(44.));
    let (x, y) = pos.unwrap_or((area.right - base - px(22.), area.bottom - h - px(22.)));
    let x = x.clamp(area.left, (area.right - base).max(area.left));
    let y = y.clamp(area.top, (area.bottom - h).max(area.top));
    let extra = if expand { px(96.) } else { 0 };
    let left = x + base + extra > area.right;
    Placement {
        x: if left { x - extra } else { x },
        y,
        w: base + extra,
        h,
        left,
        anchor: (x, y),
    }
}
pub fn place(window: &slint::Window, p: &Placement) {
    let hwnd = hwnd(window);
    // SAFETY: SetWindowRgn takes ownership on success. Failed calls leave it to us.
    unsafe {
        SetWindowPos(hwnd, HWND_TOPMOST, p.x, p.y, p.w, p.h, SWP_NOACTIVATE);
        let region = CreateRoundRectRgn(0, 0, p.w + 1, p.h + 1, p.h / 2, p.h / 2);
        if !region.is_null() && SetWindowRgn(hwnd, region, 1) == 0 {
            DeleteObject(region);
        }
    }
}

const NIN_KEYSELECT: u32 = NIN_SELECT | 1;
const TRAY: u32 = WM_APP + 1;
const OPEN: u32 = WM_APP + 2;
const QA: u32 = WM_APP + 20;
thread_local! {
    static TASKBAR:Cell<u32>=const{Cell::new(0)};
    static BENCH:Cell<bool>=const{Cell::new(false)};
    static MENU:Cell<(bool,bool,bool,bool)>=const{Cell::new((false,false,false,false))};
}
fn menu(h: HWND) {
    let (mini, running, active, pass) = MENU.get();
    let (x, y) = cursor();
    // SAFETY: the shell callback owns h. AppendMenu copies strings before returning.
    unsafe {
        let menu = CreatePopupMenu();
        for (i, text) in [
            "Open Dadoro",
            if mini {
                "Hide mini timer"
            } else {
                "Show mini timer"
            },
            if running {
                "Pause"
            } else if active {
                "Resume"
            } else {
                "Start"
            },
            "Reset timer",
            "Settings",
            "Click-through",
            "Quit",
        ]
        .iter()
        .enumerate()
        {
            if i == 2 || i == 6 {
                AppendMenuW(menu, MF_SEPARATOR, 0, null());
            }
            AppendMenuW(
                menu,
                if i == 5 && pass {
                    MF_CHECKED
                } else {
                    MF_STRING
                },
                i + 1,
                wide(text).as_ptr(),
            );
        }
        SetForegroundWindow(h);
        let id = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, x, y, 0, h, null());
        DestroyMenu(menu);
        PostMessageW(h, WM_NULL, 0, 0);
        if id > 0 {
            crate::queue(
                [
                    "",
                    "open",
                    "mini-toggle",
                    "toggle",
                    "reset",
                    "settings",
                    "pass",
                    "quit",
                ][id as usize],
            );
        }
    }
}
unsafe extern "system" fn proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        TRAY => match l as u32 {
            WM_LBUTTONUP | NIN_KEYSELECT | NIN_BALLOONUSERCLICK => crate::queue("open"),
            WM_RBUTTONUP | WM_CONTEXTMENU => menu(h),
            _ => {}
        },
        OPEN => crate::queue("open"),
        WM_TIMECHANGE => crate::queue("clock"),
        WM_SETTINGCHANGE | WM_DISPLAYCHANGE => crate::queue("displays"),
        WM_POWERBROADCAST if w as u32 == PBT_APMRESUMEAUTOMATIC => crate::queue("clock"),
        QA if BENCH.get() => {
            if let Some(&action) = [
                "open",
                "toggle",
                "close",
                "hide",
                "settings",
                "quit",
                "light",
                "dark",
                "mini-toggle",
                "expand",
                "collapse",
                "reset",
                "sample",
                "duration",
                "edit-sample",
                "back",
                "expire",
                "pass",
            ]
            .get(w)
            {
                crate::queue(action);
            }
        }
        _ if msg == TASKBAR.get() && msg != 0 => crate::queue("restore-icon"),
        // SAFETY: forward unhandled messages unchanged to the default window procedure.
        _ => return unsafe { DefWindowProcW(h, msg, w, l) },
    }
    0
}

pub struct Shell {
    h: HWND,
    available: Cell<bool>,
    mutex: HANDLE,
    icon: HICON,
}
impl Shell {
    pub fn create(bench: bool) -> io::Result<Option<Self>> {
        BENCH.set(bench);
        let name = if bench {
            w!("Dadoro.Test.Shell")
        } else {
            w!("Dadoro.Shell")
        };
        // SAFETY: no pointer to Rust state is stored in Windows. The invisible top-level
        // window receives broadcasts even in tray-only mode and lives until Shell drops.
        unsafe {
            SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let mutex = CreateMutexW(
                null(),
                0,
                if bench {
                    w!("Local\\Dadoro.Test")
                } else {
                    w!("Local\\Dadoro")
                },
            );
            if mutex.is_null() {
                return Err(io::Error::last_os_error());
            }
            if GetLastError() == ERROR_ALREADY_EXISTS {
                let existing = FindWindowW(name, null());
                if !existing.is_null() {
                    PostMessageW(existing, OPEN, 0, 0);
                }
                CloseHandle(mutex);
                return Ok(None);
            }
            let instance = GetModuleHandleW(null());
            let cls = WNDCLASSW {
                hInstance: instance,
                lpszClassName: name,
                lpfnWndProc: Some(proc),
                ..Default::default()
            };
            RegisterClassW(&cls);
            TASKBAR.set(RegisterWindowMessageW(w!("TaskbarCreated")));
            let h = CreateWindowExW(
                0,
                name,
                name,
                0,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                instance,
                null(),
            );
            let icon = LoadImageW(instance, 1usize as _, IMAGE_ICON, 0, 0, LR_DEFAULTSIZE) as HICON;
            let shell = Self {
                h,
                mutex,
                icon,
                available: Cell::new(false),
            };
            if h.is_null() || icon.is_null() {
                return Err(io::Error::last_os_error());
            }
            shell.add();
            Ok(Some(shell))
        }
    }
    fn info(&self) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as _,
            hWnd: self.h,
            uID: 1,
            hIcon: self.icon,
            ..Default::default()
        }
    }
    pub fn add(&self) {
        let mut n = self.info();
        n.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        n.uCallbackMessage = TRAY;
        copy_wide(&mut n.szTip, "Dadoro");
        // SAFETY: Shell retains ownership of the valid icon and message window.
        unsafe {
            self.available
                .set(Shell_NotifyIconW(NIM_ADD, &n) != 0 || Shell_NotifyIconW(NIM_MODIFY, &n) != 0);
        }
    }
    pub fn available(&self) -> bool {
        self.available.get()
    }
    pub fn notify(&self, text: &str) {
        let mut n = self.info();
        n.uFlags = NIF_INFO;
        n.dwInfoFlags = NIIF_INFO | NIIF_NOSOUND;
        copy_wide(&mut n.szInfoTitle, "Dadoro");
        copy_wide(&mut n.szInfo, text);
        // SAFETY: the shell copies the fixed-size notification fields.
        unsafe {
            Shell_NotifyIconW(NIM_MODIFY, &n);
        }
    }
    pub fn menu_state(&self, mini: bool, running: bool, active: bool, pass: bool) {
        MENU.set((mini, running, active, pass));
    }
}
impl Drop for Shell {
    fn drop(&mut self) {
        // SAFETY: unique handles acquired by create, released on the owning thread.
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &self.info());
            DestroyWindow(self.h);
            DestroyIcon(self.icon);
            CloseHandle(self.mutex);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hover_preserves_anchor_on_left_hand_monitor() {
        let work = RECT {
            left: -1920,
            top: 0,
            right: 0,
            bottom: 1040,
        };
        for scale in [1., 1.25, 1.5] {
            let small = placement(work, Some((-100, 1200)), scale, false);
            let big = placement(work, Some(small.anchor), scale, true);
            assert!(big.left);
            assert_eq!(big.x + big.w, small.x + small.w);
            assert_eq!(big.y + big.h, 1040);
            assert_eq!(big.anchor, small.anchor);
        }
    }
}
