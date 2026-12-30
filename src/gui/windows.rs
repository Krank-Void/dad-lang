//! خلفية ويندوز: نافذة أصلية ورسم مباشر على ذاكرة الصورة، بدون أي مكتبة خارجية.
#![allow(non_snake_case, clippy::too_many_arguments)]

use super::{with_state, Align, Event, Item};
use crate::error::{DadError, DadResult};
use crate::vm::Value;
use std::cell::RefCell;
use std::ffi::c_void;

type Hwnd = *mut c_void;
type Hdc = *mut c_void;
type Hinstance = *mut c_void;
type Hbitmap = *mut c_void;
type Hfont = *mut c_void;
type Hcursor = *mut c_void;
type Hbrush = *mut c_void;
type Lresult = isize;
type Wparam = usize;
type Lparam = isize;

#[repr(C)]
struct Point { x: i32, y: i32 }
#[repr(C)]
struct Msg { hwnd: Hwnd, message: u32, wparam: Wparam, lparam: Lparam, time: u32, pt: Point }
#[repr(C)]
struct Rect { left: i32, top: i32, right: i32, bottom: i32 }
#[repr(C)]
struct Size { cx: i32, cy: i32 }
#[repr(C)]
struct WndClassW {
    style: u32,
    lpfn_wnd_proc: Option<unsafe extern "system" fn(Hwnd, u32, Wparam, Lparam) -> Lresult>,
    cb_cls_extra: i32,
    cb_wnd_extra: i32,
    h_instance: Hinstance,
    h_icon: *mut c_void,
    h_cursor: Hcursor,
    hbr_background: Hbrush,
    lpsz_menu_name: *const u16,
    lpsz_class_name: *const u16,
}
#[repr(C)]
struct BitmapInfoHeader {
    bi_size: u32, bi_width: i32, bi_height: i32, bi_planes: u16, bi_bit_count: u16,
    bi_compression: u32, bi_size_image: u32, bi_x_pels: i32, bi_y_pels: i32,
    bi_clr_used: u32, bi_clr_important: u32,
}
#[repr(C)]
struct PaintStruct { hdc: Hdc, f_erase: i32, rc_paint: Rect, f_restore: i32, f_inc_update: i32, rgb_reserved: [u8; 32] }

extern "system" {
    fn GetModuleHandleW(name: *const u16) -> Hinstance;
}

#[link(name = "user32")]
extern "system" {
    fn RegisterClassW(class: *const WndClassW) -> u16;
    fn CreateWindowExW(ex: u32, class: *const u16, title: *const u16, style: u32,
        x: i32, y: i32, w: i32, h: i32, parent: Hwnd, menu: *mut c_void, inst: Hinstance, param: *mut c_void) -> Hwnd;
    fn DefWindowProcW(hwnd: Hwnd, msg: u32, w: Wparam, l: Lparam) -> Lresult;
    fn ShowWindow(hwnd: Hwnd, cmd: i32) -> i32;
    fn UpdateWindow(hwnd: Hwnd) -> i32;
    fn DestroyWindow(hwnd: Hwnd) -> i32;
    fn GetMessageW(msg: *mut Msg, hwnd: Hwnd, min: u32, max: u32) -> i32;
    fn TranslateMessage(msg: *const Msg) -> i32;
    fn DispatchMessageW(msg: *const Msg) -> Lresult;
    fn PostQuitMessage(code: i32);
    fn BeginPaint(hwnd: Hwnd, ps: *mut PaintStruct) -> Hdc;
    fn EndPaint(hwnd: Hwnd, ps: *const PaintStruct) -> i32;
    fn GetDC(hwnd: Hwnd) -> Hdc;
    fn ReleaseDC(hwnd: Hwnd, hdc: Hdc) -> i32;
    fn DrawTextW(hdc: Hdc, text: *const u16, len: i32, rect: *mut Rect, format: u32) -> i32;
    fn LoadCursorW(inst: Hinstance, name: *const u16) -> Hcursor;
    fn SetProcessDPIAware() -> i32;
    fn SetFocus(hwnd: Hwnd) -> Hwnd;
    fn AdjustWindowRect(rect: *mut Rect, style: u32, menu: i32) -> i32;
}

