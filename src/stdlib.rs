use crate::error::{DadError, DadResult};
use crate::vm::{HostContext, HostFunctionDoc, NativeFn, Value, Vm};
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

fn arity(name: &str, args: &[Value], expected: usize) -> DadResult<()> {
    if args.len() == expected { Ok(()) } else { Err(DadError::runtime(format!("{name} تحتاج {expected} وسيطاً"))) }
}
fn text_arg(name: &str, value: &Value) -> DadResult<String> {
    match value { Value::String(s) => Ok(s.clone()), _ => Err(DadError::runtime(format!("الوسيط الخاص بـ {name} يجب أن يكون نصاً"))) }
}
fn number_arg(name: &str, value: &Value) -> DadResult<f64> {
    match value {
        Value::Number(n) if n.is_finite() => Ok(*n),
        Value::Number(_) => Err(DadError::runtime(format!("الوسيط الخاص بـ {name} يجب أن يكون رقماً محدوداً"))),
        _ => Err(DadError::runtime(format!("الوسيط الخاص بـ {name} يجب أن يكون رقماً"))),
    }
}
fn print(args: Vec<Value>, ctx: &mut HostContext) -> DadResult<Value> {
    ctx.output.push(args.iter().map(Value::stringify).collect::<Vec<_>>().join(" "));
    Ok(Value::Null)
}
fn input(args: Vec<Value>, _: &mut HostContext) -> DadResult<Value> {
    if args.len() > 1 { return Err(DadError::runtime("ادخل تقبل وسيطاً واحداً كحد أقصى")); }
    if let Some(prompt) = args.first() { print!("{}", prompt.stringify()); io::stdout().flush().ok(); }
    let mut value = String::new();
    io::stdin().read_line(&mut value).map_err(|e| DadError::runtime(format!("تعذر قراءة الإدخال: {e}")))?;
    Ok(Value::String(value.trim_end_matches(|c| c == '\r' || c == '\n').to_string()))
}
fn to_text(args: Vec<Value>, _: &mut HostContext) -> DadResult<Value> {
    arity("نص", &args, 1)?;
    Ok(Value::String(args[0].stringify()))
}
fn to_number(args: Vec<Value>, _: &mut HostContext) -> DadResult<Value> {
    arity("رقم", &args, 1)?;
    let mut value = args[0].stringify();
    for (arabic, latin) in [('٠','0'),('١','1'),('٢','2'),('٣','3'),('٤','4'),('٥','5'),('٦','6'),('٧','7'),('٨','8'),('٩','9')] { value = value.replace(arabic, &latin.to_string()); }
    let number = value.parse::<f64>().map_err(|_| DadError::runtime("لا يمكن تحويل القيمة إلى رقم"))?;
    if !number.is_finite() { return Err(DadError::runtime("يجب أن يكون الرقم محدوداً")); }
    Ok(Value::Number(number))
}
fn length(args: Vec<Value>, _: &mut HostContext) -> DadResult<Value> {
    arity("طول", &args, 1)?;
    let count = match &args[0] { Value::String(s) => s.chars().count(), Value::Array(a) => a.borrow().len(), Value::Map(m) => m.borrow().len(), _ => return Err(DadError::runtime("طول تعمل مع النصوص والمصفوفات والقواميس")) };
    Ok(Value::Number(count as f64))
}
fn kind(args: Vec<Value>, _: &mut HostContext) -> DadResult<Value> {
    arity("نوع", &args, 1)?;
    let name = match &args[0] { Value::Number(_) => "رقم", Value::String(_) => "نص", Value::Bool(_) => "منطقي", Value::Null => "فارغ", Value::Array(_) => "مصفوفة", Value::Map(_) => "قاموس", Value::Function(_) => "دالة", Value::Native(_) | Value::Host(_) => "دالة مضيفة", Value::LoopBreak | Value::LoopContinue | Value::ReturnSignal(_) => "قيمة تحكم" };
    Ok(Value::String(name.into()))
}
fn join(args: Vec<Value>, _: &mut HostContext) -> DadResult<Value> {
    arity("ادمج", &args, 2)?;
    let separator = text_arg("ادمج", &args[1])?;
    let parts = match &args[0] { Value::Array(a) => a.borrow().iter().map(Value::stringify).collect::<Vec<_>>(), _ => return Err(DadError::runtime("الوسيط الأول لـ ادمج يجب أن يكون مصفوفة")) };
    Ok(Value::String(parts.join(&separator)))
}

