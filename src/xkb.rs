// Just enough of libxkbcommon to turn key presses into text, dead keys included.
use std::ffi::{c_char, c_int, CStr, CString};
use std::os::fd::{AsRawFd, OwnedFd};
use std::ptr::null_mut;

#[repr(C)]
pub struct Context([u8; 0]);
#[repr(C)]
pub struct Keymap([u8; 0]);
#[repr(C)]
pub struct State([u8; 0]);
#[repr(C)]
pub struct Table([u8; 0]);
#[repr(C)]
pub struct Compose([u8; 0]);

#[link(name = "xkbcommon")]
extern "C" {
    fn xkb_context_new(flags: c_int) -> *mut Context;
    fn xkb_context_unref(ctx: *mut Context);
    fn xkb_keymap_new_from_buffer(ctx: *mut Context, buf: *const c_char, len: usize, format: c_int, flags: c_int) -> *mut Keymap;
    fn xkb_keymap_unref(keymap: *mut Keymap);
    fn xkb_keymap_key_repeats(keymap: *mut Keymap, key: u32) -> c_int;
    fn xkb_state_new(keymap: *mut Keymap) -> *mut State;
    fn xkb_state_unref(state: *mut State);
    fn xkb_state_update_mask(state: *mut State, depressed: u32, latched: u32, locked: u32, a: u32, b: u32, group: u32) -> c_int;
    fn xkb_state_key_get_one_sym(state: *mut State, key: u32) -> u32;
    fn xkb_state_key_get_utf8(state: *mut State, key: u32, buf: *mut c_char, size: usize) -> c_int;
    fn xkb_state_mod_name_is_active(state: *mut State, name: *const c_char, kind: c_int) -> c_int;
    fn xkb_keysym_to_lower(sym: u32) -> u32;
    fn xkb_compose_table_new_from_locale(ctx: *mut Context, locale: *const c_char, flags: c_int) -> *mut Table;
    fn xkb_compose_table_unref(table: *mut Table);
    fn xkb_compose_state_new(table: *mut Table, flags: c_int) -> *mut Compose;
    fn xkb_compose_state_unref(state: *mut Compose);
    fn xkb_compose_state_feed(state: *mut Compose, sym: u32) -> c_int;
    fn xkb_compose_state_get_status(state: *mut Compose) -> c_int;
    fn xkb_compose_state_get_utf8(state: *mut Compose, buf: *mut c_char, size: usize) -> c_int;
    fn xkb_compose_state_reset(state: *mut Compose);
}

const FORMAT_TEXT_V1: c_int = 1;
const MODS_DEPRESSED: c_int = 1;
const FEED_ACCEPTED: c_int = 1;
const COMPOSING: c_int = 1;
const COMPOSED: c_int = 2;
const CANCELLED: c_int = 3;

pub const SHIFT: &CStr = c"Shift";
pub const CTRL: &CStr = c"Control";

pub struct Press {
    /// 0 when a dead key swallowed the press.
    pub sym: u32,
    pub text: String,
}

pub struct Keys {
    ctx: *mut Context,
    keymap: *mut Keymap,
    state: *mut State,
    table: *mut Table,
    compose: *mut Compose,
}

fn utf8(fill: impl FnOnce(*mut c_char, usize) -> c_int) -> String {
    let mut buf = [0u8; 64];
    let n = fill(buf.as_mut_ptr().cast(), buf.len());
    if n <= 0 {
        return String::new();
    }
    String::from_utf8_lossy(&buf[..(n as usize).min(buf.len() - 1)]).into_owned()
}

pub fn lower(sym: u32) -> u32 {
    unsafe { xkb_keysym_to_lower(sym) }
}

impl Keys {
    pub fn new() -> Option<Keys> {
        let ctx = unsafe { xkb_context_new(0) };
        (!ctx.is_null()).then_some(Keys { ctx, keymap: null_mut(), state: null_mut(), table: null_mut(), compose: null_mut() })
    }

