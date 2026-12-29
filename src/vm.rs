use crate::compiler::{Chunk,Instruction,Compiler,Source};
use crate::error::{DadError,DadResult};
use crate::ast::Literal;
use crate::{lexer::Lexer,parser::Parser};
use std::cell::RefCell;
use std::collections::{HashMap,HashSet};
use std::path::{Path,PathBuf};
use std::rc::Rc;

pub const EMBEDDED_ENTRY:&str="\u{0}";
pub type NativeFn = fn(Vec<Value>, &mut HostContext) -> DadResult<Value>;
pub type HostFn = fn(Vec<Value>, &mut HostContext) -> DadResult<Value>;
#[derive(Debug, Clone)]
pub struct HostFunctionDoc { pub name:String, pub signature:String, pub description:String, pub example:String }
#[derive(Default)]
pub struct HostContext { pub output: Vec<String>, pub host_functions: HashMap<String,HostFn>, pub documentation: HashMap<String,HostFunctionDoc> }
impl HostContext {
    #[allow(dead_code)]
    pub fn register_host(&mut self,name:impl Into<String>,f:HostFn){self.host_functions.insert(name.into(),f);}
    pub fn register_documented(&mut self,doc:HostFunctionDoc,f:HostFn){self.host_functions.insert(doc.name.clone(),f);self.documentation.insert(doc.name.clone(),doc);}
}
#[derive(Clone)]
struct ExceptionHandler { target:usize, scope_depth:usize, stack_depth:usize }
#[derive(Debug, Clone, Default)]
pub struct VmStats { pub instructions:u64, pub calls:u64, pub peak_stack:usize }
#[derive(Clone)]
pub struct UserFunction { pub name:String,pub params:Vec<String>,pub chunk:Rc<Chunk>,pub closure:Env,pub line:usize }
#[derive(Clone)]
pub enum Value { Number(f64), String(String), Bool(bool), Null, Array(Rc<RefCell<Vec<Value>>>), Map(Rc<RefCell<HashMap<String,Value>>>), Function(Rc<UserFunction>), Native(NativeFn), Host(HostFn), LoopBreak, LoopContinue, ReturnSignal(Box<Value>) }
impl Value {
    pub fn stringify(&self)->String { self.render(&mut Vec::new()) }
    /// يحفظ سلسلة الحاويات المفتوحة حتى لا تدور الطباعة في حلقة.
    fn render(&self, open: &mut Vec<usize>)->String { match self {
        Self::Number(n)=>if n.fract()==0.0&&n.abs()<1e15{format!("{}",*n as i64)}else{n.to_string()},
        Self::String(s)=>s.clone(),Self::Bool(b)=>if *b{"صح".into()}else{"غلط".into()},Self::Null=>"لاشئ".into(),
        Self::Array(a)=>{let id=Rc::as_ptr(a) as *const u8 as usize;if open.contains(&id)||open.len()>=256{return "[...]".into();}open.push(id);let s=a.borrow().iter().map(|v|v.render(open)).collect::<Vec<_>>().join(", ");open.pop();format!("[{s}]")},
        Self::Map(m)=>{let id=Rc::as_ptr(m) as *const u8 as usize;if open.contains(&id)||open.len()>=256{return "{...}".into();}open.push(id);let s=m.borrow().iter().map(|(k,v)|format!("{k}: {}",v.render(open))).collect::<Vec<_>>().join(", ");open.pop();format!("{{{s} }}")},
        Self::Function(f)=>format!("<دالة {}>",f.name),Self::Native(_)=>"<دالة مدمجة>".into(),Self::Host(_)=>"<دالة مضيفة>".into(),Self::LoopBreak=>"<توقف>".into(),Self::LoopContinue=>"<استمر>".into(),Self::ReturnSignal(v)=>v.render(open)} }
    fn truthy(&self)->bool { !matches!(self,Self::Null|Self::Bool(false)|Self::LoopBreak|Self::LoopContinue) }
}
#[derive(Clone)]
pub struct Binding { pub value:Value,pub constant:bool }
#[derive(Clone)]
pub struct Environment { pub values:HashMap<String,Binding>,pub parent:Option<Env> }
pub type Env=Rc<RefCell<Environment>>;
impl Environment { pub fn root()->Env{Rc::new(RefCell::new(Self{values:HashMap::new(),parent:None}))} pub fn child(p:Env)->Env{Rc::new(RefCell::new(Self{values:HashMap::new(),parent:Some(p)}))} }
pub fn embedded_key(parent: &str, path: &str) -> String { format!("{parent}\u{1}{path}") }
pub fn resolve_module(base: Option<&Path>, path: &str) -> Option<PathBuf> {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(base) = base {
        candidates.push(base.join(path));
        for ancestor in base.ancestors() {
            candidates.push(ancestor.join(".dad").join("packages").join(path));
            candidates.push(ancestor.join("dad_packages").join(path));
        }
    }
    for ancestor in cwd.ancestors() {
        candidates.push(ancestor.join(".dad").join("packages").join(path));
        candidates.push(ancestor.join("dad_packages").join(path));
    }
    candidates.into_iter().find(|candidate| candidate.exists())
}
pub struct Vm {
    pub globals:Env,pub host:HostContext,pub stack:Vec<Value>,pub steps:u64,
    call_stack:Vec<String>, module_stack:Vec<PathBuf>, loaded_modules:HashSet<(usize,PathBuf)>, aliased:HashMap<PathBuf,Value>, scope:(usize,Option<Env>), next_scope:usize, pub shadowable:HashSet<String>, loading_modules:HashSet<PathBuf>,
    pub debug_trace:bool, pub debug_mode:bool, pub trace_log:Vec<String>, pub stats:VmStats, pub max_steps:u64, pub max_call_depth:usize,
    pub embedded:HashMap<String,(String,String)>,
}
impl Vm {
    pub fn new()->Self{let mut stack=Vec::with_capacity(256);stack.reserve(256);Self{globals:Environment::root(),host:HostContext::default(),stack,steps:0,call_stack:Vec::new(),module_stack:Vec::new(),loaded_modules:HashSet::new(),aliased:HashMap::new(),scope:(0,None),next_scope:0,shadowable:HashSet::new(),loading_modules:HashSet::new(),debug_trace:false,debug_mode:false,trace_log:Vec::new(),stats:VmStats::default(),max_steps:100_000_000,max_call_depth:1024,embedded:HashMap::new()}}
    #[allow(dead_code)]
    pub fn reset_stats(&mut self){self.steps=0;self.stats=VmStats::default();self.trace_log.clear();}
    #[allow(dead_code)]
    pub fn define_native(&mut self,n:&str,f:NativeFn){self.globals.borrow_mut().values.insert(n.into(),Binding{value:Value::Native(f),constant:true});}
    pub fn define_native_documented(&mut self,doc:HostFunctionDoc,f:NativeFn){let name=doc.name.clone();self.host.register_documented(doc,f);self.globals.borrow_mut().values.insert(name,Binding{value:Value::Native(f),constant:true});}
    #[allow(dead_code)]
    pub fn define_host(&mut self,n:&str,f:HostFn){self.host.register_host(n,f);self.globals.borrow_mut().values.insert(n.into(),Binding{value:Value::Host(f),constant:true});}
    #[allow(dead_code)]
    pub fn define_host_documented(&mut self,doc:HostFunctionDoc,f:HostFn){let name=doc.name.clone();self.host.register_documented(doc,f);self.globals.borrow_mut().values.insert(name,Binding{value:Value::Host(f),constant:true});}
    pub fn host_api_markdown(&self)->String{let mut docs=self.host.documentation.values().cloned().collect::<Vec<_>>();docs.sort_by(|a,b|a.name.cmp(&b.name));let mut out=String::from("# واجهة الدوال المضيفة المسجلة\n\n");for d in docs{out.push_str(&format!("## {}\n\n`{}`\n\n{}\n\nمثال:\n```dad\n{}\n```\n\n",d.name,d.signature,d.description,d.example));}out}
    fn lookup(env:&Env,n:&str)->DadResult<Value>{let (v,p)={let e=env.borrow();(e.values.get(n).map(|b|b.value.clone()),e.parent.clone())};if let Some(v)=v{Ok(v)}else if let Some(p)=p{Self::lookup(&p,n)}else{Err(DadError::runtime(format!("الاسم '{n}' غير معرّف")))}}
    fn is_constant(env:&Env,n:&str)->bool{let(p,found)={let e=env.borrow();(e.parent.clone(),e.values.get(n).map(|b|b.constant))};if let Some(v)=found{v}else if let Some(parent)=p{Self::is_constant(&parent,n)}else{false}}
    fn define(env:&Env,n:String,v:Value,c:bool)->DadResult<()>{let mut e=env.borrow_mut();if e.values.contains_key(&n){return Err(DadError::runtime(format!("الاسم '{n}' معرّف مسبقاً في هذا النطاق")));}e.values.insert(n,Binding{value:v,constant:c});Ok(())}
    /// الدوال المضافة حديثاً يجوز لبرنامج قديم أن يعرّف اسماً مثلها.
    fn define_user(&mut self,env:&Env,n:String,v:Value,c:bool)->DadResult<()>{
        if Rc::ptr_eq(env,&self.globals)&&self.shadowable.contains(&n){let native=matches!(env.borrow().values.get(&n),Some(b) if matches!(b.value,Value::Native(_)));if native{env.borrow_mut().values.remove(&n);}}
        Self::define(env,n,v,c)
    }
    fn assign(env:&Env,n:&str,v:Value)->DadResult<Value>{let p;{let mut e=env.borrow_mut();if let Some(b)=e.values.get_mut(n){if b.constant{return Err(DadError::runtime(format!("لا يمكن تعديل الثابت '{n}'")));}b.value=v.clone();return Ok(v);}p=e.parent.clone();}if let Some(parent)=p{Self::assign(&parent,n,v)}else{Err(DadError::runtime(format!("لا يمكن إسناد قيمة إلى اسم غير معرّف '{n}'")))}}
    fn interpolate(template:&str, env:&Env)->DadResult<String>{
        let chars:Vec<char>=template.chars().collect();
        let mut out=String::new();
        let mut i=0usize;
        while i<chars.len(){
            if chars[i]=='$' && i+1<chars.len() && chars[i+1]=='{' {
                let mut end=i+2;
                while end<chars.len() && chars[end]!='}' { end+=1; }
                if end<chars.len() {
                    let name:String=chars[i+2..end].iter().collect();
                    let mut name_chars=name.chars();
                    let valid_start=name_chars.next().map(|c| c=='_' || c.is_alphabetic()).unwrap_or(false);
                    if valid_start && name_chars.all(|c| c=='_' || c.is_alphanumeric()) {
                        out.push_str(&Self::lookup(env,&name)?.stringify());
                        i=end+1;
                        continue;
                    }
                }
            }
            out.push(chars[i]);
            i+=1;
        }
        Ok(out)
    }
    pub fn execute(&mut self,chunk:&Chunk)->DadResult<Value>{match self.run(chunk,self.globals.clone())?{Value::ReturnSignal(v)=>Ok(*v),v=>Ok(v)}}
    pub fn execute_file(&mut self,path:&Path)->DadResult<Value>{
        let mut canonical=std::fs::canonicalize(path).map_err(|e|DadError::runtime(format!("تعذر الوصول إلى الوحدة '{}': {e}",path.display())))?;
        if canonical.is_dir(){let package_root=canonical.clone();let manifest=crate::package::Manifest::parse(&package_root.join("dad.toml")).map_err(|e|DadError::runtime(format!("مجلد الحزمة لا يحتوي manifest صالحاً: {e}")))?;canonical=std::fs::canonicalize(package_root.join(manifest.entry)).map_err(|e|DadError::runtime(format!("ملف الدخول للحزمة غير موجود: {e}")))?;if !canonical.starts_with(&package_root){return Err(DadError::runtime("ملف دخول الحزمة يجب أن يبقى داخل مجلدها"));}}
        let source=std::fs::read_to_string(&canonical).map_err(|e|DadError::runtime(format!("تعذر قراءة الملف '{}': {e}",canonical.display())))?;
        self.run_module(canonical,source)
    }
    fn load_path(&mut self,path:&str)->DadResult<(PathBuf,String)>{
        let parent=self.module_stack.last().map(|p|p.display().to_string()).unwrap_or_default();
        if let Some((id,source))=self.embedded.get(&embedded_key(&parent,path)).cloned(){return Ok((PathBuf::from(id),source));}
        let base=self.module_stack.last().and_then(|p|p.parent());
        let target=resolve_module(base,path).ok_or_else(||DadError::runtime(format!("تعذر العثور على الوحدة أو الحزمة '{path}'")))?;
        let mut canonical=std::fs::canonicalize(&target).map_err(|e|DadError::runtime(format!("تعذر الوصول إلى الوحدة '{path}': {e}")))?;
        if canonical.is_dir(){let root=canonical.clone();let manifest=crate::package::Manifest::parse(&root.join("dad.toml")).map_err(|e|DadError::runtime(format!("مجلد الحزمة لا يحتوي manifest صالحاً: {e}")))?;canonical=std::fs::canonicalize(root.join(manifest.entry)).map_err(|e|DadError::runtime(format!("ملف الدخول للحزمة غير موجود: {e}")))?;if !canonical.starts_with(&root){return Err(DadError::runtime("ملف دخول الحزمة يجب أن يبقى داخل مجلدها"));}}
        let source=std::fs::read_to_string(&canonical).map_err(|e|DadError::runtime(format!("تعذر قراءة الملف '{}': {e}",canonical.display())))?;
        Ok((canonical,source))
    }
    /// يشغّل الوحدة في نطاق خاص ويعيد تعريفاتها العليا في قاموس.
    fn import_as(&mut self,path:&str)->DadResult<Value>{
        let (id,source)=self.load_path(path)?;
        if let Some(v)=self.aliased.get(&id){return Ok(v.clone());}
        let env=Environment::child(self.globals.clone());
        self.next_scope+=1;
        let old=std::mem::replace(&mut self.scope,(self.next_scope,Some(env.clone())));
        let result=self.run_module(id.clone(),source);
        self.scope=old;
        result?;
        let map:HashMap<String,Value>=env.borrow().values.iter().map(|(k,b)|(k.clone(),b.value.clone())).collect();
        let value=Value::Map(Rc::new(RefCell::new(map)));
        self.aliased.insert(id,value.clone());
        Ok(value)
    }
    pub fn run_embedded(&mut self)->DadResult<Value>{
        let (module_id,source)=self.embedded.get(EMBEDDED_ENTRY).cloned().ok_or_else(||DadError::runtime("التطبيق المضمن لا يحتوي ملف دخول"))?;
        self.run_module(PathBuf::from(module_id),source)
    }
    fn run_module(&mut self,canonical:PathBuf,source:String)->DadResult<Value>{
        let key=(self.scope.0,canonical.clone());if self.loaded_modules.contains(&key){return Ok(Value::Null);}
        if self.loading_modules.contains(&canonical){let chain=self.module_stack.iter().map(|p|p.display().to_string()).collect::<Vec<_>>().join(" -> ");return Err(DadError::runtime(format!("تم اكتشاف استيراد دائري: {chain} -> {}",canonical.display())));}
        let file=canonical.file_name().map(|f|f.to_string_lossy().into_owned()).filter(|f|f!="<entry>").unwrap_or_default();
        let at=|e:DadError|{let(l,c)=(e.line,e.column);e.attach(&source,&file,l,c)};
        let tokens=Lexer::new(&source).scan().map_err(at)?;let ast=Parser::new(tokens).parse().map_err(at)?;
        let chunk=Compiler::with_source(Rc::new(Source{file:file.clone(),text:source.clone()})).compile(&ast).map_err(at)?;
        self.loading_modules.insert(canonical.clone());self.module_stack.push(canonical.clone());
        let env=self.scope.1.clone().unwrap_or_else(||self.globals.clone());let result=self.run(&chunk,env);self.module_stack.pop();self.loading_modules.remove(&canonical);
        match result {Ok(v)=>{self.loaded_modules.insert(key);match v{Value::ReturnSignal(x)=>Ok(*x),x=>Ok(x)}},Err(e)=>Err(e)}
    }
    fn pop(&mut self)->DadResult<Value>{self.stack.pop().ok_or_else(||DadError::runtime("مكدس التنفيذ فارغ"))}
    fn run(&mut self,chunk:&Chunk,env:Env)->DadResult<Value>{
        let mut ip=0usize;let mut scopes=vec![env.clone()];let mut handlers:Vec<ExceptionHandler>=Vec::new();
        while ip<chunk.code.len(){if self.debug_mode{use std::io::{self,Write};loop{print!("\n[مصحح الضاد ip={ip}] (s=خطوة, c=متابعة, q=إنهاء) > ");let _=io::stdout().flush();let mut command=String::new();if io::stdin().read_line(&mut command).is_err(){self.debug_mode=false;break;}match command.trim(){"s"|"خطوة"=>break,"c"|"متابعة"=>{self.debug_mode=false;break;},"q"|"خروج"=>return Err(DadError::runtime("أوقف المستخدم التنفيذ من المصحح")),_=>println!("الأوامر: s خطوة واحدة، c متابعة التنفيذ، q إنهاء.")}}}self.steps+=1;self.stats.instructions=self.steps;if self.steps>self.max_steps{return Err(self.trace_error(DadError::runtime("تم تجاوز حد تعليمات التنفيذ؛ ارفع الحد بالخيار --max-steps عند تشغيل البرنامج")));}if self.debug_trace{self.trace_log.push(format!("{}: {:?}",ip,chunk.code[ip]));}let current=scopes.last().unwrap().clone();
            let step: DadResult<Option<usize>>=(||{match &chunk.code[ip]{
                Instruction::Constant(l)=>self.stack.push(match l{Literal::Number(n)=>Value::Number(*n),Literal::String(s)=>Value::String(Self::interpolate(s,&current)?),Literal::Bool(b)=>Value::Bool(*b),Literal::Null=>Value::Null}),
                Instruction::Load(n)=>self.stack.push(Self::lookup(&current,n)?),Instruction::Define(n,c)=>{let v=self.pop()?;self.define_user(&current,n.clone(),v,*c)?;},Instruction::Store(n)=>{let v=self.pop()?;let r=Self::assign(&current,n,v)?;self.stack.push(r);},Instruction::CheckMutable(n)=>{if Self::is_constant(&current,n){return Err(DadError::runtime(format!("لا يمكن تعديل عنصر داخل الثابت '{n}'")));}},Instruction::Pop=>{self.pop()?;},
                Instruction::EnterScope=>scopes.push(Environment::child(current)),Instruction::ExitScope=>{if scopes.len()>1{scopes.pop();}},
                Instruction::Negate=>{let v=self.pop()?;if let Value::Number(n)=v{self.stack.push(Value::Number(-n));}else{return Err(DadError::runtime("المعامل السالب يحتاج رقماً"));}},Instruction::Not=>{let v=self.pop()?;self.stack.push(Value::Bool(!v.truthy()));},
                Instruction::Jump(t)=>{let depth=chunk.scope_depths[*t];scopes.truncate(depth+1);return Ok(Some(*t));},
                Instruction::JumpIfFalse(t)=>{if !self.pop()?.truthy(){let depth=chunk.scope_depths[*t];scopes.truncate(depth+1);return Ok(Some(*t));}},
                Instruction::JumpIfFalseKeep(t)=>{let v=self.stack.last().ok_or_else(||DadError::runtime("مكدس التنفيذ فارغ"))?;if !v.truthy(){return Ok(Some(*t));}self.pop()?;},
                Instruction::JumpIfTrueKeep(t)=>{let v=self.stack.last().ok_or_else(||DadError::runtime("مكدس التنفيذ فارغ"))?;if v.truthy(){return Ok(Some(*t));}self.pop()?;},
                Instruction::Add|Instruction::Sub|Instruction::Mul|Instruction::Div|Instruction::Mod|Instruction::Equal|Instruction::NotEqual|Instruction::Less|Instruction::LessEqual|Instruction::Greater|Instruction::GreaterEqual|Instruction::And|Instruction::Or=>{let b=self.pop()?;let a=self.pop()?;self.stack.push(Self::binary(&chunk.code[ip],a,b)?);},
                Instruction::MakeFunction(n,p,c,line)=>{self.stack.push(Value::Function(Rc::new(UserFunction{name:n.clone(),params:p.clone(),chunk:c.clone(),closure:current.clone(),line:*line})));},
                Instruction::Call(argc)=>{
                    self.stats.calls+=1;
                    let mut args=Vec::new();
                    for _ in 0..*argc { args.push(self.pop()?); }
                    args.reverse();
                    let callee=self.pop()?;
                    let result=match callee {
                        Value::Function(f)=>{
                            if self.call_stack.len()>=self.max_call_depth{return Err(DadError::runtime(format!("تم تجاوز الحد الأقصى لعمق استدعاء الدوال ({})",self.max_call_depth)));}
                            if args.len()!=f.params.len(){return Err(DadError::runtime(format!("الدالة {} تحتاج {} وسيطاً",f.name,f.params.len())));}
                            let local=Environment::child(f.closure.clone());
                            for(n,v)in f.params.iter().zip(args){Self::define(&local,n.clone(),v,false)?;}
                            self.call_stack.push(format!("{} (تعريف السطر {})",f.name,f.line));
                            let execution=self.run(&f.chunk,local);
                            match execution {
                                Ok(value)=>{self.call_stack.pop();match value{Value::ReturnSignal(v)=>*v,x=>x}},
                                Err(error)=>{let traced=self.trace_error(error);self.call_stack.pop();return Err(traced);}
                            }
                        },
                        Value::Native(fun)=>fun(args,&mut self.host)?,
                        Value::Host(fun)=>fun(args,&mut self.host)?,
                        _=>return Err(DadError::runtime("القيمة المطلوبة ليست دالة")),
                    };
                    self.stack.push(result);
                },
                Instruction::Return=>{let v=self.pop()?;self.stack.push(v);return Ok(Some(usize::MAX));},
                Instruction::TryBegin(target,_error_name)=>{handlers.push(ExceptionHandler{target:*target,scope_depth:scopes.len(),stack_depth:self.stack.len()});},
                Instruction::CatchBegin(name)=>{let error=self.pop()?;Self::define(&current,name.clone(),error,true)?;},
                Instruction::TryEnd=>{handlers.pop().ok_or_else(||DadError::runtime("بنية حاول/امسك غير متوازنة"))?;},
                Instruction::Throw=>{let thrown=self.pop()?;return Err(DadError::runtime(format!("استثناء صريح: {}",thrown.stringify())));},
                Instruction::MakeArray(n)=>{let mut a=Vec::new();for _ in 0..*n{a.push(self.pop()?);}a.reverse();self.stack.push(Value::Array(Rc::new(RefCell::new(a))));},
                Instruction::MakeMap(keys)=>{let mut m=HashMap::new();for k in keys.iter().rev(){m.insert(k.clone(),self.pop()?);}self.stack.push(Value::Map(Rc::new(RefCell::new(m))));},
                Instruction::Index=>{let index=self.pop()?;let object=self.pop()?;self.stack.push(Self::get_index(object,index)?);},
                Instruction::SetIndex=>{let value=self.pop()?;let index=self.pop()?;let object=self.pop()?;Self::set_index(object,index,value.clone())?;self.stack.push(value);},
                Instruction::ForEach(name,value_name,sub)=>{
                    let iter=self.pop()?;let pair=value_name.is_some();
                    let number=|i:usize|Value::Number(i as f64);
                    // لقطة قبل البدء، فتعديل الحاوية داخل الحلقة لا يغيّر عدد اللفات.
                    let items:Vec<(Value,Option<Value>)>=match iter{
                        Value::Array(a)=>a.borrow().iter().cloned().enumerate().map(|(i,v)|if pair{(number(i),Some(v))}else{(v,None)}).collect(),
                        Value::String(s)=>s.chars().map(|c|Value::String(c.to_string())).enumerate().map(|(i,v)|if pair{(number(i),Some(v))}else{(v,None)}).collect(),
                        Value::Map(m)=>{let m=m.borrow();let mut keys:Vec<&String>=m.keys().collect();keys.sort();keys.into_iter().map(|k|(Value::String(k.clone()),pair.then(||m[k].clone()))).collect()},
                        _=>return Err(DadError::runtime("لكل تتطلب مصفوفة أو نصاً أو قاموساً"))};
                    for (first,second) in items{
                        let local=Environment::child(current.clone());Self::define(&local,name.clone(),first,false)?;
                        if let (Some(n),Some(v))=(value_name,second){Self::define(&local,n.clone(),v,false)?;}
                        match self.run(sub,local)?{Value::LoopBreak=>break,Value::LoopContinue=>continue,Value::ReturnSignal(v)=>{self.stack.push(*v);return Ok(Some(usize::MAX-3));},_=>{}}
                    }
                },
                Instruction::Finally(body,cleanup,on_continue)=>{
                    let depth=self.stack.len();
                    let result=self.run(body,current.clone());
                    self.stack.truncate(depth);
                    // خروج صريح من «أخيراً» (خطأ أو ارجع أو توقف) يغلب نتيجة «حاول».
                    let cleaned=self.run(cleanup,current.clone())?;
                    let outcome=if matches!(cleaned,Value::Null){result?}else{cleaned};
                    match outcome{
                        Value::ReturnSignal(v)=>{self.stack.push(*v);return Ok(Some(usize::MAX-3));},
                        Value::LoopBreak=>return Ok(Some(ip+2)),
                        Value::LoopContinue=>return Ok(Some(*on_continue)),
                        _=>{}
                    }
                },
                Instruction::Break=>return Ok(Some(usize::MAX-1)),Instruction::Continue=>return Ok(Some(usize::MAX-2)),
                Instruction::Import(path)=>{
                    let (id,source)=self.load_path(path)?;
                    self.run_module(id,source)?;
                },
                Instruction::ImportAs(path,alias)=>{let v=self.import_as(path)?;self.define_user(&current,alias.clone(),v,true)?;},
            }Ok(None)})();
            self.stats.peak_stack=self.stats.peak_stack.max(self.stack.len());
            match step {Err(e)=>{let (l,c)=chunk.positions.get(ip).copied().unwrap_or((0,0));let mut e=if e.line==0{e.attach(&chunk.source.text,&chunk.source.file,l,c)}else{e};if let Some(handler)=handlers.pop(){e.context.clear();self.stack.truncate(handler.stack_depth);scopes.truncate(handler.scope_depth.max(1));self.stack.push(Value::String(e.to_string()));ip=handler.target;continue;}return Err(self.trace_error(e));},Ok(Some(target)) if target==usize::MAX-1=>return Ok(Value::LoopBreak),Ok(Some(target)) if target==usize::MAX-2=>return Ok(Value::LoopContinue),Ok(Some(target)) if target==usize::MAX-3=>{let value=self.stack.pop().unwrap_or(Value::Null);return Ok(Value::ReturnSignal(Box::new(value)));},Ok(Some(target)) if target==usize::MAX=>{let value=self.stack.pop().unwrap_or(Value::Null);return Ok(Value::ReturnSignal(Box::new(value)));},Ok(Some(target))=>{ip=target;continue;},Ok(None)=>{}}
            ip+=1;
        }Ok(Value::Null)
    }
    fn trace_error(&self,mut e:DadError)->DadError{
        if self.call_stack.is_empty()||e.message.contains("تتبع الاستدعاءات"){return e;}
        let mut lines:Vec<(&String,usize)>=Vec::new();
        for name in self.call_stack.iter().rev(){match lines.last_mut(){Some((n,count)) if *n==name=>*count+=1,_=>lines.push((name,1))}}
        let total=lines.len();
        let mut trace=lines.iter().take(20).map(|(n,count)|if *count>1{format!("  في الدالة '{n}' (تكررت {count} مرة)")}else{format!("  في الدالة '{n}'")}).collect::<Vec<_>>().join("\n");
        if total>20{trace.push_str(&format!("\n  … و{} مستوى آخر",total-20));}
        e.message=format!("{}\nتتبع الاستدعاءات:\n{}",e.message,trace);e
    }
    fn index_number(v:Value)->DadResult<usize>{if let Value::Number(n)=v{if n>=0.0&&n.fract()==0.0{Ok(n as usize)}else{Err(DadError::runtime("فهرس المصفوفة يجب أن يكون عدداً صحيحاً غير سالب"))}}else{Err(DadError::runtime("فهرس المصفوفة يجب أن يكون رقماً"))}}
    fn get_index(object:Value,index:Value)->DadResult<Value>{match object{Value::Array(a)=>{let i=Self::index_number(index)?;a.borrow().get(i).cloned().ok_or_else(||DadError::runtime(format!("فهرس المصفوفة خارج الحدود: {i}")))},Value::Map(m)=>{if let Value::String(k)=index{m.borrow().get(&k).cloned().ok_or_else(||DadError::runtime(format!("مفتاح القاموس غير موجود: {k}")))}else{Err(DadError::runtime("مفتاح القاموس يجب أن يكون نصاً"))}},Value::String(s)=>{let i=Self::index_number(index)?;s.chars().nth(i).map(|c|Value::String(c.to_string())).ok_or_else(||DadError::runtime("فهرس النص خارج الحدود"))},_=>Err(DadError::runtime("لا يمكن فهرسة هذه القيمة"))}}
    fn set_index(object:Value,index:Value,value:Value)->DadResult<()>{match object{Value::Array(a)=>{let i=Self::index_number(index)?;let mut a=a.borrow_mut();if i>=a.len(){return Err(DadError::runtime(format!("فهرس المصفوفة خارج الحدود: {i}")));}a[i]=value;Ok(())},Value::Map(m)=>{if let Value::String(k)=index{m.borrow_mut().insert(k,value);Ok(())}else{Err(DadError::runtime("مفتاح القاموس يجب أن يكون نصاً"))}},_=>Err(DadError::runtime("يمكن تعديل عناصر المصفوفة والقاموس فقط"))}}
    fn binary(i:&Instruction,a:Value,b:Value)->DadResult<Value>{use Instruction::*;match i{Add=>match(a,b){(Value::Number(x),Value::Number(y))=>Ok(Value::Number(x+y)),(Value::String(x),y)=>Ok(Value::String(x+&y.stringify())),(x,Value::String(y))=>Ok(Value::String(x.stringify()+&y)),_=>Err(DadError::runtime("+ يقبل رقمين أو نصاً"))},Sub|Mul|Div|Mod|Less|LessEqual|Greater|GreaterEqual=>{let(x,y)=match(a,b){(Value::Number(x),Value::Number(y))=>(x,y),_=>return Err(DadError::runtime("هذه العملية تتطلب رقمين"))};if matches!(i,Div|Mod)&&y==0.0{return Err(DadError::runtime("القسمة على صفر غير مسموحة"));}Ok(match i{Sub=>Value::Number(x-y),Mul=>Value::Number(x*y),Div=>Value::Number(x/y),Mod=>Value::Number(x%y),Less=>Value::Bool(x<y),LessEqual=>Value::Bool(x<=y),Greater=>Value::Bool(x>y),GreaterEqual=>Value::Bool(x>=y),_=>Value::Null})},Equal|NotEqual=>{let eq=match(&a,&b){(Value::Null,Value::Null)=>true,(Value::Bool(x),Value::Bool(y))=>x==y,(Value::Number(x),Value::Number(y))=>x==y,(Value::String(x),Value::String(y))=>x==y,_=>false};Ok(Value::Bool(if matches!(i,Equal){eq}else{!eq}))},And=>Ok(Value::Bool(a.truthy()&&b.truthy())),Or=>Ok(Value::Bool(a.truthy()||b.truthy())),_=>Err(DadError::runtime("عملية داخلية غير معروفة"))}}
}