fn read_file(args: Vec<Value>, _: &mut HostContext) -> DadResult<Value> {
    arity("اقرأ_ملف", &args, 1)?;
    let path = text_arg("اقرأ_ملف", &args[0])?;
    let mut file = fs::File::open(&path).map_err(|e| DadError::runtime(format!("تعذرت قراءة الملف '{path}': {e}")))?;
    let mut contents = String::new();
    file.read_to_string(&mut contents).map_err(|e| DadError::runtime(format!("الملف '{path}' ليس نص UTF-8 صالحاً أو تعذرت قراءته: {e}")))?;
    Ok(Value::String(contents))
}
fn write_file(args: Vec<Value>, _: &mut HostContext) -> DadResult<Value> {
    arity("اكتب_ملف", &args, 2)?;
    let path = text_arg("اكتب_ملف", &args[0])?;
    let contents = text_arg("اكتب_ملف", &args[1])?;
    fs::write(&path, contents).map_err(|e| DadError::runtime(format!("تعذرت كتابة الملف '{path}': {e}")))?;
    Ok(Value::Bool(true))
}
fn append_file(args: Vec<Value>, _: &mut HostContext) -> DadResult<Value> {
    arity("ألحق_ملف", &args, 2)?;
    let path = text_arg("ألحق_ملف", &args[0])?;
    let contents = text_arg("ألحق_ملف", &args[1])?;
    let mut file = OpenOptions::new().create(true).append(true).open(&path).map_err(|e| DadError::runtime(format!("تعذر فتح الملف '{path}' للإلحاق: {e}")))?;
    file.write_all(contents.as_bytes()).map_err(|e| DadError::runtime(format!("تعذرت إضافة النص إلى الملف '{path}': {e}")))?;
    Ok(Value::Bool(true))
}
fn file_exists(args: Vec<Value>, _: &mut HostContext) -> DadResult<Value> {
    arity("يوجد_ملف", &args, 1)?;
    let path = text_arg("يوجد_ملف", &args[0])?;
    Ok(Value::Bool(Path::new(&path).is_file()))
}
fn make_dir(args: Vec<Value>, _: &mut HostContext) -> DadResult<Value> {
    arity("أنشئ_مجلد", &args, 1)?;
    let path = text_arg("أنشئ_مجلد", &args[0])?;
    fs::create_dir_all(&path).map_err(|e| DadError::runtime(format!("تعذر إنشاء المجلد '{path}': {e}")))?;
    Ok(Value::Bool(true))
}
fn split_text(args: Vec<Value>, _: &mut HostContext) -> DadResult<Value> {
    arity("اقسم", &args, 2)?;
    let source = text_arg("اقسم", &args[0])?;
    let separator = text_arg("اقسم", &args[1])?;
    if separator.is_empty() { return Err(DadError::runtime("فاصل اقسم لا يمكن أن يكون فارغاً")); }
    Ok(Value::Array(std::rc::Rc::new(std::cell::RefCell::new(source.split(&separator).map(|s| Value::String(s.to_string())).collect()))))
}
fn replace_text(args: Vec<Value>, _: &mut HostContext) -> DadResult<Value> {
    arity("استبدل", &args, 3)?;
    let source = text_arg("استبدل", &args[0])?;
    let from = text_arg("استبدل", &args[1])?;
    let to = text_arg("استبدل", &args[2])?;
    Ok(Value::String(source.replace(&from, &to)))
}
fn contains(args: Vec<Value>, _: &mut HostContext) -> DadResult<Value> {
    arity("يحتوي", &args, 2)?;
    let found = match (&args[0], &args[1]) {
        (Value::String(s), Value::String(part)) => s.contains(part),
        (Value::Array(a), needle) => a.borrow().iter().any(|v| values_equal(v, needle)),
        (Value::Map(m), Value::String(key)) => m.borrow().contains_key(key),
        _ => return Err(DadError::runtime("يحتوي تقبل نصاً ونصاً، أو مصفوفة وقيمة، أو قاموساً ومفتاحاً نصياً")),
    };
    Ok(Value::Bool(found))
}
fn values_equal(a: &Value, b: &Value) -> bool {
    match (a, b) { (Value::Null, Value::Null) => true, (Value::Bool(x), Value::Bool(y)) => x == y, (Value::Number(x), Value::Number(y)) => x == y, (Value::String(x), Value::String(y)) => x == y, _ => false }
}
fn trim_text(args: Vec<Value>, _: &mut HostContext) -> DadResult<Value> { arity("شيل_فراغات", &args, 1)?; Ok(Value::String(text_arg("شيل_فراغات", &args[0])?.trim().to_string())) }
fn substring(args: Vec<Value>, _: &mut HostContext) -> DadResult<Value> {
    if !(args.len()==2 || args.len()==3) { return Err(DadError::runtime("جزء_من تحتاج نصاً وبداية وطولاً اختيارياً")); }
    let source=text_arg("جزء_من",&args[0])?;
    let start=number_arg("جزء_من",&args[1])?;
    if start<0.0 || start.fract()!=0.0 { return Err(DadError::runtime("بداية جزء_من يجب أن تكون عدداً صحيحاً غير سالب")); }
    let chars:Vec<char>=source.chars().collect(); let start=start as usize;
    if start>chars.len(){return Err(DadError::runtime("بداية جزء_من خارج حدود النص"));}
    let end=if args.len()==3 { let len=number_arg("جزء_من",&args[2])?; if len<0.0 || len.fract()!=0.0{return Err(DadError::runtime("طول جزء_من يجب أن يكون عدداً صحيحاً غير سالب"));} start.saturating_add(len as usize).min(chars.len()) } else { chars.len() };
    Ok(Value::String(chars[start..end].iter().collect()))
}
fn array_index(args: Vec<Value>, _: &mut HostContext) -> DadResult<Value> {
    arity("فهرس",&args,2)?;
    if let Value::Array(a)=&args[0] { let values=a.borrow(); Ok(Value::Number(values.iter().position(|v|values_equal(v,&args[1])).map(|i|i as f64).unwrap_or(-1.0))) }
    else { Err(DadError::runtime("فهرس تحتاج مصفوفة وقيمة")) }
}
fn empty_value(args: Vec<Value>, _: &mut HostContext) -> DadResult<Value> {
    arity("خالي",&args,1)?;
    Ok(Value::Bool(match &args[0] { Value::Null=>true, Value::String(s)=>s.is_empty(), Value::Array(a)=>a.borrow().is_empty(), Value::Map(m)=>m.borrow().is_empty(), _=>false }))
}
fn boolean_value(args: Vec<Value>, _: &mut HostContext) -> DadResult<Value> {
    arity("منطقي",&args,1)?;
    Ok(Value::Bool(match &args[0] { Value::Null=>false, Value::Bool(b)=>*b, Value::Number(n)=>*n!=0.0, Value::String(s)=>!s.is_empty(), _=>true }))
}
fn exit_program(args: Vec<Value>, ctx: &mut HostContext) -> DadResult<Value> {
    if args.len()>1 { return Err(DadError::runtime("اخرج تقبل كود حالة اختيارياً")); }
    let code=if let Some(v)=args.first(){let n=number_arg("اخرج",v)?;if n.fract()!=0.0 || !(0.0..=255.0).contains(&n){return Err(DadError::runtime("كود اخرج يجب أن يكون عدداً صحيحاً من 0 إلى 255"));}n as i32}else{0};
    for line in ctx.output.drain(..) { println!("{line}"); }
    let _=std::io::stdout().flush(); std::process::exit(code)
}
fn sleep_ms(args: Vec<Value>, _: &mut HostContext) -> DadResult<Value> {
    arity("انتظر",&args,1)?; let n=number_arg("انتظر",&args[0])?;
    if n<0.0 || n.fract()!=0.0 || n>86_400_000.0 { return Err(DadError::runtime("انتظر تحتاج مللي ثانية صحيحة بين 0 و86400000")); }
    std::thread::sleep(std::time::Duration::from_millis(n as u64)); Ok(Value::Null)
}
fn range_array(args: Vec<Value>, _: &mut HostContext) -> DadResult<Value> {
    arity("مدى",&args,2)?; let start=number_arg("مدى",&args[0])?; let end=number_arg("مدى",&args[1])?;
    if start.fract()!=0.0 || end.fract()!=0.0 || (end-start).abs()>1_000_000.0 { return Err(DadError::runtime("مدى تحتاج حدين صحيحين بفارق لا يتجاوز مليوناً")); }
    let step=if end>=start {1.0} else {-1.0}; let mut out=Vec::new(); let mut n=start;
    while (n - end) * step < 0.0 { out.push(Value::Number(n)); n+=step; }
    Ok(Value::Array(std::rc::Rc::new(std::cell::RefCell::new(out))))
}
fn upper_text(args: Vec<Value>, _: &mut HostContext) -> DadResult<Value> { arity("حالة_عليا",&args,1)?; Ok(Value::String(text_arg("حالة_عليا",&args[0])?.to_uppercase())) }
fn lower_text(args: Vec<Value>, _: &mut HostContext) -> DadResult<Value> { arity("حالة_دنيا",&args,1)?; Ok(Value::String(text_arg("حالة_دنيا",&args[0])?.to_lowercase())) }
fn chars_text(args: Vec<Value>, _: &mut HostContext) -> DadResult<Value> { arity("احرف",&args,1)?; let chars=text_arg("احرف",&args[0])?.chars().map(|c|Value::String(c.to_string())).collect(); Ok(Value::Array(std::rc::Rc::new(std::cell::RefCell::new(chars)))) }
fn repeat_text(args: Vec<Value>, _: &mut HostContext) -> DadResult<Value> { arity("كرر",&args,2)?; let source=text_arg("كرر",&args[0])?; let count=number_arg("كرر",&args[1])?; if count<0.0 || count.fract()!=0.0 || count>1_000_000.0{return Err(DadError::runtime("كرر تحتاج عدداً صحيحاً من 0 إلى مليون"));} Ok(Value::String(source.repeat(count as usize))) }
fn starts_with(args: Vec<Value>, _: &mut HostContext) -> DadResult<Value> { arity("يبدأ_ب", &args, 2)?; Ok(Value::Bool(text_arg("يبدأ_ب", &args[0])?.starts_with(&text_arg("يبدأ_ب", &args[1])?))) }
fn ends_with(args: Vec<Value>, _: &mut HostContext) -> DadResult<Value> { arity("ينتهي_ب", &args, 2)?; Ok(Value::Bool(text_arg("ينتهي_ب", &args[0])?.ends_with(&text_arg("ينتهي_ب", &args[1])?))) }
fn push_array(args: Vec<Value>, _: &mut HostContext) -> DadResult<Value> {
    arity("اضف", &args, 2)?;
    if let Value::Array(array) = &args[0] { array.borrow_mut().push(args[1].clone()); Ok(args[0].clone()) } else { Err(DadError::runtime("اضف تحتاج مصفوفة وقيمة")) }
}
fn remove_array(args: Vec<Value>, _: &mut HostContext) -> DadResult<Value> {
    arity("احذف", &args, 2)?;
    let index = number_arg("احذف", &args[1])?;
    if index < 0.0 || index.fract() != 0.0 { return Err(DadError::runtime("فهرس احذف يجب أن يكون عدداً صحيحاً غير سالب")); }
    if let Value::Array(array) = &args[0] { let mut values = array.borrow_mut(); let i = index as usize; if i >= values.len() { return Err(DadError::runtime("فهرس احذف خارج حدود المصفوفة")); } Ok(values.remove(i)) } else { Err(DadError::runtime("احذف تحتاج مصفوفة وفهرساً")) }
}
fn sort_array(args: Vec<Value>, _: &mut HostContext) -> DadResult<Value> {
    arity("صنف", &args, 1)?;
    if let Value::Array(array) = &args[0] {
        let mut values = array.borrow_mut();
        if values.iter().all(|v| matches!(v, Value::Number(_))) { values.sort_by(|a,b| { let (Value::Number(x),Value::Number(y))=(a,b) else { unreachable!() }; x.total_cmp(y) }); }
        else if values.iter().all(|v| matches!(v, Value::String(_))) { values.sort_by(|a,b| { let (Value::String(x),Value::String(y))=(a,b) else { unreachable!() }; x.cmp(y) }); }
        else { return Err(DadError::runtime("صنف تدعم مصفوفات الأرقام أو النصوص المتجانسة فقط")); }
        Ok(args[0].clone())
    } else { Err(DadError::runtime("صنف تحتاج مصفوفة")) }
}
fn reverse_array(args: Vec<Value>, _: &mut HostContext) -> DadResult<Value> {
    arity("اعكس", &args, 1)?;
    if let Value::Array(array) = &args[0] { array.borrow_mut().reverse(); Ok(args[0].clone()) } else { Err(DadError::runtime("اعكس تحتاج مصفوفة")) }
}
fn map_keys(args: Vec<Value>, _: &mut HostContext) -> DadResult<Value> {
    arity("مفاتيح", &args, 1)?;
    if let Value::Map(map) = &args[0] { let mut keys = map.borrow().keys().cloned().collect::<Vec<_>>(); keys.sort(); Ok(Value::Array(std::rc::Rc::new(std::cell::RefCell::new(keys.into_iter().map(Value::String).collect())))) } else { Err(DadError::runtime("مفاتيح تحتاج قاموساً")) }
}
fn map_values(args: Vec<Value>, _: &mut HostContext) -> DadResult<Value> {
    arity("قيم", &args, 1)?;
    if let Value::Map(map) = &args[0] { let values = map.borrow().values().cloned().collect(); Ok(Value::Array(std::rc::Rc::new(std::cell::RefCell::new(values)))) } else { Err(DadError::runtime("قيم تحتاج قاموساً")) }
}
fn map_remove(args: Vec<Value>, _: &mut HostContext) -> DadResult<Value> {
    arity("احذف_مفتاح", &args, 2)?;
    let key = text_arg("احذف_مفتاح", &args[1])?;
    if let Value::Map(map) = &args[0] { Ok(Value::Bool(map.borrow_mut().remove(&key).is_some())) } else { Err(DadError::runtime("احذف_مفتاح تحتاج قاموساً ومفتاحاً نصياً")) }
}
fn sqrt(args: Vec<Value>, _: &mut HostContext) -> DadResult<Value> { arity("جذر", &args, 1)?; let n=number_arg("جذر",&args[0])?; if n<0.0{return Err(DadError::runtime("جذر العدد السالب غير معرف ضمن الأعداد الحقيقية"));} Ok(Value::Number(n.sqrt())) }
fn absolute(args: Vec<Value>, _: &mut HostContext) -> DadResult<Value> { arity("مطلق", &args, 1)?; Ok(Value::Number(number_arg("مطلق",&args[0])?.abs())) }
fn round_num(args: Vec<Value>, _: &mut HostContext) -> DadResult<Value> { arity("قرب", &args, 1)?; Ok(Value::Number(number_arg("قرب",&args[0])?.round())) }
fn floor_num(args: Vec<Value>, _: &mut HostContext) -> DadResult<Value> { arity("أرضية", &args, 1)?; Ok(Value::Number(number_arg("أرضية",&args[0])?.floor())) }
fn ceil_num(args: Vec<Value>, _: &mut HostContext) -> DadResult<Value> { arity("سقف", &args, 1)?; Ok(Value::Number(number_arg("سقف",&args[0])?.ceil())) }
fn min_num(args: Vec<Value>, _: &mut HostContext) -> DadResult<Value> { arity("أصغر", &args, 2)?; Ok(Value::Number(number_arg("أصغر",&args[0])?.min(number_arg("أصغر",&args[1])?))) }
fn max_num(args: Vec<Value>, _: &mut HostContext) -> DadResult<Value> { arity("أكبر", &args, 2)?; Ok(Value::Number(number_arg("أكبر",&args[0])?.max(number_arg("أكبر",&args[1])?))) }
fn random_num(args: Vec<Value>, _: &mut HostContext) -> DadResult<Value> {
    if args.len() > 1 { return Err(DadError::runtime("عشوائي تقبل وسيطاً واحداً اختيارياً")); }
    let upper = if let Some(v)=args.first() { let n=number_arg("عشوائي",v)?; if n<0.0 { return Err(DadError::runtime("حد عشوائي يجب ألا يكون سالباً")); } n } else { 1.0 };
    static COUNTER: AtomicU64 = AtomicU64::new(0x9E3779B97F4A7C15);
    let time = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos() as u64;
    let mut x = time ^ COUNTER.fetch_add(0x9E3779B97F4A7C15, Ordering::Relaxed);
    x ^= x >> 12; x ^= x << 25; x ^= x >> 27;
    let sample = x.wrapping_mul(0x2545F4914F6CDD1D);
    let unit = (sample >> 11) as f64 / ((1u64 << 53) as f64);
    Ok(Value::Number(unit * upper))
}