    pub fn set_keymap(&mut self, fd: OwnedFd, size: u32) {
        let size = size as usize;
        let map = unsafe { libc::mmap(null_mut(), size, libc::PROT_READ, libc::MAP_PRIVATE, fd.as_raw_fd(), 0) };
        if map == libc::MAP_FAILED {
            return;
        }
        let len = unsafe { libc::strnlen(map.cast(), size) };
        let keymap = unsafe { xkb_keymap_new_from_buffer(self.ctx, map.cast(), len, FORMAT_TEXT_V1, 0) };
        unsafe { libc::munmap(map, size) };
        if keymap.is_null() {
            return;
        }
        let state = unsafe { xkb_state_new(keymap) };
        if state.is_null() {
            unsafe { xkb_keymap_unref(keymap) };
            return;
        }
        self.forget_keymap();
        self.keymap = keymap;
        self.state = state;
    }

    fn forget_keymap(&mut self) {
        unsafe {
            if !self.state.is_null() {
                xkb_state_unref(self.state);
            }
            if !self.keymap.is_null() {
                xkb_keymap_unref(self.keymap);
            }
        }
        self.state = null_mut();
        self.keymap = null_mut();
    }

    pub fn modifiers(&mut self, depressed: u32, latched: u32, locked: u32, group: u32) {
        if !self.state.is_null() {
            unsafe { xkb_state_update_mask(self.state, depressed, latched, locked, 0, 0, group) };
        }
    }

    /// Physically held down, not caps lock.
    pub fn held(&self, name: &CStr) -> bool {
        !self.state.is_null() && unsafe { xkb_state_mod_name_is_active(self.state, name.as_ptr(), MODS_DEPRESSED) } > 0
    }

    pub fn repeats(&self, key: u32) -> bool {
        !self.keymap.is_null() && unsafe { xkb_keymap_key_repeats(self.keymap, key + 8) } != 0
    }

    // the compose table takes a few milliseconds to read: only once a dead key shows up
    fn load_compose(&mut self) {
        let locale = ["LC_ALL", "LC_CTYPE", "LANG"]
            .iter()
            .find_map(|v| std::env::var(v).ok().filter(|s| !s.is_empty()))
            .unwrap_or_else(|| "C".into());
        let Ok(locale) = CString::new(locale) else { return };
        let table = unsafe { xkb_compose_table_new_from_locale(self.ctx, locale.as_ptr(), 0) };
        if table.is_null() {
            return;
        }
        let compose = unsafe { xkb_compose_state_new(table, 0) };
        if compose.is_null() {
            unsafe { xkb_compose_table_unref(table) };
            return;
        }
        self.table = table;
        self.compose = compose;
    }

    pub fn press(&mut self, key: u32) -> Press {
        if self.state.is_null() {
            return Press { sym: 0, text: String::new() };
        }
        let code = key + 8;
        let sym = unsafe { xkb_state_key_get_one_sym(self.state, code) };
        if self.compose.is_null() && (0xfe50..=0xfe93).contains(&sym) {
            self.load_compose();
        }
        let swallowed = Press { sym: 0, text: String::new() };
        if !self.compose.is_null() && unsafe { xkb_compose_state_feed(self.compose, sym) } == FEED_ACCEPTED {
            match unsafe { xkb_compose_state_get_status(self.compose) } {
                COMPOSING => return swallowed,
                COMPOSED => {
                    let compose = self.compose;
                    let text = utf8(|b, n| unsafe { xkb_compose_state_get_utf8(compose, b, n) });
                    unsafe { xkb_compose_state_reset(compose) };
                    return Press { sym: 0, text };
                }
                CANCELLED => {
                    unsafe { xkb_compose_state_reset(self.compose) };
                    return swallowed;
                }
                _ => {}
            }
        }
        let state = self.state;
        Press { sym, text: utf8(|b, n| unsafe { xkb_state_key_get_utf8(state, code, b, n) }) }
    }
}

impl Drop for Keys {
    fn drop(&mut self) {
        self.forget_keymap();
        unsafe {
            if !self.compose.is_null() {
                xkb_compose_state_unref(self.compose);
            }
            if !self.table.is_null() {
                xkb_compose_table_unref(self.table);
            }
            xkb_context_unref(self.ctx);
        }
    }
}
