use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Manifest { pub name: String, pub version: String, pub entry: String, pub description: String }
impl Manifest {
    pub fn parse(path: &Path) -> io::Result<Self> {
        let source = fs::read_to_string(path)?;
        let mut section = String::new();
        let mut values = std::collections::HashMap::new();
        for raw in source.lines() {
            let line = raw.split('#').next().unwrap_or("").trim();
            if line.is_empty() { continue; }
            if line.starts_with('[') && line.ends_with(']') { section = line[1..line.len()-1].trim().to_string(); continue; }
            if let Some((key, value)) = line.split_once('=') {
                let key = format!("{}.{}", section, key.trim());
                values.insert(key, value.trim().trim_matches('"').trim_matches('\'').to_string());
            }
        }
        let name = values.get("package.name").cloned().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "الحقل package.name مفقود في dad.toml"))?;
        if name.is_empty() || !name.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-') {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "اسم الحزمة يجب أن يتكون من حروف وأرقام وشرطة أو شرطة سفلية"));
        }
        let entry = values.get("package.entry").cloned().unwrap_or_else(|| "src/main.dad".into());
        let entry_path = Path::new(&entry);
        if entry_path.is_absolute() || entry_path.components().any(|c| matches!(c, std::path::Component::ParentDir | std::path::Component::RootDir | std::path::Component::Prefix(_))) {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "مسار package.entry يجب أن يبقى داخل مجلد الحزمة"));
        }
        Ok(Self { name, version: values.get("package.version").cloned().unwrap_or_else(|| "0.1.0".into()), entry, description: values.get("package.description").cloned().unwrap_or_default() })
    }
    pub fn write(path: &Path, name: &str) -> io::Result<()> {
        let safe = name.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect::<String>();
        if safe.is_empty() { return Err(io::Error::new(io::ErrorKind::InvalidInput, "اسم المشروع لا يمكن أن يكون فارغاً")); }
        fs::write(path, format!("[package]\nname = \"{}\"\nversion = \"0.1.0\"\nentry = \"src/main.dad\"\ndescription = \"مشروع بلغة الضاد\"\n", safe))
    }
}
fn copy_tree(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for item in fs::read_dir(from)? {
        let item = item?; let src = item.path(); let name = item.file_name();
        let name_text = name.to_string_lossy().into_owned();
        if matches!(name_text.as_str(), "target" | ".dad" | ".git" | "dist") { continue; }
        let dst = to.join(name);
        let ty = item.file_type()?;
        if ty.is_dir() { copy_tree(&src, &dst)?; } else if ty.is_file() { fs::copy(&src, &dst)?; }
    }
    Ok(())
}
pub fn init(name: Option<&str>) -> Result<(), String> {
    let root = std::env::current_dir().map_err(|e| e.to_string())?;
    if root.join("dad.toml").exists() { return Err("يوجد dad.toml بالفعل في هذا المجلد".into()); }
    let inferred = name.map(|s| s.to_string()).or_else(|| root.file_name().map(|s| s.to_string_lossy().to_string())).unwrap_or_else(|| "مشروع-ضاد".into());
    Manifest::write(&root.join("dad.toml"), &inferred).map_err(|e| e.to_string())?;
    fs::create_dir_all(root.join("src")).map_err(|e| e.to_string())?;
    let entry = root.join("src/main.dad");
    if !entry.exists() { fs::write(entry, "اطبع(\"مرحباً من الضاد\")\n").map_err(|e| e.to_string())?; }
    println!("تم إنشاء مشروع الضاد في {}", root.display()); Ok(())
}
pub fn install(source: &Path) -> Result<(), String> {
    let source = fs::canonicalize(source).map_err(|e| format!("مسار الحزمة غير صالح: {e}"))?;
    if !source.is_dir() { return Err("تثبيت الحزم المحلي يتطلب مسار مجلد".into()); }
    let manifest = Manifest::parse(&source.join("dad.toml")).map_err(|e| format!("تعذر قراءة dad.toml: {e}"))?;
    let root = std::env::current_dir().map_err(|e| e.to_string())?;
    let target = root.join(".dad").join("packages").join(&manifest.name);
    if target.exists() {
        let canonical_target = fs::canonicalize(&target).map_err(|e| e.to_string())?;
        if canonical_target == source { return Err("هذه الحزمة مثبتة بالفعل في موقعها الحالي".into()); }
        fs::remove_dir_all(&target).map_err(|e| e.to_string())?;
    }
    copy_tree(&source, &target).map_err(|e| format!("فشل نسخ الحزمة: {e}"))?;
    println!("تم تثبيت {}@{} في {}", manifest.name, manifest.version, target.display()); Ok(())
}
pub fn list() -> Result<(), String> {
    let root = std::env::current_dir().map_err(|e| e.to_string())?.join(".dad").join("packages");
    if !root.exists() { println!("لا توجد حزم مثبتة."); return Ok(()); }
    let mut entries = fs::read_dir(root).map_err(|e| e.to_string())?.filter_map(Result::ok).map(|e| e.path()).collect::<Vec<PathBuf>>(); entries.sort();
    if entries.is_empty() { println!("لا توجد حزم مثبتة."); }
    for path in entries { if let Ok(m) = Manifest::parse(&path.join("dad.toml")) { println!("{}@{} — {}",m.name,m.version,m.description); } }
    Ok(())
}
pub fn pack() -> Result<(), String> {
    let root = std::env::current_dir().map_err(|e| e.to_string())?;
    let manifest = Manifest::parse(&root.join("dad.toml")).map_err(|e| format!("تعذر قراءة dad.toml: {e}"))?;
    let dist = root.join("dist").join(format!("{}-{}",manifest.name,manifest.version));
    if dist.exists() { fs::remove_dir_all(&dist).map_err(|e| e.to_string())?; }
    copy_tree(&root, &dist).map_err(|e| e.to_string())?;
    println!("تم تجهيز الحزمة للتوزيع في {}",dist.display());
    println!("للتثبيت محلياً استخدم: dad pkg install \"{}\"",dist.display()); Ok(())
}