fn json_parse(args: Vec<Value>, _: &mut HostContext) -> DadResult<Value> {
    arity("حلل_جيسون", &args, 1)?;
    crate::json::parse(&text_arg("حلل_جيسون", &args[0])?)
}
fn json_write(args: Vec<Value>, _: &mut HostContext) -> DadResult<Value> {
    if args.is_empty() || args.len() > 2 { return Err(DadError::runtime("ولّد_جيسون تحتاج قيمة واحدة ووسيطاً اختيارياً للتحكم في التنسيق")); }
    let pretty = match args.get(1) { None => false, Some(Value::Bool(b)) => *b, Some(_) => return Err(DadError::runtime("الوسيط الثاني لـ ولّد_جيسون يجب أن يكون صح أو غلط")) };
    Ok(Value::String(crate::json::stringify(&args[0], pretty)?))
}

fn civil_iso(seconds: i64) -> String {
    let days = seconds.div_euclid(86400);
    let rem = seconds.rem_euclid(86400);
    let (hour, minute, second) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { year + 1 } else { year };
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}
fn now_seconds(args: Vec<Value>, _: &mut HostContext) -> DadResult<Value> {
    arity("الآن", &args, 0)?;
    let seconds = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
    Ok(Value::Number(seconds))
}
fn date_iso(args: Vec<Value>, _: &mut HostContext) -> DadResult<Value> {
    if args.len() > 1 { return Err(DadError::runtime("التاريخ تقبل وسيطاً واحداً كحد أقصى")); }
    let seconds = match args.first() {
        None => SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0),
        Some(value) => number_arg("التاريخ", value)? as i64,
    };
    Ok(Value::String(civil_iso(seconds)))
}

