use crate::ast::{Expr, Literal, Stmt};
use crate::error::{DadError, DadResult};
use std::rc::Rc;

#[derive(Debug, Clone)]
pub struct Chunk { pub code: Vec<Instruction>,
    /// عمق النطاق قبل كل تعليمة (وعنصر أخير لنهاية الكتلة)، يُحسب مرة واحدة.
    pub scope_depths: Vec<usize>, pub positions: Vec<(usize,usize)>, pub source: Rc<Source> }
#[derive(Debug, Default)]
pub struct Source { pub file: String, pub text: String }
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub enum Instruction {
    Constant(Literal), Load(String), Define(String,bool), Store(String), CheckMutable(String), Pop,
    Add, Sub, Mul, Div, Mod, Equal, NotEqual, Less, LessEqual, Greater, GreaterEqual, And, Or, Negate, Not,
    Jump(usize), JumpIfFalse(usize), JumpIfFalseKeep(usize), JumpIfTrueKeep(usize), EnterScope, ExitScope,
    MakeFunction(String,Vec<String>,Rc<Chunk>,usize), Call(usize), Return,
    MakeArray(usize), MakeMap(Vec<String>), Index, SetIndex, ForEach(String,Option<String>,Rc<Chunk>), Finally(Rc<Chunk>,Rc<Chunk>,usize), Break, Continue, Import(String), ImportAs(String,String),
    TryBegin(usize,String), CatchBegin(String), TryEnd, Throw,
}
pub struct Compiler { code: Vec<Instruction>, loops: Vec<(Vec<usize>,Vec<usize>,usize)>, foreach_depth: usize, foreach_try_depth: usize, try_depth: usize, positions: Vec<(usize,usize)>, pos: (usize,usize), source: Rc<Source> }
impl Compiler {
    pub fn new() -> Self { Self { code:Vec::new(), loops:Vec::new(), foreach_depth:0, foreach_try_depth:0, try_depth:0, positions:Vec::new(), pos:(0,0), source:Rc::default() } }
    pub fn with_source(source: Rc<Source>) -> Self { let mut c=Self::new(); c.source=source; c }
    pub fn compile(mut self, statements: &[Stmt]) -> DadResult<Chunk> {
        for s in statements { self.stmt(s)?; }
        self.emit(Instruction::Constant(Literal::Null)); self.emit(Instruction::Return);
        Ok(self.finish())
    }
    fn compile_fragment(mut self, statements: &[Stmt]) -> DadResult<Chunk> { for s in statements { self.stmt(s)?; } Ok(self.finish()) }
    fn finish(self) -> Chunk {
        let mut scope_depths = Vec::with_capacity(self.code.len() + 1);
        let mut depth = 0usize;
        for ins in &self.code {
            scope_depths.push(depth);
            match ins { Instruction::EnterScope => depth += 1, Instruction::ExitScope => depth = depth.saturating_sub(1), _ => {} }
        }
        scope_depths.push(depth);
        Chunk { code: self.code, scope_depths, positions: self.positions, source: self.source }
    }
    /// جزء يعمل في تنفيذ مستقل، فتخرج توقف/استمر منه كإشارة إلى الحلقة الخارجية.
    fn fragment(&self, body: &Stmt, in_loop: bool) -> DadResult<Rc<Chunk>> {
        let mut nested = Compiler::with_source(self.source.clone());
        nested.pos = self.pos;
        nested.foreach_depth = usize::from(in_loop);
        Ok(Rc::new(nested.compile_fragment(std::slice::from_ref(body))?))
    }
    fn emit(&mut self, i: Instruction) -> usize { self.code.push(i); self.positions.push(self.pos); self.code.len()-1 }
    fn patch(&mut self, at:usize, target:usize) { match &mut self.code[at] { Instruction::Jump(x)|Instruction::JumpIfFalse(x)|Instruction::JumpIfFalseKeep(x)|Instruction::JumpIfTrueKeep(x)|Instruction::TryBegin(x,_)|Instruction::Finally(_,_,x)=>*x=target,_=>{} } }
    fn root_name(e:&Expr)->Option<&str>{match e{Expr::At(_,_,x)=>Self::root_name(x),Expr::Variable(n)=>Some(n),Expr::Index(o,_)=>Self::root_name(o),_=>None}}
    fn stmt(&mut self,s:&Stmt)->DadResult<()> { match s {
        Stmt::At(l,c,inner)=>{let old=self.pos;self.pos=(*l,*c);self.stmt(inner)?;self.pos=old;},
        Stmt::ImportAs(path,alias,l,c)=>{let old=self.pos;self.pos=(*l,*c);self.emit(Instruction::ImportAs(path.clone(),alias.clone()));self.pos=old;},
        Stmt::Var{name,value,constant}=>{self.expr(value)?;self.emit(Instruction::Define(name.clone(),*constant));},
        Stmt::Expr(e)=>{self.expr(e)?;self.emit(Instruction::Pop);},
        Stmt::Import(path)=>{self.emit(Instruction::Import(path.clone()));},
        Stmt::Block(b)=>{self.emit(Instruction::EnterScope);for x in b{self.stmt(x)?;}self.emit(Instruction::ExitScope);},
        Stmt::If{condition,then_branch,else_branch}=>{self.expr(condition)?;let jf=self.emit(Instruction::JumpIfFalse(usize::MAX));self.stmt(then_branch)?;let j=self.emit(Instruction::Jump(usize::MAX));let alt=self.code.len();self.patch(jf,alt);if let Some(e)=else_branch{self.stmt(e)?;}let end=self.code.len();self.patch(j,end);},
        Stmt::While{condition,body}=>{let start=self.code.len();self.loops.push((Vec::new(),Vec::new(),self.try_depth));self.expr(condition)?;let exit=self.emit(Instruction::JumpIfFalse(usize::MAX));self.stmt(body)?;let cont=self.code.len();self.emit(Instruction::Jump(start));let end=self.code.len();self.patch(exit,end);let (br,co,_)=self.loops.pop().unwrap();for p in br{self.patch(p,end);}for p in co{self.patch(p,cont);}},
        Stmt::For{name,value_name,iterable,body}=>{self.expr(iterable)?;let sub=self.fragment(body,true)?;self.emit(Instruction::ForEach(name.clone(),value_name.clone(),sub));},
        Stmt::Switch{subject,cases,default}=>{
            // اسم لا يمكن كتابته في المصدر، فلا يصطدم بمتغيرات المبرمج.
            const SUBJECT:&str="\u{1}اختر";
            self.emit(Instruction::EnterScope);self.expr(subject)?;self.emit(Instruction::Define(SUBJECT.into(),true));
            let mut ends=Vec::new();
            for (values,body) in cases {
                let mut matched=Vec::new();
                for (i,value) in values.iter().enumerate(){self.emit(Instruction::Load(SUBJECT.into()));self.expr(value)?;self.emit(Instruction::Equal);if i+1<values.len(){matched.push(self.emit(Instruction::JumpIfTrueKeep(usize::MAX)));}}
                let here=self.code.len();for at in matched{self.patch(at,here);}
                let next=self.emit(Instruction::JumpIfFalse(usize::MAX));
                self.stmt(body)?;ends.push(self.emit(Instruction::Jump(usize::MAX)));
                let here=self.code.len();self.patch(next,here);
            }
            if let Some(body)=default{self.stmt(body)?;}
            let end=self.code.len();for at in ends{self.patch(at,end);}
            self.emit(Instruction::ExitScope);
        },
        Stmt::Finally{body,cleanup}=>{
            let in_loop=self.foreach_depth>0||!self.loops.is_empty();
            let body=self.fragment(body,in_loop)?;let cleanup=self.fragment(cleanup,in_loop)?;
            let at=self.emit(Instruction::Finally(body,cleanup,usize::MAX));
            if in_loop {
                // بعد التنفيذ: ip+1 للمسار العادي، ip+2 لـ توقف، والعنوان المخزن لـ استمر.
                let normal=self.emit(Instruction::Jump(usize::MAX));
                self.stmt(&Stmt::Break)?;
                let on_continue=self.code.len();self.stmt(&Stmt::Continue)?;
                self.patch(at,on_continue);
                let end=self.code.len();self.patch(normal,end);
            }
        },
        Stmt::Function{name,params,body,line}=>{let sub=Compiler::with_source(self.source.clone()).compile(body)?;self.emit(Instruction::MakeFunction(name.clone(),params.clone(),Rc::new(sub),*line));self.emit(Instruction::Define(name.clone(),true));},
        Stmt::TryCatch{body,error_name,handler}=>{let begin=self.emit(Instruction::TryBegin(usize::MAX,error_name.clone()));self.try_depth+=1;let body_result=self.stmt(body);self.try_depth-=1;body_result?;self.emit(Instruction::TryEnd);let skip=self.emit(Instruction::Jump(usize::MAX));let catch=self.code.len();self.patch(begin,catch);self.emit(Instruction::EnterScope);self.emit(Instruction::CatchBegin(error_name.clone()));self.stmt(handler)?;self.emit(Instruction::ExitScope);let end=self.code.len();self.patch(skip,end);},
        Stmt::Throw(value)=>{self.expr(value)?;self.emit(Instruction::Throw);},
        Stmt::Return(e)=>{if let Some(x)=e{self.expr(x)?;}else{self.emit(Instruction::Constant(Literal::Null));}self.emit(Instruction::Return);},
        Stmt::Break=>{if self.foreach_depth>0&&self.loops.is_empty(){let leaving=self.try_depth.saturating_sub(self.foreach_try_depth);for _ in 0..leaving{self.emit(Instruction::TryEnd);}self.emit(Instruction::Break);}else if !self.loops.is_empty(){let loop_try_depth=self.loops.last().unwrap().2;let leaving=self.try_depth.saturating_sub(loop_try_depth);for _ in 0..leaving{self.emit(Instruction::TryEnd);}let p=self.emit(Instruction::Jump(usize::MAX));self.loops.last_mut().unwrap().0.push(p);}else{return Err(DadError::runtime("توقف لا يمكن استخدامها خارج حلقة"));}},
        Stmt::Continue=>{if self.foreach_depth>0&&self.loops.is_empty(){let leaving=self.try_depth.saturating_sub(self.foreach_try_depth);for _ in 0..leaving{self.emit(Instruction::TryEnd);}self.emit(Instruction::Continue);}else if !self.loops.is_empty(){let loop_try_depth=self.loops.last().unwrap().2;let leaving=self.try_depth.saturating_sub(loop_try_depth);for _ in 0..leaving{self.emit(Instruction::TryEnd);}let p=self.emit(Instruction::Jump(usize::MAX));self.loops.last_mut().unwrap().1.push(p);}else{return Err(DadError::runtime("استمر لا يمكن استخدامها خارج حلقة"));}},
    } Ok(()) }
    fn expr(&mut self,e:&Expr)->DadResult<()> { match e {
        Expr::At(l,c,inner)=>{let old=self.pos;self.pos=(*l,*c);self.expr(inner)?;self.pos=old;},
        Expr::Literal(l)=>{self.emit(Instruction::Constant(l.clone()));},Expr::Variable(n)=>{self.emit(Instruction::Load(n.clone()));},
        Expr::Assign(n,v)=>{self.expr(v)?;self.emit(Instruction::Store(n.clone()));},
        Expr::Index(o,i)=>{self.expr(o)?;self.expr(i)?;self.emit(Instruction::Index);},
        Expr::SetIndex(o,i,v)=>{if let Some(n)=Self::root_name(o){self.emit(Instruction::CheckMutable(n.to_string()));}self.expr(o)?;self.expr(i)?;self.expr(v)?;self.emit(Instruction::SetIndex);},
        Expr::Unary(op,x)=>{self.expr(x)?;self.emit(if op=="-"{Instruction::Negate}else{Instruction::Not});},
        Expr::Binary(a,op,b)=>{self.expr(a)?;if op=="&&"{let j=self.emit(Instruction::JumpIfFalseKeep(usize::MAX));self.expr(b)?;let end=self.code.len();self.patch(j,end);}else if op=="||"{let j=self.emit(Instruction::JumpIfTrueKeep(usize::MAX));self.expr(b)?;let end=self.code.len();self.patch(j,end);}else{self.expr(b)?;let i=match op.as_str(){"+"=>Instruction::Add,"-"=>Instruction::Sub,"*"=>Instruction::Mul,"/"=>Instruction::Div,"%"=>Instruction::Mod,"=="=>Instruction::Equal,"!="=>Instruction::NotEqual,"<"=>Instruction::Less,"<="=>Instruction::LessEqual,">"=>Instruction::Greater,">="=>Instruction::GreaterEqual,_=>return Err(DadError::runtime("عملية غير مدعومة"))};self.emit(i);}},
        Expr::Call(c,args)=>{let mut callee=c.as_ref();while let Expr::At(_,_,x)=callee{callee=x;}if let Expr::Variable(name)=callee{if matches!(name.as_str(),"اضف"|"احذف"|"صنف"|"اعكس"|"احذف_مفتاح"){if let Some(first)=args.first(){if let Some(root)=Self::root_name(first){self.emit(Instruction::CheckMutable(root.to_string()));}}}}self.expr(c)?;for a in args{self.expr(a)?;}self.emit(Instruction::Call(args.len()));},
        Expr::Array(a)=>{for x in a{self.expr(x)?;}self.emit(Instruction::MakeArray(a.len()));},
        Expr::Map(m)=>{let mut keys=Vec::new();for(k,v)in m{keys.push(k.clone());self.expr(v)?;}self.emit(Instruction::MakeMap(keys));},
        Expr::FnExpr{params,body,line}=>{let sub=Compiler::with_source(self.source.clone()).compile(body)?;self.emit(Instruction::MakeFunction("<مجهولة>".into(),params.clone(),Rc::new(sub),*line));},
    } Ok(()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{lexer::Lexer, parser::Parser};

    /// يضمن أن العمق محسوب وقت الترجمة لكل عنوان قفز، دون الاعتماد على قياس الوقت.
    #[test]
    fn scope_depths_are_precomputed_for_every_jump_target() {
        let source = "متغير ع = 0\nطالما ع < 3 { { ع = ع + 1 } اذا ع == 2 { توقف } }";
        let ast = Parser::new(Lexer::new(source).scan().unwrap()).parse().unwrap();
        let chunk = Compiler::new().compile(&ast).unwrap();
        assert_eq!(chunk.scope_depths.len(), chunk.code.len() + 1);
        for (ip, ins) in chunk.code.iter().enumerate() {
            let walked = chunk.code[..ip].iter().fold(0usize, |d, i| match i {
                Instruction::EnterScope => d + 1,
                Instruction::ExitScope => d.saturating_sub(1),
                _ => d,
            });
            assert_eq!(chunk.scope_depths[ip], walked);
            if let Instruction::Jump(t) | Instruction::JumpIfFalse(t) = ins { assert!(*t < chunk.scope_depths.len()); }
        }
    }
}