#[link(name = "gdi32")]
extern "system" {
    fn CreateCompatibleDC(hdc: Hdc) -> Hdc;
    fn CreateDIBSection(hdc: Hdc, info: *const BitmapInfoHeader, usage: u32, bits: *mut *mut c_void, section: *mut c_void, offset: u32) -> Hbitmap;
    fn SelectObject(hdc: Hdc, obj: *mut c_void) -> *mut c_void;
    fn DeleteObject(obj: *mut c_void) -> i32;
    fn BitBlt(dst: Hdc, x: i32, y: i32, w: i32, h: i32, src: Hdc, sx: i32, sy: i32, rop: u32) -> i32;
    fn CreateFontW(height: i32, width: i32, esc: i32, orient: i32, weight: i32, italic: u32, underline: u32,
        strike: u32, charset: u32, out_prec: u32, clip_prec: u32, quality: u32, pitch: u32, face: *const u16) -> Hfont;
    fn SetTextColor(hdc: Hdc, color: u32) -> u32;
    fn SetBkMode(hdc: Hdc, mode: i32) -> i32;
    fn GetTextExtentPoint32W(hdc: Hdc, text: *const u16, len: i32, size: *mut Size) -> i32;
}

#[link(name = "usp10")]
extern "system" {
    fn ScriptStringAnalyse(hdc: Hdc, string: *const c_void, c_string: i32, c_glyphs: i32,
        charset: i32, flags: u32, req_width: i32, control: *mut c_void, state: *mut c_void,
        dx: *const i32, tabdef: *mut c_void, in_class: *const u8, ssa: *mut *mut c_void) -> i32;
    fn ScriptStringOut(ssa: *mut c_void, x: i32, y: i32, options: u32, rect: *const Rect,
        min_sel: i32, max_sel: i32, disabled: i32) -> i32;
    fn ScriptString_pSize(ssa: *const c_void) -> *const Size;
    fn ScriptStringFree(ssa: *mut *mut c_void) -> i32;
}

const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
const SW_SHOWNORMAL: i32 = 1;
const CS_HREDRAW: u32 = 0x0002;
const CS_VREDRAW: u32 = 0x0001;
const IDC_ARROW: *const u16 = 32512 as *const u16;
const BI_RGB: u32 = 0;
const DIB_RGB_COLORS: u32 = 0;
const SRCCOPY: u32 = 0x00CC_0020;
const TRANSPARENT: i32 = 1;
const DT_CENTER: u32 = 0x0000_0001;
const DT_VCENTER: u32 = 0x0000_0004;
const DT_SINGLELINE: u32 = 0x0000_0020;
const DT_RIGHT: u32 = 0x0000_0002;
const DT_LEFT: u32 = 0x0000_0000;
const DT_NOPREFIX: u32 = 0x0000_0800;
const SSA_GLYPHS: u32 = 0x0000_0080;
const WM_DESTROY: u32 = 0x0002;
const WM_CLOSE: u32 = 0x0010;
const WM_PAINT: u32 = 0x000F;
const WM_ERASEBKGND: u32 = 0x0014;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_KEYDOWN: u32 = 0x0100;
const VK_ESCAPE: usize = 0x1B;
const FW_NORMAL: i32 = 400;
const DEFAULT_CHARSET: u32 = 1;
const OUT_TT_PRECIS: u32 = 4;
const CLIP_DEFAULT_PRECIS: u32 = 0;
const CLEARTYPE_QUALITY: u32 = 5;
const DEFAULT_PITCH: u32 = 0;
const COLOR_WINDOW: u32 = 5;

#[allow(dead_code)]
pub struct Backend {
    hwnd: Hwnd,
    mem_dc: Hdc,
    dib: Hbitmap,
    bits: *mut u8,
    width: i32,
    height: i32,
}