fn format_number(args: Vec<Value>, _: &mut HostContext) -> DadResult<Value> {
    if !(2..=3).contains(&args.len()) { return Err(DadError::runtime("نسّق تحتاج رقماً وعدد خانات، وفاصل آلاف اختيارياً (صح/غلط)")); }
    let n = number_arg("نسّق", &args[0])?;
    let places = number_arg("نسّق", &args[1])?;
    if places.fract() != 0.0 || !(0.0..=15.0).contains(&places) { return Err(DadError::runtime("عدد الخانات يجب أن يكون صحيحاً من 0 إلى 15")); }
    let group = match args.get(2) { None => false, Some(Value::Bool(b)) => *b, Some(_) => return Err(DadError::runtime("الوسيط الثالث لـ نسّق يجب أن يكون صح أو غلط")) };
    let mut text = format!("{:.*}", places as usize, n);
    if text.starts_with('-') && text.chars().all(|c| matches!(c, '-' | '0' | '.')) { text.remove(0); }
    if group {
        let (sign, rest) = text.split_at(usize::from(text.starts_with('-')));
        let (int, frac) = rest.split_at(rest.find('.').unwrap_or(rest.len()));
        let mut grouped = String::new();
        for (i, c) in int.chars().enumerate() { if i > 0 && (int.len() - i) % 3 == 0 { grouped.push(','); } grouped.push(c); }
        text = format!("{sign}{grouped}{frac}");
    }
    Ok(Value::String(text))
}
fn arabic_digits(args: Vec<Value>, _: &mut HostContext) -> DadResult<Value> {
    arity("أرقام_عربية", &args, 1)?;
    Ok(Value::String(args[0].stringify().chars().map(|c| match c { '0'..='9' => char::from_u32('٠' as u32 + c as u32 - '0' as u32).unwrap_or(c), other => other }).collect()))
}

