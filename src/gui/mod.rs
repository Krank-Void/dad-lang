//! واجهات الضاد: قائمة رسم + نافذة أصلية بدون أي مكتبة خارجية.
pub mod canvas;
pub mod png;
#[cfg(windows)]
mod windows;
#[cfg(target_os = "linux")]
mod linux;

#[cfg(windows)]
use windows as backend;
#[cfg(target_os = "linux")]
use linux as backend;

use crate::error::{DadError, DadResult};
use crate::vm::Value;
use canvas::{Canvas, Color};
use std::cell::RefCell;
use std::collections::HashMap;

#[derive(Clone)]
pub enum Item {
    Rect { x: f32, y: f32, w: f32, h: f32, radius: f32, top: Color, bottom: Color },
    Stroke { x: f32, y: f32, w: f32, h: f32, radius: f32, thickness: f32, color: Color },
    Text { x: f32, y: f32, w: f32, text: String, size: f32, color: Color, align: Align },
}

#[derive(Clone, Copy, PartialEq)]
pub enum Align { Right, Center, Left }

pub struct Button {
    pub id: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub label: String,
    pub primary: bool,
}

pub struct Event {
    pub kind: &'static str,
    pub id: String,
    pub x: f32,
    pub y: f32,
}

pub struct GuiState {
    pub title: String,
    pub width: u32,
    pub height: u32,
    pub items: Vec<Item>,
    pub buttons: Vec<Button>,
    pub events: Vec<Event>,
    pub canvas: Canvas,
    pub closed: bool,
    pub opened: bool,
    #[cfg(windows)]
    pub backend: Option<windows::Backend>,
}

impl GuiState {
    fn new() -> Self {
        Self {
            title: String::new(),
            width: 800,
            height: 600,
            items: Vec::new(),
            buttons: Vec::new(),
            events: Vec::new(),
            canvas: Canvas::new(800, 600),
            closed: false,
            opened: false,
            #[cfg(windows)]
            backend: None,
        }
    }

    /// يرسم كل العناصر على اللوحة بالترتيب، والنصوص عبر دالة الرسم الممرَّرة.
    pub fn render(&mut self, mut draw_text: impl FnMut(&mut Canvas, &Item)) {
        self.canvas.resize(self.width as usize, self.height as usize);
        for item in &self.items {
            match item {
                Item::Rect { x, y, w, h, radius, top, bottom } => {
                    self.canvas.rounded_rect(*x, *y, *w, *h, *radius, *top, *bottom)
                }
                Item::Stroke { x, y, w, h, radius, thickness, color } => {
                    self.canvas.rounded_stroke(*x, *y, *w, *h, *radius, *thickness, *color)
                }
                text @ Item::Text { .. } => draw_text(&mut self.canvas, text),
            }
        }
    }
}

thread_local! {
    static STATE: RefCell<GuiState> = RefCell::new(GuiState::new());
}

