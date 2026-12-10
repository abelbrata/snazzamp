//! The few Win32 calls winit does not cover.
use std::ffi::c_void;

use windows_sys::Win32::Foundation::{POINT, RECT};
use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND};
use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, SetForegroundWindow, TrackPopupMenu, MF_CHECKED, MF_POPUP,
    MF_SEPARATOR, MF_STRING, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON,
};

use windows_sys::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
use windows_sys::Win32::System::Memory::{GlobalLock, GlobalUnlock};

use crate::gfx::Rect;

/// Text on the clipboard, for pasting an address into the radio window.
pub fn clipboard_text() -> Option<String> {
    const CF_UNICODETEXT: u32 = 13;
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return None;
        }
        let mut text = None;
        let handle = GetClipboardData(CF_UNICODETEXT);
        if !handle.is_null() {
            let p = GlobalLock(handle) as *const u16;
            if !p.is_null() {
                let mut len = 0;
                while len < 4096 && *p.add(len) != 0 {
                    len += 1;
                }
                text = Some(String::from_utf16_lossy(std::slice::from_raw_parts(p, len)));
                GlobalUnlock(handle);
            }
        }
        CloseClipboard();
        text
    }
}

/// Mouse position on the desktop.
pub fn cursor_pos() -> (i32, i32) {
    let mut p = POINT { x: 0, y: 0 };
    unsafe { GetCursorPos(&mut p) };
    (p.x, p.y)
}

/// Usable area (without the taskbar) of the monitor nearest to a point.
pub fn work_area(x: i32, y: i32) -> Rect {
    unsafe {
        let mon = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(mon, &mut mi) != 0 {
            let r: RECT = mi.rcWork;
            Rect::ltrb(r.left, r.top, r.right, r.bottom)
        } else {
            Rect::new(0, 0, 1920, 1080)
        }
    }
}

pub enum MenuItem<'a> {
    Item(u32, &'a str),
    Check(u32, &'a str, bool),
    Sep,
    /// a submenu
    Sub(&'a str, Vec<MenuItem<'a>>),
}

unsafe fn build_menu(items: &[MenuItem]) -> *mut c_void {
    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return menu;
    }
    for it in items {
        match it {
            MenuItem::Item(id, label) => {
                AppendMenuW(menu, MF_STRING, *id as usize, wide(label).as_ptr());
            }
            MenuItem::Check(id, label, on) => {
                let flags = if *on { MF_STRING | MF_CHECKED } else { MF_STRING };
                AppendMenuW(menu, flags, *id as usize, wide(label).as_ptr());
            }
            MenuItem::Sep => {
                AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
            }
            MenuItem::Sub(label, sub) => {
                // the submenu is destroyed together with its parent
                let child = build_menu(sub);
                AppendMenuW(menu, MF_POPUP, child as usize, wide(label).as_ptr());
            }
        }
    }
    menu
}

/// Shows a native popup menu at the mouse; returns the chosen id or 0.
pub fn popup_menu(hwnd: isize, items: &[MenuItem]) -> u32 {
    unsafe {
        let menu = build_menu(items);
        if menu.is_null() {
            return 0;
        }
        let (x, y) = cursor_pos();
        let hwnd = hwnd as *mut c_void;
        SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
            x,
            y,
            0,
            hwnd,
            std::ptr::null(),
        );
        DestroyMenu(menu);
        cmd as u32
    }
}

/// Windows 11 rounds window corners; square ones let the three windows join without gaps.
pub fn square_corners(hwnd: isize) {
    let pref = DWMWCP_DONOTROUND;
    unsafe {
        DwmSetWindowAttribute(
            hwnd as *mut c_void,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            &pref as *const _ as *const c_void,
            std::mem::size_of_val(&pref) as u32,
        );
    }
}
