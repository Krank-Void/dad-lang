use crate::ast::{Expr, Literal, Stmt};
use crate::error::{DadError, DadResult};
use crate::token::{Token, TokenKind};

/// أقصى تداخل مسموح، لمنع انهيار المكدس.
const MAX_DEPTH: usize = 256;

pub struct Parser { tokens: Vec<Token>, current: usize, depth: usize }
impl Parser {
    pub fn new(tokens: Vec<Token>) -> Self { Self { tokens, current: 0, depth: 0 } }
    fn peek(&self) -> &Token { &self.tokens[self.current] }
    fn previous(&self) -> &Token { &self.tokens[self.current.saturating_sub(1)] }
    fn at_end(&self) -> bool { matches!(self.peek().kind, TokenKind::Eof) }
    fn advance(&mut self) -> Token { let t = self.peek().clone(); if !self.at_end() { self.current += 1; } t }
    fn check(&self, k: &TokenKind) -> bool { std::mem::discriminant(&self.peek().kind) == std::mem::discriminant(k) }
    fn take(&mut self, k: &TokenKind) -> bool { if self.check(k) { self.advance(); true } else { false } }
    fn error<T>(&self, msg: &str) -> DadResult<T> { Err(DadError::new(msg,self.peek().line,self.peek().column)) }
    fn ident(&mut self, msg: &str) -> DadResult<String> { if let TokenKind::Identifier(s) = self.advance().kind { Ok(s) } else { self.error(msg) } }
    fn deepen(&mut self) -> DadResult<()> { self.depth+=1; if self.depth>MAX_DEPTH { return self.error("التعبير أو الكتل متداخلة أكثر من اللازم (الحد 256)"); } Ok(()) }
    fn at(line: usize, column: usize, e: Expr) -> Expr { Expr::At(line, column, Box::new(e)) }
    fn separators(&mut self) { while self.take(&TokenKind::Newline) || self.take(&TokenKind::Semicolon) {} }
    pub fn parse(&mut self) -> DadResult<Vec<Stmt>> { let mut s=Vec::new(); self.separators(); while !self.at_end() { s.push(self.statement()?); self.separators(); } Ok(s) }
    fn statement(&mut self) -> DadResult<Stmt> {
        let (line, column) = (self.peek().line, self.peek().column);
        let saved = self.depth; self.deepen()?;
        let s = self.statement_inner()?;
        self.depth = saved;
        Ok(Stmt::At(line, column, Box::new(s)))
    }
    // «أخيراً» و«اختر» و«حالة» ليست كلمات محجوزة: لها معنى في موضعها فقط.
    fn word(&self, w: &str) -> bool { matches!(&self.peek().kind, TokenKind::Identifier(s) if s == w) }
    fn at_finally(&self) -> bool { matches!(&self.peek().kind, TokenKind::Identifier(s) if matches!(s.replace('\u{64B}', "").as_str(), "أخيرا" | "اخيرا")) }
    /// «اختر(...)» وحدها استدعاء دالة، و«اختر (...) {» جملة اختيار.
    fn at_switch(&self) -> bool {
        if !self.word("اختر") { return false; }
        let kind = |i: usize| self.tokens.get(self.current + i).map(|t| &t.kind);
        match kind(1) {
            Some(TokenKind::Identifier(_) | TokenKind::Number(_) | TokenKind::String(_) | TokenKind::True | TokenKind::False | TokenKind::Null) => true,
            Some(TokenKind::LeftParen) => {
                let mut open = 0usize; let mut i = 1;
                while let Some(k) = kind(i) {
                    match k { TokenKind::LeftParen => open += 1, TokenKind::RightParen => { open -= 1; if open == 0 { break; } } TokenKind::Eof => return false, _ => {} }
                    i += 1;
                }
                matches!(kind(i + 1), Some(TokenKind::LeftBrace))
            }
            _ => false,
        }
    }
    fn braced(&mut self, msg: &str) -> DadResult<Stmt> { self.separators(); if !self.take(&TokenKind::LeftBrace) { return self.error(msg); } Ok(Stmt::Block(self.block()?)) }
    fn switch(&mut self) -> DadResult<Stmt> {
        let subject = self.expression()?;
        self.separators();
        if !self.take(&TokenKind::LeftBrace) { return self.error("توقعت { بعد قيمة اختر"); }
        let (mut cases, mut default) = (Vec::new(), None);
        loop {
            self.separators();
            if self.take(&TokenKind::RightBrace) { break; }
            if self.take(&TokenKind::Else) {
                default = Some(Box::new(self.braced("توقعت { بعد والا")?));
                self.separators();
                if !self.take(&TokenKind::RightBrace) { return self.error("والا يجب أن تكون آخر فرع في اختر"); }
                break;
            }
            if !self.word("حالة") { return self.error("توقعت حالة أو والا أو } داخل اختر"); }
            self.advance();
            let mut values = vec![self.expression()?];
            while self.take(&TokenKind::Comma) { values.push(self.expression()?); }
            cases.push((values, self.braced("توقعت { بعد قيمة الحالة")?));
        }
        Ok(Stmt::Switch { subject, cases, default })
    }
    fn statement_inner(&mut self) -> DadResult<Stmt> {
        if self.at_switch() { self.advance(); return self.switch(); }
        if self.take(&TokenKind::Import) { let t=self.advance(); if let TokenKind::String(path)=t.kind {
            // «باسم» ليست كلمة محجوزة: لها معنى هنا فقط.
            if matches!(&self.peek().kind, TokenKind::Identifier(w) if w == "باسم") { self.advance(); let (l,c)=(self.peek().line,self.peek().column); let alias=self.ident("توقعت اسماً بعد باسم")?; return Ok(Stmt::ImportAs(path,alias,l,c)); }
            return Ok(Stmt::Import(path)); } return self.error("استورد يتطلب مساراً نصياً بين علامتي اقتباس"); }
        if self.take(&TokenKind::Try) { return self.try_catch(); }
        if self.take(&TokenKind::Throw) { return Ok(Stmt::Throw(self.expression()?)); }
        if self.take(&TokenKind::Var) { return self.var(false); }
        if self.take(&TokenKind::Const) { return self.var(true); }
        if self.take(&TokenKind::Fn) { return self.function(); }
        if self.take(&TokenKind::If) { return self.if_stmt(); }
        if self.take(&TokenKind::While) { return self.while_stmt(); }
        if self.take(&TokenKind::For) { return self.for_stmt(); }
        if self.take(&TokenKind::Return) { if self.check(&TokenKind::Newline)||self.check(&TokenKind::RightBrace)||self.check(&TokenKind::Eof) { return Ok(Stmt::Return(None)); } return Ok(Stmt::Return(Some(self.expression()?))); }
        if self.take(&TokenKind::Break) { return Ok(Stmt::Break); }
        if self.take(&TokenKind::Continue) { return Ok(Stmt::Continue); }
        if self.take(&TokenKind::LeftBrace) { return Ok(Stmt::Block(self.block()?)); }
        Ok(Stmt::Expr(self.expression()?))
    }
    fn try_catch(&mut self) -> DadResult<Stmt> {
        self.separators();
        if !self.take(&TokenKind::LeftBrace) { return self.error("توقعت { بعد حاول"); }
        let body = Box::new(Stmt::Block(self.block()?));
        self.separators();
        let mut statement = None;
        if self.take(&TokenKind::Catch) {
            if !self.take(&TokenKind::LeftParen) { return self.error("استخدم امسك(اسم_الخطأ)"); }
            let error_name = self.ident("توقعت اسماً لمتغير الخطأ")?;
            if !self.take(&TokenKind::RightParen) { return self.error("توقعت ) بعد اسم الخطأ"); }
            let handler = Box::new(self.braced("توقعت { بعد امسك")?);
            statement = Some(Stmt::TryCatch { body: body.clone(), error_name, handler });
            self.separators();
        }
        if self.at_finally() {
            self.advance();
            let cleanup = Box::new(self.braced("توقعت { بعد أخيراً")?);
            let body = statement.map(Box::new).unwrap_or(body);
            return Ok(Stmt::Finally { body, cleanup });
        }
        match statement { Some(s) => Ok(s), None => self.error("توقعت امسك أو أخيراً بعد كتلة حاول") }
    }
    fn var(&mut self, constant: bool) -> DadResult<Stmt> { let name=self.ident("توقعت اسم المتغير")?; self.consume_equal_or_newline()?; let value=self.expression()?; Ok(Stmt::Var{name,value,constant}) }
    fn consume_equal_or_newline(&mut self) -> DadResult<()> { if self.take(&TokenKind::Equal) { Ok(()) } else { self.error("توقعت علامة = بعد الاسم") } }
    fn function(&mut self) -> DadResult<Stmt> { let line=self.previous().line; let name=self.ident("توقعت اسم الدالة")?; if !self.take(&TokenKind::LeftParen) { return self.error("توقعت ("); } let mut params=Vec::new(); if !self.check(&TokenKind::RightParen) { loop { params.push(self.ident("توقعت اسم وسيط")?); if !self.take(&TokenKind::Comma) { break; } } } if !self.take(&TokenKind::RightParen) { return self.error("توقعت )"); } self.separators(); if !self.take(&TokenKind::LeftBrace) { return self.error("توقعت { لبداية جسم الدالة"); } Ok(Stmt::Function{name,params,body:self.block()?,line}) }
    fn block(&mut self) -> DadResult<Vec<Stmt>> { let mut b=Vec::new(); self.separators(); while !self.check(&TokenKind::RightBrace)&&!self.at_end() { b.push(self.statement()?); self.separators(); } if !self.take(&TokenKind::RightBrace) { return self.error("كتلة غير مغلقة، توقعت }"); } Ok(b) }
    fn if_stmt(&mut self) -> DadResult<Stmt> { let condition=self.expression()?; self.separators(); if !self.take(&TokenKind::LeftBrace) { return self.error("توقعت { بعد شرط اذا"); } let then_branch=Box::new(Stmt::Block(self.block()?)); self.separators(); let else_branch=if self.take(&TokenKind::Else) { self.separators(); if self.take(&TokenKind::If) { self.deepen()?; Some(Box::new(self.if_stmt()?)) } else if self.take(&TokenKind::LeftBrace) { Some(Box::new(Stmt::Block(self.block()?))) } else { return self.error("توقعت { بعد والا"); } } else { None }; Ok(Stmt::If{condition,then_branch,else_branch}) }
    fn while_stmt(&mut self) -> DadResult<Stmt> { let condition=self.expression()?; self.separators(); if !self.take(&TokenKind::LeftBrace) { return self.error("توقعت { بعد طالما"); } Ok(Stmt::While{condition,body:Box::new(Stmt::Block(self.block()?))}) }
    fn for_stmt(&mut self) -> DadResult<Stmt> { let name=self.ident("توقعت اسم عنصر الحلقة")?; let value_name=if self.take(&TokenKind::Comma) { Some(self.ident("توقعت اسم متغير القيمة بعد الفاصلة")?) } else { None }; if !self.take(&TokenKind::In) { return self.error("استخدم في بعد اسم العنصر"); } let iterable=self.expression()?; self.separators(); if !self.take(&TokenKind::LeftBrace) { return self.error("توقعت { بعد لكل"); } Ok(Stmt::For{name,value_name,iterable,body:Box::new(Stmt::Block(self.block()?))}) }
    fn expression(&mut self) -> DadResult<Expr> { let saved=self.depth; let e=self.assignment()?; self.depth=saved; Ok(e) }
    fn assignment(&mut self) -> DadResult<Expr> { let expr=self.or()?; if self.take(&TokenKind::Equal) { self.deepen()?; let value=self.assignment()?; let (line,column,target)=match expr { Expr::At(l,c,t)=>(l,c,*t), other=>(0,0,other) }; match target { Expr::Variable(n)=>return Ok(Self::at(line,column,Expr::Assign(n,Box::new(value)))), Expr::Index(o,i)=>return Ok(Self::at(line,column,Expr::SetIndex(o,i,Box::new(value)))), _=>return self.error("يسمح بالإسناد إلى متغير أو عنصر مفهرس فقط") } } Ok(expr) }
    fn or(&mut self) -> DadResult<Expr> { let mut e=self.and()?; while self.take(&TokenKind::Or) { self.deepen()?; let r=self.and()?; e=Expr::Binary(Box::new(e),"||".into(),Box::new(r)); } Ok(e) }
    fn and(&mut self) -> DadResult<Expr> { let mut e=self.equality()?; while self.take(&TokenKind::And) { self.deepen()?; let r=self.equality()?; e=Expr::Binary(Box::new(e),"&&".into(),Box::new(r)); } Ok(e) }
    fn equality(&mut self) -> DadResult<Expr> { let mut e=self.comparison()?; loop { let op=if self.take(&TokenKind::EqualEqual){"=="}else if self.take(&TokenKind::BangEqual){"!="}else{break}; let (l,c)=(self.previous().line,self.previous().column); self.deepen()?; let r=self.comparison()?; e=Self::at(l,c,Expr::Binary(Box::new(e),op.into(),Box::new(r))); } Ok(e) }
    fn comparison(&mut self) -> DadResult<Expr> { let mut e=self.term()?; loop { let op=if self.take(&TokenKind::Less){"<"}else if self.take(&TokenKind::LessEqual){"<="}else if self.take(&TokenKind::Greater){">"}else if self.take(&TokenKind::GreaterEqual){">="}else{break}; let (l,c)=(self.previous().line,self.previous().column); self.deepen()?; let r=self.term()?; e=Self::at(l,c,Expr::Binary(Box::new(e),op.into(),Box::new(r))); } Ok(e) }
    fn term(&mut self) -> DadResult<Expr> { let mut e=self.factor()?; loop { let op=if self.take(&TokenKind::Plus){"+"}else if self.take(&TokenKind::Minus){"-"}else{break}; let (l,c)=(self.previous().line,self.previous().column); self.deepen()?; let r=self.factor()?; e=Self::at(l,c,Expr::Binary(Box::new(e),op.into(),Box::new(r))); } Ok(e) }
    fn factor(&mut self) -> DadResult<Expr> { let mut e=self.unary()?; loop { let op=if self.take(&TokenKind::Star){"*"}else if self.take(&TokenKind::Slash){"/"}else if self.take(&TokenKind::Percent){"%"}else{break}; let (l,c)=(self.previous().line,self.previous().column); self.deepen()?; let r=self.unary()?; e=Self::at(l,c,Expr::Binary(Box::new(e),op.into(),Box::new(r))); } Ok(e) }
    fn unary(&mut self) -> DadResult<Expr> {
        let op = if self.take(&TokenKind::Minus) { "-" } else if self.take(&TokenKind::Not) { "!" } else { return self.call() };
        let (l,c)=(self.previous().line,self.previous().column); self.deepen()?;
        Ok(Self::at(l,c,Expr::Unary(op.into(),Box::new(self.unary()?))))
    }
    fn call(&mut self) -> DadResult<Expr> { let mut e=self.primary()?; loop { let (l,c)=(self.peek().line,self.peek().column); if self.take(&TokenKind::LeftBracket) { self.deepen()?; let index=self.expression()?; if !self.take(&TokenKind::RightBracket){return self.error("توقعت ] بعد الفهرس");} e=Self::at(l,c,Expr::Index(Box::new(e),Box::new(index))); } else if self.take(&TokenKind::LeftParen) { self.deepen()?; let mut args=Vec::new(); if !self.check(&TokenKind::RightParen) { loop { args.push(self.expression()?); if !self.take(&TokenKind::Comma){break;} } } if !self.take(&TokenKind::RightParen){return self.error("توقعت ) بعد الوسائط");} e=Self::at(l,c,Expr::Call(Box::new(e),args)); } else { break; } } Ok(e) }
    fn primary(&mut self) -> DadResult<Expr> { let saved=self.depth; self.deepen()?; let e=self.primary_inner()?; self.depth=saved; Ok(e) }
    fn primary_inner(&mut self) -> DadResult<Expr> { let t=self.advance(); let (line,column)=(t.line,t.column); match t.kind {
        TokenKind::Number(n)=>Ok(Expr::Literal(Literal::Number(n))), TokenKind::String(s)=>Ok(Expr::Literal(Literal::String(s))),
        TokenKind::True=>Ok(Expr::Literal(Literal::Bool(true))),TokenKind::False=>Ok(Expr::Literal(Literal::Bool(false))),TokenKind::Null=>Ok(Expr::Literal(Literal::Null)),
        TokenKind::Identifier(s)=>Ok(Self::at(line,column,Expr::Variable(s))),
        TokenKind::Fn=>{let line=t.line;if !self.take(&TokenKind::LeftParen){return self.error("توقعت ( بعد دالة");}let mut params=Vec::new();if !self.check(&TokenKind::RightParen){loop{params.push(self.ident("توقعت اسم وسيط")?);if !self.take(&TokenKind::Comma){break;}}}if !self.take(&TokenKind::RightParen){return self.error("توقعت ) بعد وسائط الدالة");}self.separators();if !self.take(&TokenKind::LeftBrace){return self.error("توقعت { لبداية جسم الدالة");}Ok(Expr::FnExpr{params,body:self.block()?,line})}, TokenKind::LeftParen=>{let e=self.expression()?;if !self.take(&TokenKind::RightParen){return self.error("توقعت )");}Ok(e)},
        TokenKind::LeftBracket=>{let mut a=Vec::new();if !self.check(&TokenKind::RightBracket){loop{a.push(self.expression()?);if !self.take(&TokenKind::Comma){break;}}}if !self.take(&TokenKind::RightBracket){return self.error("توقعت ]");}Ok(Expr::Array(a))},
        TokenKind::LeftBrace=>{let mut m=Vec::new();if !self.check(&TokenKind::RightBrace){loop{let key=match self.advance().kind{TokenKind::String(s)=>s,TokenKind::Identifier(s)=>s,_=>return self.error("مفتاح القاموس يجب أن يكون نصاً أو اسماً")};if !self.take(&TokenKind::Colon){return self.error("توقعت : بعد المفتاح");}m.push((key,self.expression()?));if !self.take(&TokenKind::Comma){break;}}}if !self.take(&TokenKind::RightBrace){return self.error("توقعت }");}Ok(Expr::Map(m))},
        _=>Err(DadError::new("تعبير غير متوقع",t.line,t.column)) }
    }
}
