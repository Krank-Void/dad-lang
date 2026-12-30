//! خلفية لينكس (X11): نافذة أصلية، ورسم الحروف عبر Pango حتى يتشكل العربي صح.
#![allow(non_snake_case, clippy::too_many_arguments)]

use super::{with_state, Align, Event, Item};
use crate::error::{DadError, DadResult};
use crate::vm::Value;
use std::cell::RefCell;
use std::ffi::{c_char, c_int, c_uint, c_ulong, c_void, CString};

type Display = c_void;
type Window = c_ulong;
type Gc = *mut c_void;
type Visual = c_void;
type XImage = c_void;
type PangoLayout = c_void;
type PangoFontDescription = c_void;
type CairoSurface = c_void;
type Cairo = c_void;
type GObject = c_void;

#[repr(C)]
struct XButtonEvent {
    kind: c_int,
    serial: c_ulong,
    send_event: c_int,
    display: *mut Display,
    window: Window,
    root: Window,
    subwindow: Window,
    time: c_ulong,
    x: c_int,
    y: c_int,
    x_root: c_int,
    y_root: c_int,
    state: c_uint,
    button: c_uint,
    same_screen: c_int,
}

#[link(name = "X11")]
extern "C" {
    fn XOpenDisplay(name: *const c_char) -> *mut Display;
    fn XDefaultScreen(dpy: *mut Display) -> c_int;
    fn XRootWindow(dpy: *mut Display, screen: c_int) -> Window;
    fn XDefaultVisual(dpy: *mut Display, screen: c_int) -> *mut Visual;
    fn XDefaultDepth(dpy: *mut Display, screen: c_int) -> c_int;
    fn XCreateSimpleWindow(dpy: *mut Display, parent: Window, x: c_int, y: c_int, w: c_uint, h: c_uint,
        border: c_uint, border_pixel: c_ulong, background: c_ulong) -> Window;
    fn XStoreName(dpy: *mut Display, win: Window, name: *const c_char) -> c_int;
    fn XSelectInput(dpy: *mut Display, win: Window, mask: c_ulong) -> c_int;
    fn XMapWindow(dpy: *mut Display, win: Window) -> c_int;
    fn XFlush(dpy: *mut Display) -> c_int;
    fn XPending(dpy: *mut Display) -> c_int;
    fn XNextEvent(dpy: *mut Display, event: *mut c_void) -> c_int;
    fn XDestroyWindow(dpy: *mut Display, win: Window) -> c_int;
    fn XCloseDisplay(dpy: *mut Display) -> c_int;
    fn XCreateGC(dpy: *mut Display, drawable: Window, mask: c_ulong, values: *mut c_void) -> Gc;
    fn XCreateImage(dpy: *mut Display, visual: *mut Visual, depth: c_uint, format: c_int, offset: c_int,
        data: *mut c_char, width: c_uint, height: c_uint, bitmap_pad: c_int, bytes_per_line: c_int) -> *mut XImage;
    fn XPutImage(dpy: *mut Display, drawable: Window, gc: Gc, image: *mut XImage,
        src_x: c_int, src_y: c_int, dest_x: c_int, dest_y: c_int, w: c_uint, h: c_uint) -> c_int;
}

#[link(name = "cairo")]
extern "C" {
    fn cairo_image_surface_create(format: c_int, width: c_int, height: c_int) -> *mut CairoSurface;
    fn cairo_create(surface: *mut CairoSurface) -> *mut Cairo;
    fn cairo_destroy(cr: *mut Cairo) -> c_void;
    fn cairo_surface_destroy(surface: *mut CairoSurface) -> c_void;
    fn cairo_surface_flush(surface: *mut CairoSurface) -> c_void;
    fn cairo_image_surface_get_data(surface: *mut CairoSurface) -> *mut u8;
    fn cairo_image_surface_get_stride(surface: *mut CairoSurface) -> c_int;
    fn cairo_set_source_rgba(cr: *mut Cairo, r: f64, g: f64, b: f64, a: f64) -> c_void;
    fn cairo_move_to(cr: *mut Cairo, x: f64, y: f64) -> c_void;
    fn cairo_paint(cr: *mut Cairo) -> c_void;
}

#[link(name = "pangocairo-1.0")]
extern "C" {
    fn pango_cairo_create_layout(cr: *mut Cairo) -> *mut PangoLayout;
    fn pango_cairo_show_layout(cr: *mut Cairo, layout: *mut PangoLayout) -> c_void;
    fn pango_cairo_update_layout(cr: *mut Cairo, layout: *mut PangoLayout) -> c_void;
}

