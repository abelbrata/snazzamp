//! The player in Windows' shell: an icon in the notification area (tray) and
//! previous / play / next buttons in the taskbar preview of the player.
use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Mutex;

use windows::Win32::Foundation::HWND as ComHwnd;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::UI::Shell::{
    ITaskbarList3, TaskbarList, THBF_ENABLED, THB_FLAGS, THB_ICON, THB_TOOLTIP, THUMBBUTTON,
};
use windows::Win32::UI::WindowsAndMessaging::HICON as ComIcon;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{
    DefSubclassProc, SetWindowSubclass, Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE,
    NIM_MODIFY, NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateIconIndirect, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyWindow, LoadImageW, RegisterClassW,
    RegisterWindowMessageW, HICON, ICONINFO, IMAGE_ICON, LR_DEFAULTSIZE, LR_SHARED, WM_APP, WM_COMMAND, WM_CONTEXTMENU,
    WM_LBUTTONUP, WM_RBUTTONUP, WNDCLASSW, WS_POPUP,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ShellEvent {
    /// the tray icon was clicked
    TrayClick,
    /// the tray icon was right-clicked
    TrayMenu,
    Prev,
    PlayPause,
    Next,
    /// Windows made (or made again) the taskbar button or the tray
    Renew,
}

static EVENTS: Mutex<Vec<ShellEvent>> = Mutex::new(Vec::new());
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
static BUTTON_CREATED: AtomicU32 = AtomicU32::new(0);

const TRAY_MSG: u32 = WM_APP + 1;
const THBN_CLICKED: usize = 0x1800;
const ID_PREV: u32 = 1;
const ID_PLAY: u32 = 2;
const ID_NEXT: u32 = 3;

fn push(e: ShellEvent) {
    if let Ok(mut q) = EVENTS.lock() {
        if q.len() < 64 {
            q.push(e);
        }
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// The hidden window that owns the tray icon.
unsafe extern "system" fn tray_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == TRAY_MSG {
        match (lp as u32) & 0xffff {
            WM_LBUTTONUP => push(ShellEvent::TrayClick),
            WM_RBUTTONUP | WM_CONTEXTMENU => push(ShellEvent::TrayMenu),
            _ => {}
        }
        return 0;
    }
    if msg != 0 && msg == TASKBAR_CREATED.load(Relaxed) {
        push(ShellEvent::Renew);
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

/// Sits in front of the player window's own procedure and takes the clicks
/// on the taskbar buttons.
unsafe extern "system" fn player_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    if msg == WM_COMMAND && (wp >> 16) & 0xffff == THBN_CLICKED {
        match (wp & 0xffff) as u32 {
            ID_PREV => push(ShellEvent::Prev),
            ID_PLAY => push(ShellEvent::PlayPause),
            ID_NEXT => push(ShellEvent::Next),
            _ => {}
        }
        return 0;
    }
    if msg != 0 && msg == BUTTON_CREATED.load(Relaxed) {
        push(ShellEvent::Renew);
    }
    DefSubclassProc(hwnd, msg, wp, lp)
}

#[derive(Clone, Copy, PartialEq)]
enum Glyph {
    Prev,
    Play,
    Pause,
    Next,
}

/// Is the point inside the sign?  Coordinates run from 0 to 1.
fn inside(g: Glyph, x: f32, y: f32) -> bool {
    let tri = |x: f32, y: f32, l: f32, r: f32| x >= l && x <= r && (y - 0.5).abs() <= (r - x) / (r - l) * 0.3;
    let bar = |x: f32, y: f32, l: f32, r: f32| x >= l && x <= r && (y - 0.5).abs() <= 0.3;
    match g {
        Glyph::Play => tri(x, y, 0.27, 0.8),
        Glyph::Pause => bar(x, y, 0.24, 0.42) || bar(x, y, 0.58, 0.76),
        Glyph::Next => tri(x, y, 0.2, 0.66) || bar(x, y, 0.68, 0.8),
        Glyph::Prev => tri(1.0 - x, y, 0.2, 0.66) || bar(1.0 - x, y, 0.68, 0.8),
    }
}

/// A white sign with a dark edge, so it shows on a light and on a dark taskbar.
fn glyph_icon(g: Glyph) -> HICON {
    const N: usize = 32;
    const SUB: usize = 4;
    let cover = |px: usize, py: usize, grow: f32| -> f32 {
        let mut hit = 0;
        for sy in 0..SUB {
            for sx in 0..SUB {
                let x = (px as f32 + (sx as f32 + 0.5) / SUB as f32) / N as f32;
                let y = (py as f32 + (sy as f32 + 0.5) / SUB as f32) / N as f32;
                let near = [(0.0, 0.0), (grow, 0.0), (-grow, 0.0), (0.0, grow), (0.0, -grow)];
                if near.iter().any(|(dx, dy)| inside(g, x + dx, y + dy)) {
                    hit += 1;
                }
            }
        }
        hit as f32 / (SUB * SUB) as f32
    };
    let mut bgra = vec![0u8; N * N * 4];
    for py in 0..N {
        for px in 0..N {
            let fill = cover(px, py, 0.0);
            let edge = cover(px, py, 0.045);
            let alpha = (fill + (edge - fill) * 0.75).min(1.0);
            // premultiplied: white where the sign is, dark where only its edge is
            let v = (fill * 255.0) as u8;
            let o = (py * N + px) * 4;
            bgra[o] = v;
            bgra[o + 1] = v;
            bgra[o + 2] = v;
            bgra[o + 3] = (alpha * 255.0) as u8;
        }
    }
    unsafe {
        let color = CreateBitmap(N as i32, N as i32, 1, 32, bgra.as_ptr() as *const c_void);
        let mask = CreateBitmap(N as i32, N as i32, 1, 1, std::ptr::null());
        let info = ICONINFO {
            fIcon: 1,
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask,
            hbmColor: color,
        };
        let icon = CreateIconIndirect(&info);
        DeleteObject(color);
        DeleteObject(mask);
        icon
    }
}

pub struct Shell {
    /// the hidden window of the tray icon; also the owner of the tray menu
    pub hwnd: isize,
    player: isize,
    app_icon: HICON,
    tray_on: bool,
    tip: String,
    taskbar: Option<ITaskbarList3>,
    icons: [HICON; 4],
    buttons_added: bool,
    playing: bool,
    /// what happened, for the test report
    pub report: String,
}

impl Shell {
    /// `player` is the window with the taskbar button.
    pub fn new(player: isize) -> Shell {
        let (hwnd, app_icon) = unsafe {
            let module = GetModuleHandleW(std::ptr::null());
            let class = wide("SnazzAMPShell");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(tray_proc),
                hInstance: module,
                lpszClassName: class.as_ptr(),
                ..std::mem::zeroed()
            };
            RegisterClassW(&wc);
            let hwnd = CreateWindowExW(
                0,
                class.as_ptr(),
                wide("SnazzAMP").as_ptr(),
                WS_POPUP,
                0,
                0,
                0,
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                module,
                std::ptr::null(),
            );
            TASKBAR_CREATED.store(RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()), Relaxed);
            BUTTON_CREATED.store(RegisterWindowMessageW(wide("TaskbarButtonCreated").as_ptr()), Relaxed);
            // the icon the exe carries (resource 1)
            let icon = LoadImageW(
                module,
                std::ptr::without_provenance::<u16>(1),
                IMAGE_ICON,
                0,
                0,
                LR_DEFAULTSIZE | LR_SHARED,
            );
            SetWindowSubclass(player as HWND, Some(player_proc), 1, 0);
            (hwnd as isize, icon as HICON)
        };
        let taskbar: Option<ITaskbarList3> = unsafe {
            CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER)
                .ok()
                .filter(|t: &ITaskbarList3| t.HrInit().is_ok())
        };
        Shell {
            hwnd,
            player,
            app_icon,
            tray_on: false,
            tip: String::new(),
            taskbar,
            icons: [Glyph::Prev, Glyph::Play, Glyph::Pause, Glyph::Next].map(glyph_icon),
            buttons_added: false,
            playing: false,
            report: String::new(),
        }
    }

    /// What Windows reported since the last call.
    pub fn poll(&mut self) -> Vec<ShellEvent> {
        EVENTS.lock().map(|mut q| std::mem::take(&mut *q)).unwrap_or_default()
    }

    fn tray_data(&self) -> NOTIFYICONDATAW {
        let mut d: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
        d.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        d.hWnd = self.hwnd as HWND;
        d.uID = 1;
        d.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        d.uCallbackMessage = TRAY_MSG;
        d.hIcon = self.app_icon;
        let tip: Vec<u16> = self.tip.encode_utf16().take(d.szTip.len() - 1).collect();
        d.szTip[..tip.len()].copy_from_slice(&tip);
        d
    }

    /// Shows or removes the tray icon.
    pub fn set_tray(&mut self, on: bool) {
        if on == self.tray_on {
            return;
        }
        let d = self.tray_data();
        let ok = unsafe { Shell_NotifyIconW(if on { NIM_ADD } else { NIM_DELETE }, &d) } != 0;
        self.report += &format!("tray {} {ok}; ", if on { "add" } else { "remove" });
        self.tray_on = on && ok;
    }

    /// The text shown when the mouse rests on the tray icon.
    pub fn set_tip(&mut self, tip: &str) {
        if tip == self.tip {
            return;
        }
        self.tip = tip.to_string();
        if self.tray_on {
            let d = self.tray_data();
            unsafe { Shell_NotifyIconW(NIM_MODIFY, &d) };
        }
    }

    fn buttons(&self) -> [THUMBBUTTON; 3] {
        let make = |id: u32, icon: HICON, tip: &str| {
            let mut b = THUMBBUTTON {
                dwMask: THB_ICON | THB_TOOLTIP | THB_FLAGS,
                iId: id,
                iBitmap: 0,
                hIcon: ComIcon(icon),
                szTip: [0; 260],
                dwFlags: THBF_ENABLED,
            };
            for (k, u) in tip.encode_utf16().take(259).enumerate() {
                b.szTip[k] = u;
            }
            b
        };
        let (icon, tip) = if self.playing {
            (self.icons[2], "Pause")
        } else {
            (self.icons[1], "Play")
        };
        [
            make(ID_PREV, self.icons[0], "Previous"),
            make(ID_PLAY, icon, tip),
            make(ID_NEXT, self.icons[3], "Next"),
        ]
    }

    /// Puts the buttons into the taskbar preview, or brings them up to date.
    pub fn show_buttons(&mut self, playing: bool) {
        if self.buttons_added && playing == self.playing {
            return;
        }
        self.playing = playing;
        let Some(t) = &self.taskbar else { return };
        let b = self.buttons();
        let hwnd = ComHwnd(self.player as *mut c_void);
        if self.buttons_added {
            let _ = unsafe { t.ThumbBarUpdateButtons(hwnd, &b) };
        } else {
            let r = unsafe { t.ThumbBarAddButtons(hwnd, &b) };
            self.report += &format!("buttons {}; ", if r.is_ok() { "added" } else { "not yet" });
            self.buttons_added = r.is_ok();
        }
    }

    /// After Windows' shell started again, or made the taskbar button: the
    /// tray icon and the buttons are put there anew.
    pub fn renew(&mut self) {
        if self.tray_on {
            self.set_tray(false);
            self.set_tray(true);
        }
        let had = std::mem::take(&mut self.buttons_added);
        self.show_buttons(self.playing);
        // "already there" is not a reason to try again on every tick
        self.buttons_added |= had;
    }
}

impl Drop for Shell {
    fn drop(&mut self) {
        self.set_tray(false);
        unsafe {
            for i in self.icons {
                DestroyIcon(i);
            }
            DestroyWindow(self.hwnd as HWND);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signs_point_the_right_way() {
        // play: wide at the left, a point at the right
        assert!(inside(Glyph::Play, 0.3, 0.3) && !inside(Glyph::Play, 0.75, 0.3));
        assert!(inside(Glyph::Play, 0.75, 0.5));
        // pause: two bars with a gap
        assert!(inside(Glyph::Pause, 0.3, 0.5) && inside(Glyph::Pause, 0.7, 0.5) && !inside(Glyph::Pause, 0.5, 0.5));
        // next has its bar at the right, previous at the left
        assert!(inside(Glyph::Next, 0.75, 0.22) && !inside(Glyph::Next, 0.25, 0.22));
        assert!(inside(Glyph::Prev, 0.25, 0.22) && !inside(Glyph::Prev, 0.75, 0.22));
    }
}
