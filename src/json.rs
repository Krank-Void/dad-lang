//! تحويل بين قيم الضاد وصيغة JSON بدون أي اعتمادية خارجية.

use crate::error::{DadError, DadResult};
use crate::vm::Value;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

struct Reader {
    chars: Vec<char>,
    pos: usize,
    depth: usize,
}

const MAX_DEPTH: usize = 256;

impl Reader {
    fn error<T>(&self, message: &str) -> DadResult<T> {
        Err(DadError::runtime(format!("{message} (عند المحرف {})", self.pos + 1)))
    }
    fn peek(&self) -> Option<char> { self.chars.get(self.pos).copied() }
    fn next(&mut self) -> Option<char> { let c = self.peek(); if c.is_some() { self.pos += 1; } c }
    fn skip_space(&mut self) { while matches!(self.peek(), Some(' ') | Some('\t') | Some('\n') | Some('\r')) { self.pos += 1; } }
    fn expect(&mut self, c: char) -> DadResult<()> {
        if self.next() == Some(c) { Ok(()) } else { self.error(&format!("توقعت المحرف '{c}' في JSON")) }
    }
    fn literal(&mut self, word: &str) -> DadResult<()> {
        for expected in word.chars() {
            if self.next() != Some(expected) { return self.error(&format!("قيمة JSON غير صحيحة، توقعت '{word}'")); }
        }
        Ok(())
    }
    fn value(&mut self) -> DadResult<Value> {
        self.skip_space();
        match self.peek() {
            Some(c @ ('{' | '[')) => {
                if self.depth >= MAX_DEPTH { return self.error("JSON متداخل أكثر من اللازم (الحد 256)"); }
                self.depth += 1;
                let v = if c == '{' { self.object() } else { self.array() };
                self.depth -= 1;
                v
            }
            Some('"') => Ok(Value::String(self.string()?)),
            Some('t') => { self.literal("true")?; Ok(Value::Bool(true)) }
            Some('f') => { self.literal("false")?; Ok(Value::Bool(false)) }
            Some('n') => { self.literal("null")?; Ok(Value::Null) }
            Some(c) if c == '-' || c.is_ascii_digit() => self.number(),
            Some(_) => self.error("قيمة JSON غير متوقعة"),
            None => self.error("نص JSON غير مكتمل"),
        }
    }
    fn object(&mut self) -> DadResult<Value> {
        self.expect('{')?;
        let mut map = HashMap::new();
        self.skip_space();
        if self.peek() == Some('}') { self.pos += 1; return Ok(Value::Map(Rc::new(RefCell::new(map)))); }
        loop {
            self.skip_space();
            let key = self.string()?;
            self.skip_space();
            self.expect(':')?;
            let value = self.value()?;
            map.insert(key, value);
            self.skip_space();
            match self.next() {
                Some(',') => continue,
                Some('}') => break,
                _ => return self.error("توقعت ',' أو '}' داخل كائن JSON"),
            }
        }
        Ok(Value::Map(Rc::new(RefCell::new(map))))
    }
    fn array(&mut self) -> DadResult<Value> {
        self.expect('[')?;
        let mut items = Vec::new();
        self.skip_space();
        if self.peek() == Some(']') { self.pos += 1; return Ok(Value::Array(Rc::new(RefCell::new(items)))); }
        loop {
            items.push(self.value()?);
            self.skip_space();
            match self.next() {
                Some(',') => continue,
                Some(']') => break,
                _ => return self.error("توقعت ',' أو ']' داخل مصفوفة JSON"),
            }
        }
        Ok(Value::Array(Rc::new(RefCell::new(items))))
    }
    fn string(&mut self) -> DadResult<String> {
        self.expect('"')?;
        let mut out = String::new();
        loop {
            match self.next() {
                Some('"') => return Ok(out),
                Some('\\') => {
                    let escape = self.next().ok_or_else(|| DadError::runtime("نص JSON غير مكتمل بعد الشرطة المائلة"))?;
                    match escape {
                        '"' => out.push('"'),
                        '\\' => out.push('\\'),
                        '/' => out.push('/'),
                        'b' => out.push('\u{8}'),
                        'f' => out.push('\u{c}'),
                        'n' => out.push('\n'),
                        'r' => out.push('\r'),
                        't' => out.push('\t'),
                        'u' => {
                            let mut code = 0u32;
                            for _ in 0..4 {
                                let digit = self.next().ok_or_else(|| DadError::runtime("رمز Unicode غير مكتمل في JSON"))?;
                                let value = digit.to_digit(16).ok_or_else(|| DadError::runtime(format!("رمز Unicode غير صالح في JSON: '{digit}'")))?;
                                code = code * 16 + value;
                            }
                            let ch = char::from_u32(code).ok_or_else(|| DadError::runtime("رمز Unicode خارج النطاق في JSON"))?;
                            out.push(ch);
                        }
                        other => return self.error(&format!("هروب غير معروف في JSON: '\\{other}'")),
                    }
                }
                Some(c) => out.push(c),
                None => return self.error("نص JSON غير مكتمل داخل نص"),
            }
        }
    }
    fn number(&mut self) -> DadResult<Value> {
        let start = self.pos;
        if self.peek() == Some('-') { self.pos += 1; }
        while matches!(self.peek(), Some(c) if c.is_ascii_digit()) { self.pos += 1; }
        if self.peek() == Some('.') { self.pos += 1; while matches!(self.peek(), Some(c) if c.is_ascii_digit()) { self.pos += 1; } }
        if matches!(self.peek(), Some('e') | Some('E')) {
            self.pos += 1;
            if matches!(self.peek(), Some('+') | Some('-')) { self.pos += 1; }
            while matches!(self.peek(), Some(c) if c.is_ascii_digit()) { self.pos += 1; }
        }
        let text: String = self.chars[start..self.pos].iter().collect();
        let value = text.parse::<f64>().map_err(|_| DadError::runtime(format!("رقم JSON غير صالح: '{text}'")))?;
        if !value.is_finite() { return self.error("رقم JSON خارج النطاق"); }
        Ok(Value::Number(value))
    }
}