#[link(name = "pango-1.0")]
extern "C" {
    fn pango_layout_set_text(layout: *mut PangoLayout, text: *const c_char, length: c_int) -> c_void;
    fn pango_layout_set_font_description(layout: *mut PangoLayout, desc: *const PangoFontDescription) -> c_void;
    fn pango_layout_get_pixel_size(layout: *mut PangoLayout, width: *mut c_int, height: *mut c_int) -> c_void;
    fn pango_font_description_from_string(text: *const c_char) -> *mut PangoFontDescription;
    fn pango_font_description_free(desc: *mut PangoFontDescription) -> c_void;
}

#[link(name = "gobject-2.0")]
extern "C" {
    fn g_object_unref(obj: *mut GObject) -> c_void;
}

const BUTTON_PRESS_MASK: c_ulong = 1 << 2;
const KEY_PRESS_MASK: c_ulong = 1 << 0;
const EXPOSURE_MASK: c_ulong = 1 << 15;
const STRUCTURE_NOTIFY_MASK: c_ulong = 1 << 17;
const ZPIXMAP: c_int = 2;
const CAIRO_FORMAT_ARGB32: c_int = 0;
const EVENT_BUTTON_PRESS: c_int = 4;
const EVENT_EXPOSE: c_int = 12;
const EVENT_KEY_PRESS: c_int = 2;

pub struct Backend {
    display: *mut Display,
    window: Window,
    gc: Gc,
    image: *mut XImage,
    buffer: Vec<u8>,
    width: u32,
    height: u32,
}

thread_local! {
    static WINDOW: RefCell<Option<Backend>> = RefCell::new(None);
}

fn c_string(text: &str) -> CString {
    CString::new(text.replace('\0', "")).unwrap_or_default()
}

fn create_window(title: &str, width: u32, height: u32) -> DadResult<Backend> {
    unsafe {
        let display = XOpenDisplay(std::ptr::null());
        if display.is_null() {
            return Err(DadError::runtime("تعذر الاتصال بخادم العرض (X11). شغّل التطبيق داخل جلسة رسومية."));
        }
        let screen = XDefaultScreen(display);
        let root = XRootWindow(display, screen);
        let window = XCreateSimpleWindow(display, root, 120, 80, width, height, 0, 0, 0);
        let title_c = c_string(title);
        XStoreName(display, window, title_c.as_ptr());
        XSelectInput(display, window, BUTTON_PRESS_MASK | EXPOSURE_MASK | STRUCTURE_NOTIFY_MASK | KEY_PRESS_MASK);
        XMapWindow(display, window);
        XFlush(display);
        let gc = XCreateGC(display, window, 0, std::ptr::null_mut());
        let depth = XDefaultDepth(display, screen) as c_uint;
        let visual = XDefaultVisual(display, screen);
        let mut buffer = vec![0u8; (width * height * 4) as usize];
        let image = XCreateImage(
            display, visual, depth, ZPIXMAP, 0,
            buffer.as_mut_ptr() as *mut c_char, width, height, 32, (width * 4) as c_int,
        );
        if image.is_null() {
            return Err(DadError::runtime("تعذر تجهيز ذاكرة الصورة"));
        }
        Ok(Backend { display, window, gc, image, buffer, width, height })
    }
}

