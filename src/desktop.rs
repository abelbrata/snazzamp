//! Desktop services shared by the AppKit and GTK implementations.
use std::ffi::{c_char, c_void, CStr, CString};
use std::ptr::NonNull;

use crate::gfx::Rect;

unsafe extern "C" {
    fn snazz_cursor(x: *mut i32, y: *mut i32);
    fn snazz_work_area(x: i32, y: i32, rect: *mut i32);
    fn snazz_clipboard() -> *mut c_char;
    fn snazz_clipboard_free(text: *mut c_char);
    fn snazz_menu_new() -> *mut c_void;
    fn snazz_menu_free(menu: *mut c_void);
    fn snazz_menu_append(menu: *mut c_void, label: *const c_char, id: u32, check: i32, sub: *mut c_void);
    fn snazz_menu_show(menu: *mut c_void) -> u32;
}

pub fn cursor_pos() -> (i32, i32) {
    let (mut x, mut y) = (0, 0);
    unsafe { snazz_cursor(&mut x, &mut y) };
    (x, y)
}

pub fn work_area(x: i32, y: i32) -> Rect {
    let mut rect = [0, 0, 1920, 1080];
    unsafe { snazz_work_area(x, y, rect.as_mut_ptr()) };
    Rect::new(rect[0], rect[1], rect[2], rect[3])
}

pub fn clipboard_text() -> Option<String> {
    let ptr = NonNull::new(unsafe { snazz_clipboard() })?;
    let text = unsafe { CStr::from_ptr(ptr.as_ptr()) }.to_string_lossy().into_owned();
    unsafe { snazz_clipboard_free(ptr.as_ptr()) };
    Some(text)
}

pub enum MenuItem<'a> {
    Item(u32, &'a str),
    Check(u32, &'a str, bool),
    Sep,
    Sub(&'a str, Vec<MenuItem<'a>>),
}

struct Menu(NonNull<c_void>);

impl Drop for Menu {
    fn drop(&mut self) {
        unsafe { snazz_menu_free(self.0.as_ptr()) };
    }
}

impl Menu {
    fn build(items: &[MenuItem]) -> Option<Self> {
        let menu = Self(NonNull::new(unsafe { snazz_menu_new() })?);
        for item in items {
            let (label, id, check, sub) = match item {
                MenuItem::Item(id, label) => (Some(*label), *id, -1, None),
                MenuItem::Check(id, label, on) => (Some(*label), *id, i32::from(*on), None),
                MenuItem::Sep => (None, 0, -1, None),
                MenuItem::Sub(label, children) => (Some(*label), 0, -1, Some(Self::build(children)?)),
            };
            let label = label.map(|s| CString::new(s.replace('\0', "").replace('\t', "    ")).unwrap());
            unsafe {
                snazz_menu_append(
                    menu.0.as_ptr(),
                    label.as_ref().map_or(std::ptr::null(), |s| s.as_ptr()),
                    id,
                    check,
                    sub.as_ref().map_or(std::ptr::null_mut(), |m| m.0.as_ptr()),
                );
            }
        }
        Some(menu)
    }
}

pub fn popup_menu(_hwnd: isize, items: &[MenuItem]) -> u32 {
    Menu::build(items).map_or(0, |menu| unsafe { snazz_menu_show(menu.0.as_ptr()) })
}

pub fn square_corners(_hwnd: isize) {}
