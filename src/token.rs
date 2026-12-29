#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    Identifier(String), Number(f64), String(String),
    Var, Const, Fn, Return, If, Else, While, For, In, Break, Continue, Import,
    Try, Catch, Throw,
    True, False, Null, And, Or, Not,
    Plus, Minus, Star, Slash, Percent, Equal, EqualEqual, BangEqual,
    Less, LessEqual, Greater, GreaterEqual,
    LeftParen, RightParen, LeftBrace, RightBrace, LeftBracket, RightBracket,
    Comma, Colon, Semicolon, Newline, Eof,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Token { pub kind: TokenKind, pub line: usize, pub column: usize }
impl Token { pub fn new(kind: TokenKind, line: usize, column: usize) -> Self { Self { kind, line, column } } }