fn blend_text(backend: &mut Backend, state: &mut super::GuiState, texts: &[Item]) {
    for item in texts {
        if let Item::Text { x, y, w, text, size, color, align } = item {
            let surface_w = if *w > 0.0 { *w as i32 } else { backend.width as i32 };
            let surface_h = (*size * 2.2) as i32;
            if surface_w <= 0 || surface_h <= 0 {
                continue;
            }
            unsafe {
                let surface = cairo_image_surface_create(CAIRO_FORMAT_ARGB32, surface_w, surface_h);
                let cr = cairo_create(surface);
                let layout = pango_cairo_create_layout(cr);
                let font = c_string(&format!("Sans {}", *size as i32));
                let desc = pango_font_description_from_string(font.as_ptr());
                pango_layout_set_font_description(layout, desc);
                pango_font_description_free(desc);
                let body = c_string(text);
                pango_layout_set_text(layout, body.as_ptr(), -1);
                let mut text_w: c_int = 0;
                let mut text_h: c_int = 0;
                pango_layout_get_pixel_size(layout, &mut text_w, &mut text_h);
                let offset_x = match align {
                    Align::Right => (surface_w - text_w).max(0) as f64,
                    Align::Center => ((surface_w - text_w) / 2).max(0) as f64,
                    Align::Left => 0.0,
                };
                cairo_set_source_rgba(
                    cr,
                    color.r as f64 / 255.0,
                    color.g as f64 / 255.0,
                    color.b as f64 / 255.0,
                    color.a as f64 / 255.0,
                );
                let offset_y = ((surface_h - text_h) / 2).max(0) as f64;
                cairo_move_to(cr, offset_x, offset_y);
                pango_cairo_update_layout(cr, layout);
                pango_cairo_show_layout(cr, layout);
                cairo_surface_flush(surface);
                let data = cairo_image_surface_get_data(surface);
                let stride = cairo_image_surface_get_stride(surface);
                for row in 0..surface_h {
                    for col in 0..surface_w {
                        let src = data.offset((row * stride + col * 4) as isize);
                        let a = *src.add(3) as f32 / 255.0;
                        if a <= 0.0 {
                            continue;
                        }
                        let target_x = *x as i32 + col;
                        let target_y = *y as i32 + row;
                        if target_x < 0 || target_y < 0 || target_x >= backend.width as i32 || target_y >= backend.height as i32 {
                            continue;
                        }
                        let index = ((target_y as usize * backend.width as usize) + target_x as usize) * 4;
                        let dst = &mut state.canvas.pixels[index..index + 4];
                        let dst_a = dst[3] as f32 / 255.0;
                        let out_a = a + dst_a * (1.0 - a);
                        if out_a <= 0.0 {
                            continue;
                        }
                        let src_r = *src.add(2) as f32;
                        let src_g = *src.add(1) as f32;
                        let src_b = *src as f32;
                        let mix = |s: f32, d: f32| ((s * a + d * dst_a * (1.0 - a)) / out_a).clamp(0.0, 255.0) as u8;
                        dst[0] = mix(src_r, dst[0] as f32);
                        dst[1] = mix(src_g, dst[1] as f32);
                        dst[2] = mix(src_b, dst[2] as f32);
                        dst[3] = (out_a * 255.0) as u8;
                    }
                }
                g_object_unref(layout as *mut GObject);
                cairo_destroy(cr);
                cairo_surface_destroy(surface);
            }
        }
    }
}

fn push_to_window(backend: &mut Backend, state: &super::GuiState) {
    let count = (backend.width as usize * backend.height as usize).min(state.canvas.pixels.len() / 4);
    for i in 0..count {
        let s = i * 4;
        backend.buffer[s] = state.canvas.pixels[s + 2];
        backend.buffer[s + 1] = state.canvas.pixels[s + 1];
        backend.buffer[s + 2] = state.canvas.pixels[s];
        backend.buffer[s + 3] = 0;
    }
    unsafe {
        XPutImage(backend.display, backend.window, backend.gc, backend.image, 0, 0, 0, 0, backend.width, backend.height);
        XFlush(backend.display);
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
    let taken = WINDOW.with(|w| w.borrow_mut().take());
    if let Some(mut backend) = taken {
        with_state(|state| {
            blend_text(&mut backend, state, &texts);
            push_to_window(&mut backend, state);
        });
        WINDOW.with(|w| *w.borrow_mut() = Some(backend));
    }
    Ok(Value::Null)
}

pub fn next_event() -> DadResult<Event> {
    loop {
        let pending = with_state(|state| if state.events.is_empty() { None } else { Some(state.events.remove(0)) });
        if let Some(event) = pending {
            return Ok(event);
        }
        let display = WINDOW.with(|w| w.borrow().as_ref().map(|b| b.display));
        let Some(display) = display else {
            return Ok(Event { kind: "إغلاق", id: String::new(), x: 0.0, y: 0.0 });
        };
        unsafe {
            if XPending(display) == 0 {
                std::thread::sleep(std::time::Duration::from_millis(8));
                continue;
            }
            let mut raw = [0u8; 192];
            XNextEvent(display, raw.as_mut_ptr() as *mut c_void);
            let kind = *(raw.as_ptr() as *const c_int);
            match kind {
                EVENT_BUTTON_PRESS => {
                    let event = &*(raw.as_ptr() as *const XButtonEvent);
                    let (x, y) = (event.x as f32, event.y as f32);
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
                }
                EVENT_KEY_PRESS => {
                    with_state(|state| {
                        state.events.push(Event { kind: "إغلاق", id: String::new(), x: 0.0, y: 0.0 });
                        state.closed = true;
                    });
                    return Ok(Event { kind: "إغلاق", id: String::new(), x: 0.0, y: 0.0 });
                }
                _ => {}
            }
        }
    }
}

pub fn close() {
    WINDOW.with(|w| {
        if let Some(backend) = w.borrow_mut().take() {
            unsafe {
                XDestroyWindow(backend.display, backend.window);
                XCloseDisplay(backend.display);
            }
        }
    });
    with_state(|state| state.closed = true);
}
