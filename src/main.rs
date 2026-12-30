mod ast; mod compiler; mod error; mod gui; mod json; mod lexer; mod package; mod parser; mod prelude; mod stdlib; mod token; mod vm;
use crate::compiler::Compiler;
use crate::error::DadResult;
use crate::lexer::Lexer;
use crate::parser::Parser;
use crate::vm::{Binding, Value, Vm};
use std::env;
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;

const APP_MAGIC: &[u8; 8] = b"DADAPP01";
const APP_MAGIC_V2: &[u8; 8] = b"DADAPP02";
const APP_TRAILER_LEN: u64 = 16;

fn compile_source(source:&str)->DadResult<crate::compiler::Chunk>{let tokens=Lexer::new(source).scan()?;let mut parser=Parser::new(tokens);let ast=parser.parse()?;Compiler::with_source(std::rc::Rc::new(crate::compiler::Source{file:String::new(),text:source.to_string()})).compile(&ast)}
fn with_line(source:&str,e:crate::error::DadError)->crate::error::DadError{let(l,c)=(e.line,e.column);e.attach(source,"",l,c)}
fn run_source(source:&str,vm:&mut Vm,check:bool)->DadResult<()> {let chunk=compile_source(source).map_err(|e|with_line(source,e))?;if !check{vm.execute(&chunk)?;}Ok(())}
fn set_arguments(vm:&mut Vm,args:impl IntoIterator<Item=String>){
    let values=args.into_iter().map(Value::String).collect();
    vm.globals.borrow_mut().values.insert("وسائط".into(),Binding{value:Value::Array(std::rc::Rc::new(std::cell::RefCell::new(values))),constant:true});
}
fn emit_output(vm:&mut Vm){for output in vm.host.output.drain(..){println!("{output}");}}
fn repl(){let mut vm=Vm::new();stdlib::install(&mut vm);set_arguments(&mut vm,std::iter::empty());println!("الضاد dad-lang {} — اكتب خروج لإنهاء الجلسة", env!("CARGO_PKG_VERSION"));let stdin=io::stdin();loop{print!("ضاد> ");io::stdout().flush().ok();let mut line=String::new();if stdin.read_line(&mut line).is_err()||line.trim()=="خروج"{break;}if line.trim().is_empty(){continue;}if let Err(e)=run_source(&line,&mut vm,false){eprintln!("{e}");}emit_output(&mut vm);}}
fn help(){println!("الضاد dad-lang {}

الاستخدام:
  dad <ملف.dad> [وسائط...] [--check] [--trace] [--debug] [--stats]
  dad build <ملف.dad> -o <تطبيق.exe>
  dad                         الوضع التفاعلي REPL
  dad pkg init [name]         إنشاء مشروع dad.toml
  dad pkg install <folder>    تثبيت حزمة محلية
  dad pkg list                عرض الحزم المثبتة
  dad pkg pack                تجهيز مجلد للتوزيع
  dad api-doc [output.md]     توليد توثيق واجهة المضيف
  dad --help                  عرض المساعدة
  dad --version               عرض رقم الإصدار

دوال التشغيل: وسائط، اخرج([كود])، انتظر(مللي)
خيارات التشغيل: --check، --trace، --debug، --stats، --max-steps <عدد>",env!("CARGO_PKG_VERSION"));}

fn push_archive_field(out: &mut Vec<u8>, value: &str) {
    out.extend_from_slice(&(value.len() as u32).to_le_bytes());
    out.extend_from_slice(value.as_bytes());
}
fn encode_archive(entry_source: &str, modules: &[(String, String, String)]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&((modules.len() + 1) as u32).to_le_bytes());
    push_archive_field(&mut out, crate::vm::EMBEDDED_ENTRY);
    push_archive_field(&mut out, "<entry>");
    push_archive_field(&mut out, entry_source);
    for (name, id, source) in modules { push_archive_field(&mut out, name); push_archive_field(&mut out, id); push_archive_field(&mut out, source); }
    out
}
fn decode_archive(bytes: &[u8]) -> io::Result<std::collections::HashMap<String, (String, String)>> {
    let mut cursor = 0usize;
    let mut take = |count: usize| -> io::Result<&[u8]> {
        if cursor + count > bytes.len() { return Err(io::Error::new(io::ErrorKind::InvalidData, "embedded archive is truncated")); }
        let slice = &bytes[cursor..cursor + count];
        cursor += count;
        Ok(slice)
    };
    let count = u32::from_le_bytes(take(4)?.try_into().unwrap()) as usize;
    let mut modules = std::collections::HashMap::new();
    for _ in 0..count {
        let name_len = u32::from_le_bytes(take(4)?.try_into().unwrap()) as usize;
        let name = String::from_utf8(take(name_len)?.to_vec()).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("embedded module name is not UTF-8: {e}")))?;
        let id_len = u32::from_le_bytes(take(4)?.try_into().unwrap()) as usize;
        let id = String::from_utf8(take(id_len)?.to_vec()).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("embedded module id is not UTF-8: {e}")))?;
        let source_len = u32::from_le_bytes(take(4)?.try_into().unwrap()) as usize;
        let source = String::from_utf8(take(source_len)?.to_vec()).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("embedded .dad source is not UTF-8: {e}")))?;
        modules.insert(name, (id, source));
    }
    Ok(modules)
}
fn read_embedded_app() -> io::Result<Option<std::collections::HashMap<String, (String, String)>>> {
    let exe=env::current_exe()?; let mut file=fs::File::open(exe)?; let size=file.metadata()?.len();
    if size<APP_TRAILER_LEN{return Ok(None);} file.seek(SeekFrom::End(-(APP_TRAILER_LEN as i64)))?;
    let mut trailer=[0u8;16];file.read_exact(&mut trailer)?;
    let legacy = &trailer[..8]==APP_MAGIC;
    if !legacy && &trailer[..8]!=APP_MAGIC_V2 {return Ok(None);}
    let len=u64::from_le_bytes(trailer[8..16].try_into().unwrap());
    if len>size-APP_TRAILER_LEN{return Ok(None);}
    file.seek(SeekFrom::Start(size-APP_TRAILER_LEN-len))?;
    let mut bytes=vec![0u8;usize::try_from(len).map_err(|_|io::Error::new(io::ErrorKind::InvalidData,"embedded source too large"))?];
    file.read_exact(&mut bytes)?;
    if legacy {
        let source=String::from_utf8(bytes).map_err(|e|io::Error::new(io::ErrorKind::InvalidData,format!("embedded .dad source is not UTF-8: {e}")))?;
        let mut modules=std::collections::HashMap::new();
        modules.insert(crate::vm::EMBEDDED_ENTRY.to_string(),("<entry>".to_string(),source));
        return Ok(Some(modules));
    }
    Ok(Some(decode_archive(&bytes)?))
}
fn collect_modules(source: &str, parent_id: &str, base_dir: &Path, out: &mut Vec<(String, String, String)>, seen: &mut std::collections::HashSet<std::path::PathBuf>) {
    let tokens = match Lexer::new(source).scan() { Ok(tokens) => tokens, Err(_) => return };
    for (index, token) in tokens.iter().enumerate() {
        if !matches!(token.kind, crate::token::TokenKind::Import) { continue; }
        let path = match tokens.get(index + 1).map(|t| &t.kind) { Some(crate::token::TokenKind::String(text)) => text.clone(), _ => continue };
        let key = crate::vm::embedded_key(parent_id, &path);
        if out.iter().any(|(name, _, _)| name == &key) { continue; }
        let resolved = match crate::vm::resolve_module(Some(base_dir), &path) { Some(path) => path, None => continue };
        let module_id = resolved.canonicalize().unwrap_or_else(|_| resolved.clone()).display().to_string();
        if let Ok(module_source) = fs::read_to_string(&resolved) {
            out.push((key, module_id.clone(), module_source.clone()));
            if seen.insert(resolved.clone()) {
                let child_base = resolved.parent().unwrap_or(base_dir).to_path_buf();
                collect_modules(&module_source, &module_id, &child_base, out, seen);
            }
        }
    }
}
fn build_app(source_path:&Path,output_path:&Path)->Result<(),String>{
    let source=fs::read_to_string(source_path).map_err(|e|format!("تعذرت قراءة البرنامج '{}': {e}",source_path.display()))?;
    compile_source(&source).map_err(|e|format!("لا يمكن تصدير برنامج يحتوي أخطاء: {e}"))?;
    let current=env::current_exe().map_err(|e|format!("تعذر تحديد dad.exe الحالي: {e}"))?;
    let output_abs=if output_path.is_absolute(){output_path.to_path_buf()}else{env::current_dir().map_err(|e|e.to_string())?.join(output_path)};
    if current.canonicalize().ok()==output_abs.canonicalize().ok() && output_abs.exists(){return Err("لا يمكن استبدال الملف التنفيذي الجاري تشغيله".into());}
    if let Some(parent)=output_abs.parent(){fs::create_dir_all(parent).map_err(|e|format!("تعذر إنشاء مجلد الإخراج: {e}"))?;}
    fs::copy(&current,&output_abs).map_err(|e|format!("تعذر نسخ dad.exe: {e}"))?;
    let base_dir=source_path.parent().unwrap_or_else(||Path::new(".")).to_path_buf();
    let mut modules=Vec::new();
    let mut seen=std::collections::HashSet::new();
    if let Ok(canonical)=fs::canonicalize(source_path){seen.insert(canonical);}
    collect_modules(&source,"<entry>",&base_dir,&mut modules,&mut seen);
    let payload=encode_archive(&source,&modules);
    let append_result=(||->io::Result<()>{let mut out=OpenOptions::new().append(true).open(&output_abs)?;out.write_all(&payload)?;out.write_all(APP_MAGIC_V2)?;out.write_all(&(payload.len() as u64).to_le_bytes())?;out.flush()?;Ok(())})();
    if let Err(e)=append_result{let _=fs::remove_file(&output_abs);return Err(format!("تعذر إلحاق البرنامج بالملف التنفيذي: {e}"));}
    println!("تم إنشاء التطبيق: {} ({} بايت مصدر، {} وحدة مضمنة)",output_abs.display(),source.len(),modules.len());
    println!("شغّله مباشرة؛ لا يحتاج ملف .dad أو تثبيت Rust."); Ok(())
}