/// فرق التوقيت المحلي بالثواني عند لحظة معيّنة (يشمل التوقيت الصيفي).
#[cfg(unix)]
fn local_offset(seconds: i64) -> Option<i64> {
    use std::os::raw::{c_char, c_int, c_long};
    #[repr(C)]
    struct Tm { fields: [c_int; 9], gmtoff: c_long, zone: *const c_char }
    extern "C" { fn localtime_r(time: *const c_long, out: *mut Tm) -> *mut Tm; }
    let time = c_long::try_from(seconds).ok()?;
    let mut tm = Tm { fields: [0; 9], gmtoff: 0, zone: std::ptr::null() };
    // SAFETY: المؤشران صالحان طوال النداء.
    if unsafe { localtime_r(&time, &mut tm) }.is_null() { return None; }
    Some(i64::from(tm.gmtoff))
}
#[cfg(windows)]
fn local_offset(seconds: i64) -> Option<i64> {
    #[repr(C)]
    struct Tm { fields: [i32; 9] }
    extern "C" {
        fn _localtime64_s(out: *mut Tm, time: *const i64) -> i32;
        fn _mkgmtime64(tm: *mut Tm) -> i64;
    }
    let mut tm = Tm { fields: [0; 9] };
    // SAFETY: المؤشران صالحان طوال النداء.
    if unsafe { _localtime64_s(&mut tm, &seconds) } != 0 { return None; }
    tm.fields[8] = 0;
    let as_utc = unsafe { _mkgmtime64(&mut tm) };
    if as_utc == -1 { None } else { Some(as_utc - seconds) }
}
#[cfg(not(any(unix, windows)))]
fn local_offset(_: i64) -> Option<i64> { None }