thread_local! {
    static WINDOW: RefCell<Option<Backend>> = RefCell::new(None);
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe extern "system" fn wndproc(hwnd: Hwnd, msg: u32, wparam: Wparam, lparam: Lparam) -> Lresult {
    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps: PaintStruct = unsafe { std::mem::zeroed() };
            let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
            let dims = WINDOW.with(|w| w.borrow().as_ref().map(|b| (b.mem_dc, b.width, b.height)));
            if let Some((mem_dc, width, height)) = dims {
                unsafe { BitBlt(hdc, 0, 0, width, height, mem_dc, 0, 0, SRCCOPY) };
            }
            unsafe { EndPaint(hwnd, &ps) };
            0
        }
        WM_LBUTTONDOWN => {
            let x = (lparam & 0xFFFF) as i16 as f32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as f32;
            with_state(|state| {
                let hit = state
                    .buttons
                    .iter()
                    .rev()
                    .find(|b| x >= b.x && x <= b.x + b.w && y >= b.y && y <= b.y + b.h)
                    .map(|b| b.id.clone());
                match hit {
                    Some(id) => state.events.push(Event { kind: "ضغط", id, x, y }),
                    None => state.events.push(Event { kind: "ضغط_خلفية", id: String::new(), x, y }),
                }
            });
            0
        }
        WM_KEYDOWN => {
            if wparam == VK_ESCAPE {
                with_state(|state| {
                    state.events.push(Event { kind: "إغلاق", id: String::new(), x: 0.0, y: 0.0 });
                    state.closed = true;
                });
                unsafe { DestroyWindow(hwnd) };
            }
            0
        }
        WM_CLOSE => {
            with_state(|state| {
                state.events.push(Event { kind: "إغلاق", id: String::new(), x: 0.0, y: 0.0 });
                state.closed = true;
            });
            unsafe { DestroyWindow(hwnd) };
            0
        }
        WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn create_window(title: &str, width: u32, height: u32) -> DadResult<Backend> {
    unsafe {
        SetProcessDPIAware();
        let inst = GetModuleHandleW(std::ptr::null());
        let class_name = wide("DadGuiWindow");
        let wc = WndClassW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfn_wnd_proc: Some(wndproc),
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: inst,
            h_icon: std::ptr::null_mut(),
            h_cursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
            hbr_background: (COLOR_WINDOW as usize) as Hbrush,
            lpsz_menu_name: std::ptr::null(),
            lpsz_class_name: class_name.as_ptr(),
        };
        RegisterClassW(&wc);
        let title_wide = wide(title);
        let mut rect = Rect { left: 0, top: 0, right: width as i32, bottom: height as i32 };
        AdjustWindowRect(&mut rect, WS_OVERLAPPEDWINDOW, 0);
        let hwnd = CreateWindowExW(
            0, class_name.as_ptr(), title_wide.as_ptr(), WS_OVERLAPPEDWINDOW,
            140, 90, rect.right - rect.left, rect.bottom - rect.top,
            std::ptr::null_mut(), std::ptr::null_mut(), inst, std::ptr::null_mut(),
        );
        if hwnd.is_null() {
            return Err(DadError::runtime("تعذر إنشاء النافذة"));
        }
        let screen = GetDC(std::ptr::null_mut());
        let mem_dc = CreateCompatibleDC(screen);
        let mut bits: *mut c_void = std::ptr::null_mut();
        let header = BitmapInfoHeader {
            bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
            bi_width: width as i32,
            bi_height: -(height as i32),
            bi_planes: 1,
            bi_bit_count: 32,
            bi_compression: BI_RGB,
            bi_size_image: 0, bi_x_pels: 0, bi_y_pels: 0, bi_clr_used: 0, bi_clr_important: 0,
        };
        let dib = CreateDIBSection(mem_dc, &header, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        if dib.is_null() || bits.is_null() {
            return Err(DadError::runtime("تعذر تجهيز ذاكرة الصورة"));
        }
        SelectObject(mem_dc, dib as *mut c_void);
        ReleaseDC(std::ptr::null_mut(), screen);
        ShowWindow(hwnd, SW_SHOWNORMAL);
        UpdateWindow(hwnd);
        SetFocus(hwnd);
        Ok(Backend { hwnd, mem_dc, dib, bits: bits as *mut u8, width: width as i32, height: height as i32 })
    }
}

fn draw_text_items(backend: &Backend, texts: &[Item]) {
    unsafe {
        SetBkMode(backend.mem_dc, TRANSPARENT);
        for item in texts {
            if let Item::Text { x, y, w, text, size, color, align } = item {
                let face = wide("Segoe UI");
                let font = CreateFontW(
                    -(*size as i32), 0, 0, 0, FW_NORMAL, 0, 0, 0, DEFAULT_CHARSET,
                    OUT_TT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, DEFAULT_PITCH, face.as_ptr(),
                );
                let previous = SelectObject(backend.mem_dc, font as *mut c_void);
                SetTextColor(backend.mem_dc, ((color.b as u32) << 16) | ((color.g as u32) << 8) | color.r as u32);
                let mut rect = if *w > 0.0 {
                    Rect { left: *x as i32, top: *y as i32, right: (*x + *w) as i32, bottom: (*y + *size * 2.0) as i32 }
                } else {
                    Rect { left: 0, top: *y as i32, right: backend.width, bottom: (*y + *size * 2.0) as i32 }
                };
                let format = DT_SINGLELINE | DT_NOPREFIX | DT_VCENTER
                    | match align { Align::Center => DT_CENTER, Align::Left => DT_LEFT, Align::Right => DT_RIGHT };
                let utf16: Vec<u16> = text.encode_utf16().collect();
                draw_text(backend.mem_dc, &utf16, *x as i32, *y as i32, *w, *size, backend.width as f32, align, &mut rect, format);
                SelectObject(backend.mem_dc, previous);
                DeleteObject(font as *mut c_void);
            }
        }
    }
}

unsafe fn draw_text(hdc: Hdc, text: &[u16], x: i32, y: i32, w: f32, size: f32, window_width: f32, align: &Align, rect: &mut Rect, format: u32) {
    let len = text.len() as i32;
    if len == 0 {
        return;
    }
    let glyphs = len + len / 2 + 16;
    let mut ssa: *mut c_void = std::ptr::null_mut();
    let analysed = ScriptStringAnalyse(
        hdc, text.as_ptr() as *const c_void, len, glyphs, -1, SSA_GLYPHS, 0,
        std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null(), std::ptr::null_mut(),
        std::ptr::null(), &mut ssa,
    );
    if analysed != 0 || ssa.is_null() {
        DrawTextW(hdc, text.as_ptr(), len, rect, format);
        return;
    }
    let mut measured = Size { cx: 0, cy: 0 };
    let size_ptr = ScriptString_pSize(ssa);
    if size_ptr.is_null() {
        GetTextExtentPoint32W(hdc, text.as_ptr(), len, &mut measured);
    } else {
        measured = Size { cx: (*size_ptr).cx, cy: (*size_ptr).cy };
    }
    let (cx, cy) = (measured.cx, measured.cy);
    let left = if w > 0.0 { x } else { 0 };
    let span = if w > 0.0 { w } else { window_width };
    let draw_x = match align {
        Align::Left => left,
        Align::Center => left + (span as i32 - cx) / 2,
        Align::Right => left + span as i32 - cx,
    };
    let draw_y = y + ((size * 2.0) as i32 - cy) / 2;
    let drawn = ScriptStringOut(ssa, draw_x, draw_y, 0, std::ptr::null(), 0, 0, 0);
    if drawn != 0 {
        DrawTextW(hdc, text.as_ptr(), len, rect, format);
    }
    ScriptStringFree(&mut ssa);
}

fn copy_canvas_to_dib(backend: &Backend, state: &super::GuiState) {
    let count = (backend.width as usize * backend.height as usize).min(state.canvas.pixels.len() / 4);
    unsafe {
        let dst = std::slice::from_raw_parts_mut(backend.bits, count * 4);
        for i in 0..count {
            let s = i * 4;
            dst[s] = state.canvas.pixels[s + 2];
            dst[s + 1] = state.canvas.pixels[s + 1];
            dst[s + 2] = state.canvas.pixels[s];
            dst[s + 3] = 255;
        }
    }
}

pub fn present() -> DadResult<Value> {
    let exists = WINDOW.with(|w| w.borrow().is_some());
    if !exists {
        let (title, width, height) = with_state(|state| (state.title.clone(), state.width, state.height));
        let backend = create_window(&title, width, height)?;
        WINDOW.with(|w| *w.borrow_mut() = Some(backend));
        with_state(|state| state.opened = true);
    }
    let texts = with_state(|state| {
        state.render(|_canvas, _item| {});
        state.items.iter().filter(|i| matches!(i, Item::Text { .. })).cloned().collect::<Vec<_>>()
    });
    WINDOW.with(|w| {
        if let Some(backend) = w.borrow().as_ref() {
            with_state(|state| copy_canvas_to_dib(backend, state));
            draw_text_items(backend, &texts);
            unsafe {
                let dc = GetDC(backend.hwnd);
                BitBlt(dc, 0, 0, backend.width, backend.height, backend.mem_dc, 0, 0, SRCCOPY);
                ReleaseDC(backend.hwnd, dc);
            }
        }
    });
    Ok(Value::Null)
}

pub fn next_event() -> DadResult<Event> {
    loop {
        let pending = with_state(|state| if state.events.is_empty() { None } else { Some(state.events.remove(0)) });
        if let Some(event) = pending {
            return Ok(event);
        }
        let mut msg: Msg = unsafe { std::mem::zeroed() };
        let result = unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) };
        if result <= 0 {
            return Ok(Event { kind: "إغلاق", id: String::new(), x: 0.0, y: 0.0 });
        }
        unsafe {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

pub fn close() {
    let hwnd = WINDOW.with(|w| w.borrow().as_ref().map(|b| b.hwnd));
    if let Some(hwnd) = hwnd {
        unsafe {
            DestroyWindow(hwnd);
            PostQuitMessage(0);
        }
    }
    WINDOW.with(|w| *w.borrow_mut() = None);
    with_state(|state| state.closed = true);
}