fn main(){
    // مكدس أكبر حتى يعمل حد عمق الدوال بأمان على ويندوز.
    let worker=std::thread::Builder::new().stack_size(64*1024*1024).spawn(run_cli).expect("تعذر بدء المفسر");
    if worker.join().is_err(){std::process::exit(101);}
}
fn run_cli(){
    // Bundled applications run before normal CLI argument handling.
    match read_embedded_app(){
        Ok(Some(modules))=>{let mut vm=Vm::new();stdlib::install(&mut vm);vm.embedded=modules;set_arguments(&mut vm,env::args().skip(1));match vm.run_embedded(){Ok(_)=>emit_output(&mut vm),Err(e)=>{eprintln!("{e}");std::process::exit(1);}}return;},
        Ok(None)=>{},Err(e)=>{eprintln!("تعذر فحص بيانات التطبيق المضمنة: {e}");std::process::exit(1);}
    }
    let args:Vec<String>=env::args().collect();
    if args.len()==1{repl();return;}
    if args.iter().any(|a|a=="--version"||a=="-V") { println!("dad {}",env!("CARGO_PKG_VERSION")); return; }
    let max_steps=args.iter().position(|a|a=="--max-steps").and_then(|i|args.get(i+1)).and_then(|v|v.parse::<u64>().ok());
    if args.iter().any(|a|a=="--help"||a=="-h") { help(); return; }
    if args.get(1).map(String::as_str)==Some("build") {
        let Some(source)=args.get(2) else {eprintln!("استخدم: dad build <ملف.dad> -o <تطبيق.exe>");std::process::exit(2);};
        let output=if let Some(i)=args.iter().position(|a|a=="-o"||a=="--output"){args.get(i+1)}else{None};
        let Some(output)=output else {eprintln!("يجب تحديد مسار الإخراج باستخدام -o <تطبيق.exe>");std::process::exit(2);};
        if let Err(e)=build_app(Path::new(source),Path::new(output)){eprintln!("فشل التصدير: {e}");std::process::exit(1);}return;
    }
    if args.get(1).map(String::as_str)==Some("pkg") {
        let result=match args.get(2).map(String::as_str){Some("init")=>package::init(args.get(3).map(String::as_str)),Some("install")=>args.get(3).map(|p|package::install(Path::new(p))).unwrap_or_else(||Err("استخدم dad pkg install <folder>".into())),Some("list")=>package::list(),Some("pack")=>package::pack(),_=>Err("أمر الحزم: init أو install أو list أو pack".into())};
        if let Err(e)=result{eprintln!("خطأ الحزم: {e}");std::process::exit(1);}return;
    }
    if args.get(1).map(String::as_str)==Some("api-doc") {
        let mut vm=Vm::new();stdlib::install(&mut vm);let doc=vm.host_api_markdown();let output=args.get(2).cloned().unwrap_or_else(||"docs/HOST_API.md".into());
        if let Some(parent)=Path::new(&output).parent(){if !parent.as_os_str().is_empty(){if let Err(e)=fs::create_dir_all(parent){eprintln!("تعذر إنشاء مجلد التوثيق: {e}");std::process::exit(1);}}}
        if let Err(e)=fs::write(&output,doc){eprintln!("تعذر كتابة التوثيق: {e}");std::process::exit(1);}println!("تم إنشاء توثيق API في {output}");return;
    }
    let flags=["--check","--trace","--debug","--stats"];
    let limit_index=args.iter().position(|a|a=="--max-steps");
    let positional:Vec<&String>=args.iter().enumerate().skip(1).filter(|(index,arg)|!flags.contains(&arg.as_str()) && Some(*index)!=limit_index && Some(*index)!=limit_index.map(|i|i+1)).map(|(_,arg)|arg).collect();
    let Some(path)=positional.first().map(|value|value.as_str()) else {eprintln!("لم يتم تحديد ملف. استخدم dad --help للمساعدة.");std::process::exit(2);};
    let script_index=args.iter().position(|a|a==path).unwrap_or(1);
    let check=args.iter().any(|a|a=="--check");let trace=args.iter().any(|a|a=="--trace");let debug=args.iter().any(|a|a=="--debug");let show_stats=args.iter().any(|a|a=="--stats");
    match fs::read_to_string(path){Ok(src)=>{let mut vm=Vm::new();stdlib::install(&mut vm);if let Some(limit)=max_steps{vm.max_steps=limit;}set_arguments(&mut vm,args.iter().enumerate().skip(script_index+1).filter(|(index,arg)|!flags.contains(&arg.as_str()) && arg.as_str()!="--" && Some(*index)!=limit_index && Some(*index)!=limit_index.map(|i|i+1)).map(|(_,arg)|arg).cloned());vm.debug_trace=trace;vm.debug_mode=debug;
        let result=if check{run_source(&src,&mut vm,true)}else{vm.execute_file(Path::new(path)).map(|_|())};
        match result{Ok(())=>{if check{println!("الفحص ناجح: لا توجد أخطاء معجمية أو نحوية أو ترجميّة.");}else{emit_output(&mut vm);}if trace{for line in &vm.trace_log{eprintln!("[تتبع] {line}");}}if show_stats{eprintln!("إحصاءات VM: تعليمات={}، استدعاءات={}، أقصى مكدس={}",vm.stats.instructions,vm.stats.calls,vm.stats.peak_stack);}},Err(e)=>{eprintln!("{e}");if trace{for line in &vm.trace_log{eprintln!("[تتبع] {line}");}}std::process::exit(1);}}
    },Err(e)=>{eprintln!("تعذر فتح الملف '{path}': {e}");std::process::exit(1);}}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vm::{Value,HostContext};
    fn execute(src:&str)->(Vm,Result<(),String>){let mut vm=Vm::new();stdlib::install(&mut vm);let r=run_source(src,&mut vm,false).map_err(|e|e.to_string());(vm,r)}
    #[test] fn constants_cannot_be_reassigned(){let(_,r)=execute("ثابت س = 3\nس = 4");assert!(r.unwrap_err().contains("لا يمكن تعديل الثابت"));}
    #[test] fn functions_can_update_outer_binding(){let(vm,r)=execute("متغير رصيد = 100\nدالة زيادة(قيمة) { رصيد = رصيد + قيمة\n ارجع رصيد }\nاطبع(زيادة(50))");assert!(r.is_ok(),"{r:?}");assert_eq!(vm.host.output,vec!["150"]);}
    #[test] fn conditional_executes_branch(){let(vm,r)=execute("اذا 5 > 2 { اطبع(\"نعم\") } والا { اطبع(\"لا\") }");assert!(r.is_ok(),"{r:?}");assert_eq!(vm.host.output,vec!["نعم"]);}
    #[test] fn while_loop_runs(){let(vm,r)=execute("متغير ع = 0\nطالما ع < 3 { ع = ع + 1 }\nاطبع(ع)");assert!(r.is_ok(),"{r:?}");assert_eq!(vm.host.output,vec!["3"]);}
    #[test] fn for_loop_iterates_arrays(){let(vm,r)=execute("متغير مجموع = 0\nلكل عنصر في [1, 2, 3] { مجموع = مجموع + عنصر }\nاطبع(مجموع)");assert!(r.is_ok(),"{r:?}");assert_eq!(vm.host.output,vec!["6"]);}
    #[test] fn nested_indexing_and_mutation_work(){let(vm,r)=execute("متغير م = [[1, 2], [3, 4]]\nم[0][1] = 9\nاطبع(م[0][1])");assert!(r.is_ok(),"{r:?}");assert_eq!(vm.host.output,vec!["9"]);}
    #[test] fn map_indexing_and_insertion_work(){let(vm,r)=execute("متغير ق = {\"اسم\": \"ضاد\"}\nق[\"اصدار\"] = 2\nاطبع(ق[\"اسم\"])\nاطبع(ق[\"اصدار\"])");assert!(r.is_ok(),"{r:?}");assert_eq!(vm.host.output,vec!["ضاد","2"]);}
    #[test] fn constant_container_cannot_be_mutated(){let(_,r)=execute("ثابت م = [1, 2]\nم[0] = 9");assert!(r.unwrap_err().contains("الثابت"));}
    #[test] fn foreach_break_and_continue_work(){let(vm,r)=execute("متغير مجموع = 0\nلكل ع في [1, 2, 3, 4, 5] { اذا ع == 2 { استمر } اذا ع == 5 { توقف } مجموع = مجموع + ع }\nاطبع(مجموع)");assert!(r.is_ok(),"{r:?}");assert_eq!(vm.host.output,vec!["8"]);}
    #[test] fn nested_loop_break_is_local(){let(vm,r)=execute("متغير مجموع = 0\nلكل ع في [1, 2, 3] { متغير داخلي = 0\nطالما داخلي < 5 { داخلي = داخلي + 1 اذا داخلي == 2 { توقف } } مجموع = مجموع + داخلي }\nاطبع(مجموع)");assert!(r.is_ok(),"{r:?}");assert_eq!(vm.host.output,vec!["6"]);}
    #[test] fn while_break_and_continue_work(){let(vm,r)=execute("متغير ع = 0\nمتغير مجموع = 0\nطالما ع < 8 { ع = ع + 1 اذا ع == 2 { استمر } اذا ع == 6 { توقف } مجموع = مجموع + ع }\nاطبع(مجموع)");assert!(r.is_ok(),"{r:?}");assert_eq!(vm.host.output,vec!["13"]);}
    #[test] fn logical_operators_short_circuit(){let(vm,r)=execute("اطبع(غلط && غير_معرف())\nاطبع(صح || غير_معرف())");assert!(r.is_ok(),"{r:?}");assert_eq!(vm.host.output,vec!["غلط","صح"]);}
    #[test] fn modules_import_once_and_run(){let root=std::env::temp_dir().join(format!("dad_module_test_{}",std::process::id()));fs::create_dir_all(&root).unwrap();fs::write(root.join("unit.dad"),"اطبع(\"تم الاستيراد\")\nمتغير قيمة_وحدة = 17").unwrap();fs::write(root.join("main.dad"),"استورد \"unit.dad\"\nاستورد \"unit.dad\"\nاطبع(قيمة_وحدة)").unwrap();let mut vm=Vm::new();stdlib::install(&mut vm);let result=vm.execute_file(&root.join("main.dad"));assert!(result.is_ok(),"module execution failed");assert_eq!(vm.host.output,vec!["تم الاستيراد","17"]);fs::remove_dir_all(root).unwrap();}
    #[test] fn circular_import_is_rejected(){let root=std::env::temp_dir().join(format!("dad_cycle_test_{}",std::process::id()));fs::create_dir_all(&root).unwrap();fs::write(root.join("a.dad"),"استورد \"b.dad\"").unwrap();fs::write(root.join("b.dad"),"استورد \"a.dad\"").unwrap();let mut vm=Vm::new();stdlib::install(&mut vm);let e=vm.execute_file(&root.join("a.dad")).err().expect("circular import should fail");assert!(e.message.contains("استيراد دائري"));fs::remove_dir_all(root).unwrap();}
    #[test] fn runtime_stack_trace_names_nested_functions(){let(_,r)=execute("دالة داخلية() { ارجع 1 / 0 }\nدالة خارجية() { ارجع داخلية() }\nخارجية()");let e=r.unwrap_err();assert!(e.contains("تتبع الاستدعاءات"));assert!(e.contains("داخلية"));assert!(e.contains("خارجية"));assert!(e.contains("السطر"));}
    fn host_echo(args:Vec<Value>,_:&mut HostContext)->crate::error::DadResult<Value>{Ok(args.into_iter().next().unwrap_or(Value::Null))}
    #[test] fn host_function_can_be_registered_and_called(){let mut vm=Vm::new();stdlib::install(&mut vm);vm.define_host("صدى",host_echo);let r=run_source("اطبع(صدى(\"جاهز\"))",&mut vm,false);assert!(r.is_ok(),"{r:?}");assert_eq!(vm.host.output,vec!["جاهز"]);}
    #[test] fn native_functions_are_registered_and_called(){let(vm,r)=execute("اطبع(طول(\"ضاد\"))");assert!(r.is_ok(),"{r:?}");assert_eq!(vm.host.output,vec!["3"]);}
    #[test] fn try_catches_runtime_errors(){let(vm,r)=execute("حاول { متغير س = 1 / 0 } امسك(خطأ) { اطبع(خطأ) }");assert!(r.is_ok(),"{r:?}");assert!(vm.host.output[0].contains("القسمة على صفر"));}
    #[test] fn explicit_throw_is_caught(){let(vm,r)=execute("حاول { ارم \"مشكلة مخصصة\" } امسك(خطأ) { اطبع(خطأ) }");assert!(r.is_ok(),"{r:?}");assert!(vm.host.output[0].contains("مشكلة مخصصة"));}
    #[test] fn nested_try_catches_nearest_handler(){let(vm,r)=execute("حاول { حاول { ارم \"داخلي\" } امسك(هـ) { اطبع(هـ) } } امسك(خ) { اطبع(\"خارجي\") }");assert!(r.is_ok(),"{r:?}");assert_eq!(vm.host.output.len(),1);assert!(vm.host.output[0].contains("داخلي"));}
    #[test] fn error_after_catch_does_not_reenter_old_handler(){let(vm,r)=execute("حاول { ارم \"التقط\" } امسك(خ) { اطبع(خ) } اطبع(1 / 0)");assert!(r.is_err());assert_eq!(vm.host.output.len(),1);}
    #[test] fn host_api_docs_are_generated(){let mut vm=Vm::new();stdlib::install(&mut vm);let docs=vm.host_api_markdown();assert!(docs.contains("## اطبع"));assert!(docs.contains("## طول"));}
    #[test] fn break_inside_loop_nested_in_try_keeps_outer_handler(){let(vm,r)=execute("متغير ع = 0\nحاول { طالما ع < 4 { ع = ع + 1 اذا ع == 2 { توقف } } اطبع(\"تم\") } امسك(خ) { اطبع(خ) } اطبع(ع)");assert!(r.is_ok(),"{r:?}");assert_eq!(vm.host.output,vec!["تم","2"]);}
    #[test] fn break_inside_try_nested_in_loop_closes_handler(){let(vm,r)=execute("متغير ع = 0\nطالما ع < 4 { ع = ع + 1 حاول { اذا ع == 2 { توقف } } امسك(خ) { اطبع(خ) } } اطبع(ع)");assert!(r.is_ok(),"{r:?}");assert_eq!(vm.host.output,vec!["2"]);}
    #[test] fn debugger_trace_and_stats_are_recorded(){let mut vm=Vm::new();stdlib::install(&mut vm);vm.debug_trace=true;let r=run_source("اطبع(1 + 2)",&mut vm,false);assert!(r.is_ok());assert!(!vm.trace_log.is_empty());assert!(vm.stats.instructions>0);}
    #[test] fn boolean_false_keyword_is_galt_and_error_is_identifier(){let(vm,r)=execute("متغير خطأ = \"اسم عادي\"\nاطبع(خطأ)\nاطبع(غلط)");assert!(r.is_ok(),"{r:?}");assert_eq!(vm.host.output,vec!["اسم عادي","غلط"]);}
    #[test] fn string_interpolation_reads_lexical_scope(){let(vm,r)=execute("متغير الاسم = \"أحمد\"\nدالة تحية() { متغير العمر = 16\n ارجع \"${الاسم} ${العمر}\" }\nاطبع(تحية())");assert!(r.is_ok(),"{r:?}");assert_eq!(vm.host.output,vec!["أحمد 16"]);}
    #[test] fn standard_library_text_array_map_and_math_functions_work(){let(vm,r)=execute(r#"متغير نص_مقسم = اقسم("أ،ب،ج", "،")
اضف(نص_مقسم, "د")
صنف(نص_مقسم)
اطبع(ادمج(نص_مقسم, "-"))
اطبع(استبدل("ضاد لغة", "لغة", "برمجة"))
اطبع(يحتوي(نص_مقسم, "ج"))
اطبع(قص("  ضاد  "))
متغير قاموس = {"أ": 1, "ب": 2}
اطبع(طول(مفاتيح(قاموس)))
احذف_مفتاح(قاموس, "أ")
اطبع(طول(قيم(قاموس)))
اطبع(جذر(81), مطلق(-3), قرب(2.6), أرضية(2.9), سقف(2.1), أصغر(2, 5), أكبر(2, 5))"#);assert!(r.is_ok(),"{r:?}");assert_eq!(vm.host.output,vec!["أ-ب-ج-د","ضاد برمجة","صح","ضاد","2","1","9 3 3 2 3 2 5"]);}
    #[test] fn standard_library_file_functions_roundtrip(){let dir=std::env::temp_dir().join(format!("dad_stdlib_{}_{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));fs::create_dir_all(&dir).unwrap();let file=dir.join("notes.txt");let path=file.to_string_lossy().replace('\\', "/");let source=format!("اكتب_ملف(\"{}\", \"أول\")\nألحق_ملف(\"{}\", \" ثاني\")\nاطبع(يوجد_ملف(\"{}\"))\nاطبع(اقرأ_ملف(\"{}\"))",path,path,path,path);let(vm,r)=execute(&source);assert!(r.is_ok(),"{r:?}");assert_eq!(vm.host.output,vec!["صح","أول ثاني"]);fs::remove_dir_all(dir).unwrap();}
    #[test] fn standard_library_mutators_respect_constant_bindings(){let(_,r)=execute("ثابت عناصر = [1, 2]\nاضف(عناصر, 3)");assert!(r.unwrap_err().contains("الثابت"));}
    #[test] fn short_circuit_false_stringification_uses_galt(){let(vm,r)=execute("اطبع(غلط && غير_معرف())");assert!(r.is_ok(),"{r:?}");assert_eq!(vm.host.output,vec!["غلط"]);}
    #[test]
    fn standard_library_remaining_helpers_work() {
        let path = std::env::temp_dir()
            .join(format!("dad_stdlib_dir_{}_{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()))
            .to_string_lossy().replace('\\', "/");
        let source = r#"متغير أ = [3, 1, 2]
اعكس(أ)
اطبع(أ)
متغير محذوف = احذف(أ, 0)
اطبع(محذوف)
اطبع(يبدأ_ب("الضاد", "ال"), ينتهي_ب("الضاد", "ضاد"))
أنشئ_مجلد("PATH_HERE")
اطبع(يحتوي({"مفتاح": 1}, "مفتاح"))"#.replace("PATH_HERE", &path);
        let (vm, result) = execute(&source);
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(vm.host.output, vec!["[2, 1, 3]", "2", "صح صح", "صح"]);
        let _ = fs::remove_dir_all(&path);
    }
    #[test] fn random_builtin_returns_value_in_requested_range(){let(vm,r)=execute("متغير ع = عشوائي(5)\nاطبع(ع >= 0 && ع < 5)");assert!(r.is_ok(),"{r:?}");assert_eq!(vm.host.output,vec!["صح"]);}
    #[test] fn package_manifest_roundtrips(){let dir=std::env::temp_dir().join(format!("dad_manifest_{}",std::process::id()));fs::create_dir_all(&dir).unwrap();crate::package::Manifest::write(&dir.join("dad.toml"),"test-lib").unwrap();let m=crate::package::Manifest::parse(&dir.join("dad.toml")).unwrap();assert_eq!(m.name,"test-lib");assert_eq!(m.entry,"src/main.dad");fs::remove_dir_all(dir).unwrap();}
    #[test] fn unicode_substring_and_helpers_work(){let(vm,r)=execute("اطبع(جزء_من(\"الضاد\", 1, 2))\nاطبع(فهرس([4, 8, 9], 8))\nاطبع(فهرس([4], 3))\nاطبع(خالي(لاشئ), خالي(\"\"), منطقي(0), منطقي(\"\"), منطقي(2))\nاطبع(مدى(2, 5))\nاطبع(شيل_فراغات(\"  أهلاً  \"))");assert!(r.is_ok(),"{r:?}");assert_eq!(vm.host.output,vec!["لض","1","-1","صح صح غلط غلط صح","[2, 3, 4]","أهلاً"]);}
    #[test] fn closures_capture_and_run_through_prelude(){let(vm,r)=execute("متغير أرقام = [1, 2, 3]\nاطبع(خريطة(أرقام, دالة(س) { ارجع س * س }))\nاطبع(فلتر(أرقام, دالة(س) { ارجع س > 1 }))\nاطبع(اختزل(أرقام, 0, دالة(أ, ب) { ارجع أ + ب }))");assert!(r.is_ok(),"{r:?}");assert_eq!(vm.host.output,vec!["[1, 4, 9]","[2, 3]","6"]);}
    #[test] fn closures_read_outer_variables_live(){let(vm,r)=execute("متغير س = 1\nمتغير د = دالة() { ارجع س }\nس = 9\nاطبع(د())");assert!(r.is_ok(),"{r:?}");assert_eq!(vm.host.output,vec!["9"]);}
    #[test] fn custom_sort_uses_comparator(){let(vm,r)=execute("اطبع(صنف_ب([3, 1, 2], دالة(أ, ب) { ارجع ب - أ }))");assert!(r.is_ok(),"{r:?}");assert_eq!(vm.host.output,vec!["[3, 2, 1]"]);}
    #[test] fn json_round_trip_keeps_types(){let(vm,r)=execute("متغير ب = حلل_جيسون('{\"س\": 1, \"ص\": [true, null, \"نص\"]}')\nاطبع(ب[\"س\"], ب[\"ص\"][0], ب[\"ص\"][1], ب[\"ص\"][2])\nاطبع(ولّد_جيسون(ب))");assert!(r.is_ok(),"{r:?}");assert_eq!(vm.host.output[0],"1 صح لاشئ نص");assert!(vm.host.output[1].contains("\"س\":1"),"{}",vm.host.output[1]);assert!(vm.host.output[1].contains("[true,null,\"نص\"]"),"{}",vm.host.output[1]);}
    #[test] fn json_rejects_invalid_input(){let(_,r)=execute("حلل_جيسون(\"{}\")");assert!(r.is_ok());let(_,r2)=execute("حلل_جيسون(\"{غير صالح}\")");assert!(r2.unwrap_err().contains("JSON"));}
}
