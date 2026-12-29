use std::fmt;

#[derive(Debug, Clone)]
pub struct DadError {
    pub message: String,
    pub line: usize,
    pub column: usize,
    /// مقتطف السطر الذي وقع فيه الخطأ (للعرض فقط).
    pub context: String,
}

impl DadError {
    pub fn new(message: impl Into<String>, line: usize, column: usize) -> Self {
        Self { message: message.into(), line, column, context: String::new() }
    }
    pub fn runtime(message: impl Into<String>) -> Self { Self::new(message, 0, 0) }
    /// يرفق سطر الكود مع علامة عند العمود، إن لم يكن مرفقاً من قبل.
    pub fn attach(mut self, source: &str, file: &str, line: usize, column: usize) -> Self {
        if !self.context.is_empty() || line == 0 { return self; }
        let Some(text) = source.lines().nth(line - 1) else { return self };
        let at = column.saturating_sub(1);
        let marked: String = text.chars().take(at).chain("»".chars()).chain(text.chars().skip(at)).collect();
        // التشكيل لا يشغل عرضاً في الطرفية، فلا نحسبه في المسافة.
        let pad: String = text.chars().take(at).filter(|c| !('\u{64B}'..='\u{65F}').contains(c)).map(|c| if c == '\t' { '\t' } else { ' ' }).collect();
        let place = if file.is_empty() { format!("السطر {line}") } else { format!("{file}، السطر {line}") };
        self.context = format!("\n  --> {place}، العمود {column}\n  | {marked}\n  | {pad}^");
        self
    }
}

impl fmt::Display for DadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (head, trace) = match self.message.find("\nتتبع الاستدعاءات") { Some(i) => self.message.split_at(i), None => (self.message.as_str(), "") };
        if self.line == 0 { write!(f, "خطأ وقت التشغيل: {head}")?; }
        else { write!(f, "خطأ في السطر {}، العمود {}: {head}", self.line, self.column)?; }
        write!(f, "{}{trace}", self.context)
    }
}
impl std::error::Error for DadError {}
pub type DadResult<T> = Result<T, DadError>;
