use crate::ast::{Expr, Literal, Stmt};
use crate::error::{DadError, DadResult};
use std::rc::Rc;

#[derive(Debug, Clone)]
pub struct Chunk { pub code: Vec<Instruction> }
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub enum Instruction {
    Constant(Literal), Load(String), Define(String,bool), Store(String), CheckMutable(String), Pop,
    Add, Sub, Mul, Div, Mod, Equal, NotEqual, Less, LessEqual, Greater, GreaterEqual, And, Or, Negate, Not,
    Jump(usize), JumpIfFalse(usize), JumpIfFalseKeep(usize), JumpIfTrueKeep(usize), EnterScope, ExitScope,
    MakeFunction(String,Vec<String>,Rc<Chunk>,usize), Call(usize), Return,
    MakeArray(usize), MakeMap(Vec<String>), Index, SetIndex, ForEach(String,Rc<Chunk>), Break, Continue, Import(String),
    TryBegin(usize,String), CatchBegin(String), TryEnd, Throw,
}
pub struct Compiler { code: Vec<Instruction>, loops: Vec<(Vec<usize>,Vec<usize>,usize)>, foreach_depth: usize, foreach_try_depth: usize, try_depth: usize }
impl Compiler {
    pub fn new() -> Self { Self { code:Vec::new(), loops:Vec::new(), foreach_depth:0, foreach_try_depth:0, try_depth:0 } }
    pub fn compile(mut self, statements: &[Stmt]) -> DadResult<Chunk> {
        for s in statements { self.stmt(s)?; }
        self.emit(Instruction::Constant(Literal::Null)); self.emit(Instruction::Return);
        Ok(Chunk{code:self.code})
    }
    fn compile_fragment(mut self, statements: &[Stmt]) -> DadResult<Chunk> { for s in statements { self.stmt(s)?; } Ok(Chunk{code:self.code}) }
    fn emit(&mut self, i: Instruction) -> usize { self.code.push(i); self.code.len()-1 }
    fn patch(&mut self, at:usize, target:usize) { match &mut self.code[at] { Instruction::Jump(x)|Instruction::JumpIfFalse(x)|Instruction::JumpIfFalseKeep(x)|Instruction::JumpIfTrueKeep(x)|Instruction::TryBegin(x,_)=>*x=target,_=>{} } }
    fn root_name(e:&Expr)->Option<&str>{match e{Expr::Variable(n)=>Some(n),Expr::Index(o,_)=>Self::root_name(o),_=>None}}
    fn stmt(&mut self,s:&Stmt)->DadResult<()> { match s {
        Stmt::Var{name,value,constant}=>{self.expr(value)?;self.emit(Instruction::Define(name.clone(),*constant));},
        Stmt::Expr(e)=>{self.expr(e)?;self.emit(Instruction::Pop);},
        Stmt::Import(path)=>{self.emit(Instruction::Import(path.clone()));},
        Stmt::Block(b)=>{self.emit(Instruction::EnterScope);for x in b{self.stmt(x)?;}self.emit(Instruction::ExitScope);},
        Stmt::If{condition,then_branch,else_branch}=>{self.expr(condition)?;let jf=self.emit(Instruction::JumpIfFalse(usize::MAX));self.stmt(then_branch)?;let j=self.emit(Instruction::Jump(usize::MAX));let alt=self.code.len();self.patch(jf,alt);if let Some(e)=else_branch{self.stmt(e)?;}let end=self.code.len();self.patch(j,end);},
        Stmt::While{condition,body}=>{let start=self.code.len();self.loops.push((Vec::new(),Vec::new(),self.try_depth));self.expr(condition)?;let exit=self.emit(Instruction::JumpIfFalse(usize::MAX));self.stmt(body)?;let cont=self.code.len();self.emit(Instruction::Jump(start));let end=self.code.len();self.patch(exit,end);let (br,co,_)=self.loops.pop().unwrap();for p in br{self.patch(p,end);}for p in co{self.patch(p,cont);}},
        Stmt::For{name,iterable,body}=>{self.expr(iterable)?;let mut nested=Compiler::new();nested.foreach_depth=1;nested.foreach_try_depth=self.try_depth;let sub=nested.compile_fragment(std::slice::from_ref(body.as_ref()))?;self.emit(Instruction::ForEach(name.clone(),Rc::new(sub)));},
        Stmt::Function{name,params,body,line}=>{let sub=Compiler::new().compile(body)?;self.emit(Instruction::MakeFunction(name.clone(),params.clone(),Rc::new(sub),*line));self.emit(Instruction::Define(name.clone(),true));},
        Stmt::TryCatch{body,error_name,handler}=>{let begin=self.emit(Instruction::TryBegin(usize::MAX,error_name.clone()));self.try_depth+=1;let body_result=self.stmt(body);self.try_depth-=1;body_result?;self.emit(Instruction::TryEnd);let skip=self.emit(Instruction::Jump(usize::MAX));let catch=self.code.len();self.patch(begin,catch);self.emit(Instruction::EnterScope);self.emit(Instruction::CatchBegin(error_name.clone()));self.stmt(handler)?;self.emit(Instruction::ExitScope);let end=self.code.len();self.patch(skip,end);},
        Stmt::Throw(value)=>{self.expr(value)?;self.emit(Instruction::Throw);},
        Stmt::Return(e)=>{if let Some(x)=e{self.expr(x)?;}else{self.emit(Instruction::Constant(Literal::Null));}self.emit(Instruction::Return);},
        Stmt::Break=>{if self.foreach_depth>0&&self.loops.is_empty(){let leaving=self.try_depth.saturating_sub(self.foreach_try_depth);for _ in 0..leaving{self.emit(Instruction::TryEnd);}self.emit(Instruction::Break);}else if !self.loops.is_empty(){let loop_try_depth=self.loops.last().unwrap().2;let leaving=self.try_depth.saturating_sub(loop_try_depth);for _ in 0..leaving{self.emit(Instruction::TryEnd);}let p=self.emit(Instruction::Jump(usize::MAX));self.loops.last_mut().unwrap().0.push(p);}else{return Err(DadError::runtime("توقف لا يمكن استخدامها خارج حلقة"));}},
        Stmt::Continue=>{if self.foreach_depth>0&&self.loops.is_empty(){let leaving=self.try_depth.saturating_sub(self.foreach_try_depth);for _ in 0..leaving{self.emit(Instruction::TryEnd);}self.emit(Instruction::Continue);}else if !self.loops.is_empty(){let loop_try_depth=self.loops.last().unwrap().2;let leaving=self.try_depth.saturating_sub(loop_try_depth);for _ in 0..leaving{self.emit(Instruction::TryEnd);}let p=self.emit(Instruction::Jump(usize::MAX));self.loops.last_mut().unwrap().1.push(p);}else{return Err(DadError::runtime("استمر لا يمكن استخدامها خارج حلقة"));}},
    } Ok(()) }
    fn expr(&mut self,e:&Expr)->DadResult<()> { match e {
        Expr::Literal(l)=>{self.emit(Instruction::Constant(l.clone()));},Expr::Variable(n)=>{self.emit(Instruction::Load(n.clone()));},
        Expr::Assign(n,v)=>{self.expr(v)?;self.emit(Instruction::Store(n.clone()));},
        Expr::Index(o,i)=>{self.expr(o)?;self.expr(i)?;self.emit(Instruction::Index);},
        Expr::SetIndex(o,i,v)=>{if let Some(n)=Self::root_name(o){self.emit(Instruction::CheckMutable(n.to_string()));}self.expr(o)?;self.expr(i)?;self.expr(v)?;self.emit(Instruction::SetIndex);},
        Expr::Unary(op,x)=>{self.expr(x)?;self.emit(if op=="-"{Instruction::Negate}else{Instruction::Not});},
        Expr::Binary(a,op,b)=>{self.expr(a)?;if op=="&&"{let j=self.emit(Instruction::JumpIfFalseKeep(usize::MAX));self.expr(b)?;let end=self.code.len();self.patch(j,end);}else if op=="||"{let j=self.emit(Instruction::JumpIfTrueKeep(usize::MAX));self.expr(b)?;let end=self.code.len();self.patch(j,end);}else{self.expr(b)?;let i=match op.as_str(){"+"=>Instruction::Add,"-"=>Instruction::Sub,"*"=>Instruction::Mul,"/"=>Instruction::Div,"%"=>Instruction::Mod,"=="=>Instruction::Equal,"!="=>Instruction::NotEqual,"<"=>Instruction::Less,"<="=>Instruction::LessEqual,">"=>Instruction::Greater,">="=>Instruction::GreaterEqual,_=>return Err(DadError::runtime("عملية غير مدعومة"))};self.emit(i);}},
        Expr::Call(c,args)=>{if let Expr::Variable(name)=c.as_ref(){if matches!(name.as_str(),"اضف"|"احذف"|"صنف"|"اعكس"|"احذف_مفتاح"){if let Some(first)=args.first(){if let Some(root)=Self::root_name(first){self.emit(Instruction::CheckMutable(root.to_string()));}}}}self.expr(c)?;for a in args{self.expr(a)?;}self.emit(Instruction::Call(args.len()));},
        Expr::Array(a)=>{for x in a{self.expr(x)?;}self.emit(Instruction::MakeArray(a.len()));},
        Expr::Map(m)=>{let mut keys=Vec::new();for(k,v)in m{keys.push(k.clone());self.expr(v)?;}self.emit(Instruction::MakeMap(keys));},
        Expr::FnExpr{params,body,line}=>{let sub=Compiler::new().compile(body)?;self.emit(Instruction::MakeFunction("<مجهولة>".into(),params.clone(),Rc::new(sub),*line));},
    } Ok(()) }
}