fn date_local(args: Vec<Value>, _: &mut HostContext) -> DadResult<Value> {
    if args.len() > 1 { return Err(DadError::runtime("التاريخ_المحلي تقبل وسيطاً واحداً كحد أقصى")); }
    let seconds = match args.first() {
        None => SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0),
        Some(value) => number_arg("التاريخ_المحلي", value)? as i64,
    };
    let offset = local_offset(seconds).ok_or_else(|| DadError::runtime("تعذر معرفة التوقيت المحلي لهذه اللحظة"))?;
    let sign = if offset < 0 { '-' } else { '+' };
    let text = civil_iso(seconds + offset);
    Ok(Value::String(format!("{}{sign}{:02}:{:02}", text.trim_end_matches('Z'), offset.abs() / 3600, offset.abs() % 3600 / 60)))
}

pub fn install(vm: &mut Vm) {
    let recent: [(&str, &str, &str, &str, NativeFn); 4] = [
        ("نسّق", "نسّق(رقم, خانات[, فاصل_آلاف])", "ينسق الرقم بعدد خانات عشرية محدد ويعيده نصاً.", "اطبع(نسّق(1 / 3, 2))", format_number),
        ("نسق", "نسق(رقم, خانات[, فاصل_آلاف])", "اسم بديل لـ نسّق دون تشديد.", "اطبع(نسق(1234567.5, 2, صح))", format_number),
        ("أرقام_عربية", "أرقام_عربية(قيمة)", "يحول الأرقام في النص إلى أرقام عربية.", "اطبع(أرقام_عربية(2026))", arabic_digits),
        ("التاريخ_المحلي", "التاريخ_المحلي([ثوان])", "تاريخ ISO 8601 بتوقيت الجهاز مع فرق التوقيت، ويشمل التوقيت الصيفي.", "اطبع(التاريخ_المحلي())", date_local),
    ];
    for (name, signature, description, example, function) in recent {
        vm.define_native_documented(HostFunctionDoc { name: name.into(), signature: signature.into(), description: description.into(), example: example.into() }, function);
        vm.shadowable.insert(name.into());
    }
    let docs: [(&str, &str, &str, &str, NativeFn); 34] = [
        ("اطبع", "اطبع(...قيم)", "يطبع القيم مفصولة بمسافة.", "اطبع(\"مرحباً\", 3)", print),
        ("ادخل", "ادخل([رسالة])", "يقرأ سطراً من المستخدم ويعيده كنص.", "متغير الاسم = ادخل(\"اسمك: \")", input),
        ("نص", "نص(قيمة)", "يحوّل القيمة إلى تمثيل نصي.", "اطبع(نص(42))", to_text),
        ("رقم", "رقم(قيمة)", "يحوّل القيمة النصية إلى رقم.", "اطبع(رقم(\"12.5\"))", to_number),
        ("طول", "طول(قيمة)", "يعيد عدد محارف النص أو عناصر المصفوفة أو مفاتيح القاموس.", "اطبع(طول([1, 2, 3]))", length),
        ("نوع", "نوع(قيمة)", "يعيد اسم نوع القيمة باللغة العربية.", "اطبع(نوع(صح))", kind),
        ("ادمج", "ادمج(مصفوفة, فاصل)", "يجمع عناصر مصفوفة في نص واحد.", "اطبع(ادمج([\"أ\", \"ب\"], \"-\"))", join),
        ("اقرأ_ملف", "اقرأ_ملف(مسار)", "يقرأ ملفاً نصياً بترميز UTF-8.", "متغير محتوى = اقرأ_ملف(\"notes.txt\")", read_file),
        ("اكتب_ملف", "اكتب_ملف(مسار, محتوى)", "ينشئ ملفاً أو يستبدل محتواه.", "اكتب_ملف(\"notes.txt\", \"مرحبا\")", write_file),
        ("ألحق_ملف", "ألحق_ملف(مسار, محتوى)", "يضيف نصاً إلى نهاية ملف.", "ألحق_ملف(\"notes.txt\", \"سطر جديد\")", append_file),
        ("يوجد_ملف", "يوجد_ملف(مسار)", "يتحقق من وجود ملف عادي.", "اذا يوجد_ملف(\"notes.txt\") { اطبع(\"موجود\") }", file_exists),
        ("أنشئ_مجلد", "أنشئ_مجلد(مسار)", "ينشئ مجلداً وجميع المجلدات الأب اللازمة.", "أنشئ_مجلد(\"data\")", make_dir),
        ("اقسم", "اقسم(نص, فاصل)", "يقسم النص إلى مصفوفة من المقاطع.", "اطبع(اقسم(\"أ،ب،ج\", \"،\"))", split_text),
        ("استبدل", "استبدل(نص, قديم, جديد)", "يستبدل كل ظهور للنص القديم بالجديد.", "اطبع(استبدل(\"اهلا\", \"اه\", \"مر\"))", replace_text),
        ("يحتوي", "يحتوي(حاوية, قيمة)", "يفحص احتواء النص أو المصفوفة أو القاموس.", "اطبع(يحتوي([1, 2], 2))", contains),
        ("الآن", "الآن()", "يعيد عدد الثواني منذ 1970 بتوقيت UTC.", "اطبع(الآن())", now_seconds),
        ("التاريخ", "التاريخ([ثوان])", "يعيد تاريخاً بصيغة ISO 8601 بتوقيت UTC.", "اطبع(التاريخ())", date_iso),
        ("حلل_جيسون", "حلل_جيسون(نص)", "يحلل نص JSON ويعيد قاموساً أو مصفوفة أو قيمة.", "متغير بيانات = حلل_جيسون(اقرأ_ملف(\"data.json\"))", json_parse),
        ("ولّد_جيسون", "ولّد_جيسون(قيمة[, تنسيق])", "يحول قيمة إلى نص JSON، ويمرر صح لتنسيق مقروء.", "اكتب_ملف(\"out.json\", ولّد_جيسون(بيانات, صح))", json_write),
        ("شيل_فراغات", "شيل_فراغات(نص)", "يزيل الفراغات من بداية النص ونهايته؛ الاسم قص محفوظ للتوافق القديم.", "اطبع(شيل_فراغات(\"  مرحبا  \"))", trim_text),
        ("يبدأ_ب", "يبدأ_ب(نص, بادئة)", "يتحقق من بادئة النص.", "اطبع(يبدأ_ب(\"ضاد\", \"ض\"))", starts_with),
        ("ينتهي_ب", "ينتهي_ب(نص, لاحقة)", "يتحقق من لاحقة النص.", "اطبع(ينتهي_ب(\"ضاد\", \"اد\"))", ends_with),
        ("اضف", "اضف(مصفوفة, قيمة)", "يضيف قيمة إلى نهاية المصفوفة ويعيد المصفوفة.", "اضف(أرقام, 7)", push_array),
        ("احذف", "احذف(مصفوفة, فهرس)", "يحذف العنصر عند الفهرس ويعيد العنصر المحذوف.", "متغير محذوف = احذف(أرقام, 0)", remove_array),
        ("صنف", "صنف(مصفوفة)", "يرتب مصفوفة أرقام أو نصوص متجانسة تصاعدياً.", "صنف(أرقام)", sort_array),
        ("اعكس", "اعكس(مصفوفة)", "يعكس ترتيب عناصر المصفوفة.", "اعكس(أرقام)", reverse_array),
        ("مفاتيح", "مفاتيح(قاموس)", "يعيد مفاتيح القاموس في مصفوفة مرتبة.", "اطبع(مفاتيح(شخص))", map_keys),
        ("قيم", "قيم(قاموس)", "يعيد قيم القاموس في مصفوفة.", "اطبع(قيم(شخص))", map_values),
        ("احذف_مفتاح", "احذف_مفتاح(قاموس, مفتاح)", "يحذف مفتاحاً من القاموس ويعيد صح إذا كان موجوداً.", "احذف_مفتاح(شخص, \"العمر\")", map_remove),
        ("جذر", "جذر(عدد)", "يعيد الجذر التربيعي لعدد غير سالب.", "اطبع(جذر(81))", sqrt),
        ("مطلق", "مطلق(عدد)", "يعيد القيمة المطلقة.", "اطبع(مطلق(-4))", absolute),
        ("قرب", "قرب(عدد)", "يقرب العدد إلى أقرب عدد صحيح.", "اطبع(قرب(3.6))", round_num),
        ("أرضية", "أرضية(عدد)", "يعيد أكبر عدد صحيح لا يتجاوز العدد.", "اطبع(أرضية(3.9))", floor_num),
        ("سقف", "سقف(عدد)", "يعيد أصغر عدد صحيح لا يقل عن العدد.", "اطبع(سقف(3.1))", ceil_num),
    ];
    for (name, signature, description, example, function) in docs {
        vm.define_native_documented(HostFunctionDoc { name: name.into(), signature: signature.into(), description: description.into(), example: example.into() }, function);
    }
    // Backward-compatible alias: قص used to mean trim in v0.4.0.
    vm.define_native_documented(HostFunctionDoc { name:"قص".into(), signature:"قص(نص)".into(), description:"اسم قديم متوافق لإزالة الفراغات المحيطة؛ استخدم شيل_فراغات في البرامج الجديدة.".into(), example:"اطبع(شيل_فراغات(\"  مرحبا  \"))".into() }, trim_text);
    vm.define_native_documented(HostFunctionDoc { name:"جزئ".into(), signature:"جزئ(نص, فاصل)".into(), description:"اسم بديل أوضح للدالة اقسم التي تقسم النص إلى مقاطع.".into(), example:"اطبع(جزئ(\"أ،ب\", \"،\"))".into() }, split_text);
    let additions: [(&str,&str,&str,&str,NativeFn);10] = [
        ("جزء_من","جزء_من(نص, بداية[, طول])","يستخرج جزءاً حسب فهارس المحارف Unicode، لا البايتات.","اطبع(جزء_من(\"الضاد\", 1, 2))",substring),
        ("فهرس","فهرس(مصفوفة, قيمة)","يعيد موضع أول تطابق أو -1 إن لم يوجد.","اطبع(فهرس([4, 8, 9], 8))",array_index),
        ("خالي","خالي(قيمة)","صح للنص أو المصفوفة أو القاموس الفارغ وللاشئ.","اطبع(خالي([]))",empty_value),
        ("منطقي","منطقي(قيمة)","يحوّل القيمة إلى منطقي: الصفر والنص الفارغ ولاشئ وغلط تصبح غلط.","اطبع(منطقي(0))",boolean_value),
        ("انتظر","انتظر(مللي)","ينتظر عدداً صحيحاً من المللي ثانية (حتى يوم واحد).","انتظر(250)",sleep_ms),
        ("اخرج","اخرج([كود])","ينهي التطبيق بكود حالة من 0 إلى 255.","اخرج(0)",exit_program),
        ("حالة_عليا","حالة_عليا(نص)","يحوّل الحروف إلى حالة عليا وفق Unicode.","اطبع(حالة_عليا(\"hello\"))",upper_text),
        ("حالة_دنيا","حالة_دنيا(نص)","يحوّل الحروف إلى حالة دنيا وفق Unicode.","اطبع(حالة_دنيا(\"HELLO\"))",lower_text),
        ("احرف","احرف(نص)","يعيد مصفوفة من محارف Unicode.","اطبع(احرف(\"ضاد\"))",chars_text),
        ("كرر","كرر(نص, عدد)","يكرر النص عدداً صحيحاً من المرات.","اطبع(كرر(\"ها\", 3))",repeat_text),
    ];
    for (name,signature,description,example,function) in additions { vm.define_native_documented(HostFunctionDoc{name:name.into(),signature:signature.into(),description:description.into(),example:example.into()},function); }
    vm.define_native_documented(HostFunctionDoc{name:"مدى".into(),signature:"مدى(من, إلى)".into(),description:"ينشئ مصفوفة أعداد صحيحة من الحد الأول شاملاً إلى الحد الثاني غير شامل، ويدعم الاتجاه العكسي.".into(),example:"اطبع(مدى(1, 5))".into()},range_array);
    let extra: [(&str, &str, &str, &str, NativeFn); 3] = [
        ("أصغر", "أصغر(أ, ب)", "يعيد العدد الأصغر.", "اطبع(أصغر(3, 9))", min_num),
        ("أكبر", "أكبر(أ, ب)", "يعيد العدد الأكبر.", "اطبع(أكبر(3, 9))", max_num),
        ("عشوائي", "عشوائي([حد_أعلى])", "يعيد قيمة شبه عشوائية من صفر إلى أقل من حد أعلى (الافتراضي 1). ليست مولداً تشفيرياً.", "اطبع(عشوائي(10))", random_num),
    ];
    for (name, signature, description, example, function) in extra {
        vm.define_native_documented(HostFunctionDoc { name: name.into(), signature: signature.into(), description: description.into(), example: example.into() }, function);
    }
    crate::gui::install(vm);
    crate::prelude::install(vm).expect("فشل تحميل المكتبة التمهيدية");
}