pub fn with_state<T>(f: impl FnOnce(&mut GuiState) -> T) -> T {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

fn color_arg(value: &Value) -> DadResult<Color> {
    let text = match value {
        Value::String(s) => s.clone(),
        _ => return Err(DadError::runtime("اللون يجب أن يكون نصاً مثل \"#7C3AED\"")),
    };
    let lowered = text.trim().to_lowercase();
    let named = match lowered.as_str() {
        "أبيض" | "white" => Some(Color::rgba(255, 255, 255, 255)),
        "أسود" | "black" => Some(Color::rgba(0, 0, 0, 255)),
        "شفاف" | "transparent" => Some(Color::rgba(0, 0, 0, 0)),
        _ => None,
    };
    if let Some(c) = named {
        return Ok(c);
    }
    Color::from_hex(&lowered).ok_or_else(|| DadError::runtime(format!("لون غير مفهوم: \"{text}\"")))
}

fn number_of(value: &Value, name: &str) -> DadResult<f32> {
    match value {
        Value::Number(n) if n.is_finite() => Ok(*n as f32),
        _ => Err(DadError::runtime(format!("{name} يجب أن يكون رقماً"))),
    }
}

fn text_of(value: &Value) -> DadResult<String> {
    Ok(value.stringify())
}

fn need(args: &[Value], count: usize, name: &str) -> DadResult<()> {
    if args.len() < count {
        return Err(DadError::runtime(format!("{name} تحتاج {count} وسائط على الأقل")));
    }
    Ok(())
}

pub fn open_window(args: Vec<Value>) -> DadResult<Value> {
    need(&args, 3, "افتح_نافذة")?;
    let title = text_of(&args[0])?;
    let width = number_of(&args[1], "العرض")?.max(120.0) as u32;
    let height = number_of(&args[2], "الارتفاع")?.max(80.0) as u32;
    with_state(|state| {
        state.title = title.clone();
        state.width = width;
        state.height = height;
        state.closed = false;
        state.opened = false;
        state.canvas = Canvas::new(width as usize, height as usize);
    });
    Ok(Value::Null)
}

pub fn clear(args: Vec<Value>) -> DadResult<Value> {
    need(&args, 1, "امسح")?;
    let color = color_arg(&args[0])?;
    with_state(|state| {
        state.items.clear();
        state.buttons.clear();
        state.items.push(Item::Rect { x: 0.0, y: 0.0, w: state.width as f32, h: state.height as f32, radius: 0.0, top: color, bottom: color });
    });
    Ok(Value::Null)
}

pub fn rect(args: Vec<Value>) -> DadResult<Value> {
    need(&args, 5, "مستطيل")?;
    let x = number_of(&args[0], "س")?;
    let y = number_of(&args[1], "ص")?;
    let w = number_of(&args[2], "العرض")?;
    let h = number_of(&args[3], "الارتفاع")?;
    let color = color_arg(&args[4])?;
    let radius = if args.len() > 5 { number_of(&args[5], "الزوايا")? } else { 0.0 };
    with_state(|state| state.items.push(Item::Rect { x, y, w, h, radius, top: color, bottom: color }));
    Ok(Value::Null)
}

pub fn gradient_rect(args: Vec<Value>) -> DadResult<Value> {
    need(&args, 6, "مستطيل_متدرج")?;
    let x = number_of(&args[0], "س")?;
    let y = number_of(&args[1], "ص")?;
    let w = number_of(&args[2], "العرض")?;
    let h = number_of(&args[3], "الارتفاع")?;
    let top = color_arg(&args[4])?;
    let bottom = color_arg(&args[5])?;
    let radius = if args.len() > 6 { number_of(&args[6], "الزوايا")? } else { 0.0 };
    with_state(|state| state.items.push(Item::Rect { x, y, w, h, radius, top, bottom }));
    Ok(Value::Null)
}

pub fn frame(args: Vec<Value>) -> DadResult<Value> {
    need(&args, 7, "اطار")?;
    let x = number_of(&args[0], "س")?;
    let y = number_of(&args[1], "ص")?;
    let w = number_of(&args[2], "العرض")?;
    let h = number_of(&args[3], "الارتفاع")?;
    let radius = number_of(&args[4], "الزوايا")?;
    let thickness = number_of(&args[5], "السماكة")?;
    let color = color_arg(&args[6])?;
    with_state(|state| state.items.push(Item::Stroke { x, y, w, h, radius, thickness, color }));
    Ok(Value::Null)
}

pub fn draw_text(args: Vec<Value>) -> DadResult<Value> {
    need(&args, 5, "ارسم_نص")?;
    let x = number_of(&args[0], "س")?;
    let y = number_of(&args[1], "ص")?;
    let body = text_of(&args[2])?;
    let size = number_of(&args[3], "الحجم")?;
    let color = color_arg(&args[4])?;
    let align = match args.get(5).map(|v| v.stringify()) {
        Some(a) if a == "وسط" => Align::Center,
        Some(a) if a == "يسار" => Align::Left,
        _ => Align::Right,
    };
    let width = if args.len() > 6 { number_of(&args[6], "العرض")? } else { 0.0 };
    with_state(|state| state.items.push(Item::Text { x, y, w: width, text: body, size, color, align }));
    Ok(Value::Null)
}

pub fn button(args: Vec<Value>) -> DadResult<Value> {
    need(&args, 6, "زر")?;
    let id = text_of(&args[0])?;
    let x = number_of(&args[1], "س")?;
    let y = number_of(&args[2], "ص")?;
    let w = number_of(&args[3], "العرض")?;
    let h = number_of(&args[4], "الارتفاع")?;
    let label = text_of(&args[5])?;
    let primary = match args.get(6).map(|v| v.stringify()) {
        Some(k) if k == "ثانوي" => false,
        _ => true,
    };
    with_state(|state| {
        let radius = h / 2.0;
        if primary {
            state.items.push(Item::Rect { x, y, w, h, radius, top: Color::rgba(124, 58, 237, 255), bottom: Color::rgba(196, 64, 168, 255) });
        } else {
            state.items.push(Item::Rect { x, y, w, h, radius, top: Color::rgba(255, 255, 255, 26), bottom: Color::rgba(255, 255, 255, 18) });
            state.items.push(Item::Stroke { x, y, w, h, radius, thickness: 2.0, color: Color::rgba(255, 255, 255, 80) });
        }
        let text_color = if primary { Color::rgba(255, 255, 255, 255) } else { Color::rgba(235, 228, 255, 235) };
        state.items.push(Item::Text { x, y: y + h / 2.0 - 10.0, w, text: label.clone(), size: 17.0, color: text_color, align: Align::Center });
        state.buttons.push(Button { id, x, y, w, h, label, primary });
    });
    Ok(Value::Null)
}

fn event_to_value(event: Event) -> Value {
    let mut map = HashMap::new();
    map.insert("نوع".to_string(), Value::String(event.kind.to_string()));
    map.insert("معرف".to_string(), Value::String(event.id));
    map.insert("س".to_string(), Value::Number(event.x as f64));
    map.insert("ص".to_string(), Value::Number(event.y as f64));
    Value::Map(std::rc::Rc::new(RefCell::new(map)))
}

pub fn present(_args: Vec<Value>) -> DadResult<Value> {
    #[cfg(any(windows, target_os = "linux"))]
    {
        return backend::present();
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        with_state(|state| state.render(|canvas, item| {
            if let Item::Text { .. } = item {
                let _ = canvas;
            }
        }));
        Err(DadError::runtime("الواجهات متاحة على ويندوز حالياً؛ استخدم حفظ_صورة لمعاينة الشكل"))
    }
}

pub fn next_event(_args: Vec<Value>) -> DadResult<Value> {
    #[cfg(any(windows, target_os = "linux"))]
    {
        return backend::next_event().map(event_to_value);
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        Err(DadError::runtime("الواجهات متاحة على ويندوز ولينكس حالياً"))
    }
}

pub fn close(_args: Vec<Value>) -> DadResult<Value> {
    #[cfg(any(windows, target_os = "linux"))]
    {
        backend::close();
    }
    Ok(Value::Null)
}

pub fn save_image(args: Vec<Value>) -> DadResult<Value> {
    need(&args, 1, "حفظ_صورة")?;
    let path = text_of(&args[0])?;
    with_state(|state| {
        state.render(|_canvas, _item| {});
        let bytes = png::encode(&state.canvas);
        std::fs::write(&path, bytes).map_err(|e| DadError::runtime(format!("تعذر حفظ الصورة '{path}': {e}")))
    })?;
    Ok(Value::Bool(true))
}

// ---- تسجيل الدوال في الآلة الافتراضية ----
use crate::vm::{HostContext, HostFunctionDoc, NativeFn, Vm};

fn w_open(a: Vec<Value>, _: &mut HostContext) -> DadResult<Value> { open_window(a) }
fn w_clear(a: Vec<Value>, _: &mut HostContext) -> DadResult<Value> { clear(a) }
fn w_rect(a: Vec<Value>, _: &mut HostContext) -> DadResult<Value> { rect(a) }
fn w_gradient(a: Vec<Value>, _: &mut HostContext) -> DadResult<Value> { gradient_rect(a) }
fn w_frame(a: Vec<Value>, _: &mut HostContext) -> DadResult<Value> { frame(a) }
fn w_text(a: Vec<Value>, _: &mut HostContext) -> DadResult<Value> { draw_text(a) }
fn w_button(a: Vec<Value>, _: &mut HostContext) -> DadResult<Value> { button(a) }
fn w_present(a: Vec<Value>, _: &mut HostContext) -> DadResult<Value> { present(a) }
fn w_event(a: Vec<Value>, _: &mut HostContext) -> DadResult<Value> { next_event(a) }
fn w_close(a: Vec<Value>, _: &mut HostContext) -> DadResult<Value> { close(a) }
fn w_save(a: Vec<Value>, _: &mut HostContext) -> DadResult<Value> { save_image(a) }

pub fn install(vm: &mut Vm) {
    let functions: [(&str, &str, &str, &str, NativeFn); 11] = [
        ("افتح_نافذة", "افتح_نافذة(عنوان, عرض, ارتفاع)", "يفتح نافذة جديدة بعنوان وأبعاد محددة.", "افتح_نافذة(\"تجربة\", 800, 600)", w_open),
        ("امسح", "امسح(لون)", "يمسح محتوى الإطار الحالي بلون واحد.", "امسح(\"#120C28\")", w_clear),
        ("مستطيل", "مستطيل(س, ص, عرض, ارتفاع, لون[, زوايا])", "يرسم مستطيلاً بلون واحد وزوايا دائرية اختيارية.", "مستطيل(40, 40, 200, 80, \"#FFFFFF22\", 16)", w_rect),
        ("مستطيل_متدرج", "مستطيل_متدرج(س, ص, عرض, ارتفاع, لون_أعلى, لون_أسفل[, زوايا])", "يرسم مستطيلاً بتدرج لوني من أعلى إلى أسفل.", "مستطيل_متدرج(40, 40, 220, 60, \"#7C3AED\", \"#C440A8\", 30)", w_gradient),
        ("اطار", "اطار(س, ص, عرض, ارتفاع, زوايا, سماكة, لون)", "يرسم إطاراً بزوايا دائرية.", "اطار(40, 40, 200, 80, 16, 2, \"#FFFFFF55\")", w_frame),
        ("ارسم_نص", "ارسم_نص(س, ص, نص, حجم, لون[, محاذاة][, عرض])", "يرسم نصاً؛ المحاذاة: يمين أو وسط أو يسار.", "ارسم_نص(0, 30, \"أهلاً\", 24, \"#FFFFFF\", \"وسط\", 800)", w_text),
        ("زر", "زر(معرف, س, ص, عرض, ارتفاع, نص[, نوع])", "يرسم زراً؛ النوع: أساسي أو ثانوي. يعيد الحدث معرفه عند الضغط.", "زر(\"موافق\", 40, 300, 180, 56, \"موافق\")", w_button),
        ("اعرض", "اعرض()", "يعرض الإطار الحالي على النافذة.", "اعرض()", w_present),
        ("الحدث", "الحدث()", "ينتظر الحدث التالي ويعيده قاموساً فيه نوع ومعرف وس وص.", "متغير هـ = الحدث()", w_event),
        ("أغلق_النافذة", "أغلق_النافذة()", "يغلق النافذة الحالية.", "أغلق_النافذة()", w_close),
        ("حفظ_صورة", "حفظ_صورة(مسار)", "يحفظ الإطار الحالي كصورة PNG بدون فتح نافذة.", "حفظ_صورة(\"shot.png\")", w_save),
    ];
    for (name, signature, description, example, function) in functions {
        vm.define_native_documented(
            HostFunctionDoc { name: name.into(), signature: signature.into(), description: description.into(), example: example.into() },
            function,
        );
    }
}