pub fn parse(source: &str) -> DadResult<Value> {
    let mut reader = Reader { chars: source.chars().collect(), pos: 0, depth: 0 };
    let value = reader.value()?;
    reader.skip_space();
    if reader.pos != reader.chars.len() { return reader.error("يوجد نص زائد بعد نهاية JSON"); }
    Ok(value)
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn number_text(value: f64) -> DadResult<String> {
    if !value.is_finite() { return Err(DadError::runtime("لا يمكن تحويل قيمة غير محدودة إلى JSON")); }
    if value.fract() == 0.0 && value.abs() < 1e15 { Ok(format!("{}", value as i64)) } else { Ok(format!("{value}")) }
}

fn write_value(value: &Value, indent: Option<usize>, depth: usize, out: &mut String) -> DadResult<()> {
    let pad = |depth: usize| -> String { match indent { Some(step) => "\n".to_string() + &" ".repeat(step * depth), None => String::new() } };
    if depth > MAX_DEPTH { return Err(DadError::runtime("لا يمكن تحويل القيمة إلى JSON: متداخلة جداً أو تحتوي نفسها")); }
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => out.push_str(&number_text(*n)?),
        Value::String(s) => { out.push('"'); out.push_str(&escape(s)); out.push('"'); }
        Value::Array(items) => {
            let items = items.borrow();
            if items.is_empty() { out.push_str("[]"); return Ok(()); }
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 { out.push(','); }
                out.push_str(&pad(depth + 1));
                write_value(item, indent, depth + 1, out)?;
            }
            out.push_str(&pad(depth));
            out.push(']');
        }
        Value::Map(map) => {
            let map = map.borrow();
            if map.is_empty() { out.push_str("{}"); return Ok(()); }
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            out.push('{');
            for (index, key) in keys.iter().enumerate() {
                if index > 0 { out.push(','); }
                out.push_str(&pad(depth + 1));
                out.push('"');
                out.push_str(&escape(key));
                out.push_str("\":");
                if indent.is_some() { out.push(' '); }
                write_value(&map[*key], indent, depth + 1, out)?;
            }
            out.push_str(&pad(depth));
            out.push('}');
        }
        other => return Err(DadError::runtime(format!("لا يمكن تحويل {} إلى JSON", other.stringify()))),
    }
    Ok(())
}

pub fn stringify(value: &Value, pretty: bool) -> DadResult<String> {
    let mut out = String::new();
    write_value(value, if pretty { Some(2) } else { None }, 0, &mut out)?;
    Ok(out)
}
