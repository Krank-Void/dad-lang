use crate::error::{DadError, DadResult};
use crate::token::{Token, TokenKind};

pub struct Lexer { chars: Vec<char>, current: usize, line: usize, column: usize }
impl Lexer {
    pub fn new(source: &str) -> Self { Self { chars: source.chars().collect(), current: 0, line: 1, column: 1 } }
    fn peek(&self) -> char { self.chars.get(self.current).copied().unwrap_or('\0') }
    fn peek_next(&self) -> char { self.chars.get(self.current + 1).copied().unwrap_or('\0') }
    fn advance(&mut self) -> char { let c = self.peek(); if c != '\0' { self.current += 1; if c == '\n' { self.line += 1; self.column = 1; } else { self.column += 1; } } c }
    fn token(&self, kind: TokenKind, line: usize, col: usize) -> Token { Token::new(kind, line, col) }
    fn digit(c: char) -> Option<char> { match c { '٠'..='٩' => char::from_u32('0' as u32 + c as u32 - '٠' as u32), '۰'..='۹' => char::from_u32('0' as u32 + c as u32 - '۰' as u32), '0'..='9' => Some(c), _ => None } }
    fn ident_start(c: char) -> bool { c == '_' || c.is_alphabetic() }
    fn ident_part(c: char) -> bool { Self::ident_start(c) || c.is_numeric() }
    fn keyword(s: &str) -> TokenKind { match s {
        "استورد" => TokenKind::Import, "حاول" => TokenKind::Try, "امسك" => TokenKind::Catch, "ارم" => TokenKind::Throw, "متغير" => TokenKind::Var, "ثابت" => TokenKind::Const, "دالة" => TokenKind::Fn,
        "ارجع" => TokenKind::Return, "اذا" => TokenKind::If, "والا" => TokenKind::Else,
        "طالما" => TokenKind::While, "لكل" => TokenKind::For, "في" => TokenKind::In,
        "توقف" => TokenKind::Break, "استمر" => TokenKind::Continue,
        "صح" => TokenKind::True, "غلط" => TokenKind::False, "لاشئ" => TokenKind::Null,
        "و" => TokenKind::And, "أو" => TokenKind::Or, "ليس" => TokenKind::Not,
        _ => TokenKind::Identifier(s.to_string()) } }
    pub fn scan(mut self) -> DadResult<Vec<Token>> {
        let mut out = Vec::new();
        while self.peek() != '\0' {
            let c = self.peek(); let line = self.line; let col = self.column;
            match c {
                ' ' | '\t' | '\r' => { self.advance(); },
                '\n' => { self.advance(); out.push(self.token(TokenKind::Newline, line, col)); },
                '/' if self.peek_next() == '/' => { while self.peek() != '\n' && self.peek() != '\0' { self.advance(); } },
                '+' => { self.advance(); out.push(self.token(TokenKind::Plus,line,col)); },
                '-' => { self.advance(); out.push(self.token(TokenKind::Minus,line,col)); },
                '*' => { self.advance(); out.push(self.token(TokenKind::Star,line,col)); },
                '/' => { self.advance(); out.push(self.token(TokenKind::Slash,line,col)); },
                '%' => { self.advance(); out.push(self.token(TokenKind::Percent,line,col)); },
                '(' => { self.advance(); out.push(self.token(TokenKind::LeftParen,line,col)); },
                ')' => { self.advance(); out.push(self.token(TokenKind::RightParen,line,col)); },
                '{' => { self.advance(); out.push(self.token(TokenKind::LeftBrace,line,col)); },
                '}' => { self.advance(); out.push(self.token(TokenKind::RightBrace,line,col)); },
                '[' => { self.advance(); out.push(self.token(TokenKind::LeftBracket,line,col)); },
                ']' => { self.advance(); out.push(self.token(TokenKind::RightBracket,line,col)); },
                ',' => { self.advance(); out.push(self.token(TokenKind::Comma,line,col)); },
                ':' => { self.advance(); out.push(self.token(TokenKind::Colon,line,col)); },
                ';' => { self.advance(); out.push(self.token(TokenKind::Semicolon,line,col)); },
                '=' => { self.advance(); let k = if self.peek() == '=' { self.advance(); TokenKind::EqualEqual } else { TokenKind::Equal }; out.push(self.token(k,line,col)); },
                '!' => { self.advance(); let k = if self.peek() == '=' { self.advance(); TokenKind::BangEqual } else { TokenKind::Not }; out.push(self.token(k,line,col)); },
                '<' => { self.advance(); let k = if self.peek() == '=' { self.advance(); TokenKind::LessEqual } else { TokenKind::Less }; out.push(self.token(k,line,col)); },
                '>' => { self.advance(); let k = if self.peek() == '=' { self.advance(); TokenKind::GreaterEqual } else { TokenKind::Greater }; out.push(self.token(k,line,col)); },
                '&' if self.peek_next() == '&' => { self.advance(); self.advance(); out.push(self.token(TokenKind::And,line,col)); },
                '|' if self.peek_next() == '|' => { self.advance(); self.advance(); out.push(self.token(TokenKind::Or,line,col)); },
                '"' | '\'' => { let quote = self.advance(); let mut value = String::new(); while self.peek() != quote && self.peek() != '\0' { let ch = self.advance(); if ch == '\\' { let e = self.advance(); value.push(match e { 'n' => '\n', 't' => '\t', 'r' => '\r', other => other }); } else { value.push(ch); } } if self.peek() == '\0' { return Err(DadError::new("نص غير مغلق",line,col)); } self.advance(); out.push(self.token(TokenKind::String(value),line,col)); },
                d if Self::digit(d).is_some() => { let mut s = String::new(); while let Some(n) = Self::digit(self.peek()) { s.push(n); self.advance(); } if self.peek() == '.' && Self::digit(self.peek_next()).is_some() { s.push('.'); self.advance(); while let Some(n) = Self::digit(self.peek()) { s.push(n); self.advance(); } } if matches!(self.peek(), 'e' | 'E') {
                    let sign = matches!(self.peek_next(), '+' | '-');
                    let first = self.chars.get(self.current + if sign { 2 } else { 1 }).copied().unwrap_or('\0');
                    if Self::digit(first).is_some() { s.push('e'); self.advance(); if sign { s.push(self.advance()); } while let Some(n) = Self::digit(self.peek()) { s.push(n); self.advance(); } }
                } let n = s.parse::<f64>().map_err(|_| DadError::new("رقم غير صالح",line,col))?; if !n.is_finite() { return Err(DadError::new("الرقم أكبر من الحد المسموح",line,col)); } out.push(self.token(TokenKind::Number(n),line,col)); },
                a if Self::ident_start(a) => { let mut s = String::new(); while Self::ident_part(self.peek()) { s.push(self.advance()); } out.push(self.token(Self::keyword(&s),line,col)); },
                other => return Err(DadError::new(format!("رمز غير معروف: {other}"),line,col)),
            }
        }
        out.push(Token::new(TokenKind::Eof,self.line,self.column)); Ok(out)
    }
}
