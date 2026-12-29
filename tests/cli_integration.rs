use std::fs;
use std::process::Command;

fn temp_dir(label: &str) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("dad_v040_{label}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).expect("create temporary test directory");
    path
}

#[test]
fn cli_runs_indexed_mutation_program() {
    let dir = temp_dir("index");
    let source = dir.join("index.dad");
    fs::write(&source, "متغير أ = [[1, 2], [3, 4]]\nأ[1][0] = 77\nاطبع(أ[1][0])\n")
        .expect("write source file");
    let output = Command::new(env!("CARGO_BIN_EXE_dad"))
        .arg(&source)
        .output()
        .expect("run dad executable");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "77");
    fs::remove_dir_all(dir).expect("remove temporary directory");
}

#[test]
fn cli_resolves_relative_module_imports() {
    let dir = temp_dir("module");
    fs::write(dir.join("lib.dad"), "دالة ترحيب() { ارجع \"أهلاً\" }\n")
        .expect("write module");
    fs::write(dir.join("main.dad"), "استورد \"lib.dad\"\nاطبع(ترحيب())\n")
        .expect("write main file");
    let output = Command::new(env!("CARGO_BIN_EXE_dad"))
        .arg(dir.join("main.dad"))
        .output()
        .expect("run dad executable");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "أهلاً");
    fs::remove_dir_all(dir).expect("remove temporary directory");
}

#[test]
fn cli_catches_runtime_exception() {
    let dir = temp_dir("try");
    let source = dir.join("try.dad");
    fs::write(&source, "حاول { متغير س = 1 / 0 } امسك(خطأ) { اطبع(\"تم الالتقاط\") }\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_dad")).arg(&source).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "تم الالتقاط");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn cli_imports_installed_local_package_by_name() {
    let dir = temp_dir("package");
    let package = dir.join(".dad/packages/sample_math");
    fs::create_dir_all(package.join("src")).unwrap();
    fs::write(package.join("dad.toml"), "[package]\nname = \"sample_math\"\nversion = \"1.0.0\"\nentry = \"src/main.dad\"\n").unwrap();
    fs::write(package.join("src/main.dad"), "دالة مربع(ن) { ارجع ن * ن }\n").unwrap();
    let main = dir.join("main.dad");
    fs::write(&main, "استورد \"sample_math\"\nاطبع(مربع(8))\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_dad")).current_dir(&dir).arg(&main).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "64");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn cli_generates_builtin_api_reference() {
    let dir = temp_dir("api_doc");
    let output = Command::new(env!("CARGO_BIN_EXE_dad")).current_dir(&dir).arg("api-doc").arg("api.md").output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let doc = fs::read_to_string(dir.join("api.md")).unwrap();
    assert!(doc.contains("## اطبع"));
    assert!(doc.contains("## ادمج"));
    fs::remove_dir_all(dir).unwrap();
}


#[test]
fn cli_accepts_check_flag_before_file() {
    let dir = temp_dir("check_first");
    let source = dir.join("valid.dad");
    fs::write(&source, "اطبع(غلط)\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_dad"))
        .arg("--check")
        .arg(&source)
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert!(String::from_utf8_lossy(&output.stdout).contains("الفحص ناجح"));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn cli_reports_package_version() {
    let output = Command::new(env!("CARGO_BIN_EXE_dad"))
        .arg("--version")
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains(env!("CARGO_PKG_VERSION")));
}


#[test]
fn cli_api_doc_defaults_to_docs_folder() {
    let dir = temp_dir("api_doc_default");
    let output = Command::new(env!("CARGO_BIN_EXE_dad"))
        .current_dir(&dir)
        .arg("api-doc")
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let doc = fs::read_to_string(dir.join("docs/HOST_API.md")).unwrap();
    assert!(doc.contains("## اقرأ_ملف"));
    assert!(doc.contains("## عشوائي"));
    fs::remove_dir_all(dir).unwrap();
}


#[test]
fn cli_exposes_command_line_arguments() {
    let dir = temp_dir("argv");
    let source = dir.join("args.dad");
    fs::write(&source, "اطبع(وسائط)\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_dad")).arg(&source).arg("alpha").arg("مرحبا").output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "[alpha, مرحبا]");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn cli_builds_and_runs_a_single_file_application() {
    let dir = temp_dir("bundle");
    let source = dir.join("app.dad");
    let app = dir.join(if cfg!(windows) { "app.exe" } else { "app" });
    fs::write(&source, "اطبع(\"تطبيق مستقل\")\nاطبع(وسائط)\n").unwrap();
    let build = Command::new(env!("CARGO_BIN_EXE_dad")).arg("build").arg(&source).arg("-o").arg(&app).output().unwrap();
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    let run = Command::new(&app).arg("one").arg("two").output().unwrap();
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    assert_eq!(String::from_utf8_lossy(&run.stdout).lines().collect::<Vec<_>>(), vec!["تطبيق مستقل", "[one, two]"]);
    fs::remove_dir_all(dir).unwrap();
}


#[test]
fn cli_exit_builtin_sets_process_status() {
    let dir = temp_dir("exit");
    let source = dir.join("exit.dad");
    fs::write(&source, "اخرج(7)\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_dad")).arg(&source).output().unwrap();
    assert_eq!(output.status.code(), Some(7));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn cli_bundles_modules_into_one_executable() {
    let dir = temp_dir("bundlemods");
    let lib = dir.join("lib");
    fs::create_dir_all(&lib).expect("create lib directory");
    fs::write(lib.join("calc.dad"), "دالة ضعف(س) { ارجع س * 2 }\n").expect("write module");
    let source = dir.join("main.dad");
    fs::write(&source, "استورد \"lib/calc.dad\"\nاطبع(ضعف(21))\n").expect("write entry");
    let app = dir.join("bundle-app");
    let build = Command::new(env!("CARGO_BIN_EXE_dad")).arg("build").arg(&source).arg("-o").arg(&app).output().unwrap();
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    fs::remove_dir_all(&lib).expect("remove module directory");
    fs::remove_file(&source).expect("remove entry source");
    let run = Command::new(&app).output().expect("run bundled app");
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "42");
    let _ = fs::remove_dir_all(&dir);
}
