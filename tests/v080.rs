use std::{fs, path::PathBuf, process::Command};

fn dir(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("dad_v080_{name}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    for (file, source) in files {
        let path = dir.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, source).unwrap();
    }
    dir
}
fn run(name: &str, source: &str) -> (String, String) {
    let d = dir(name, &[("main.dad", source)]);
    let o = Command::new(env!("CARGO_BIN_EXE_dad")).arg(d.join("main.dad")).output().unwrap();
    let _ = fs::remove_dir_all(d);
    (String::from_utf8_lossy(&o.stdout).trim().replace('\n', " | "), String::from_utf8_lossy(&o.stderr).into())
}
fn check(name: &str, source: &str, expected: &str) {
    let (out, err) = run(name, source);
    assert_eq!(out, expected, "{err}");
}

#[test]
fn foreach_over_maps_and_pairs() {
    check("map", "متغير س = {\"ب\": 2, \"أ\": 1}\nلكل م في س { اطبع(م, س[م]) }\nلكل م, ق في س { اطبع(م, ق) }\nلكل ف, ق في [\"x\"] { اطبع(ف, ق) }",
          "أ 1 | ب 2 | أ 1 | ب 2 | 0 x");
}
#[test]
fn exponent_numbers() {
    check("exp", "اطبع(1e3, 2.5E-1, ١e٢, 1e20)", "1000 0.25 100 100000000000000000000");
    assert!(run("huge", "اطبع(1e999)").1.contains("أكبر من الحد"));
}
#[test]
fn switch_statement() {
    let src = "دالة ف(ن) { اختر ن { حالة 1 { ارجع \"واحد\" } حالة 2, 3 { ارجع \"قليل\" } والا { ارجع \"كثير\" } } }\nاطبع(ف(1), ف(2), ف(3), ف(9))\nمتغير حالة = 5\nاختر (حالة) {\n  حالة 5 { اطبع(\"خمسة\") }\n}\nاختر 7 { حالة 1 { } }\nدالة اختر(س) { ارجع س }\nاطبع(اختر(4))";
    check("switch", src, "واحد قليل قليل كثير | خمسة | 4");
}
#[test]
fn switch_works_with_loop_control() {
    check("swloop", "لكل ن في مدى(1, 6) { اختر ن { حالة 2 { استمر } حالة 4 { توقف } } اطبع(ن) }\nمتغير ع = 0\nطالما صح { ع = ع + 1 اختر ع { حالة 3 { توقف } } }\nاطبع(ع)", "1 | 3 | 3");
}
#[test]
fn finally_runs_on_every_path() {
    let src = r#"حاول { اطبع("أ") } امسك(خ) { } أخيراً { اطبع("1") }
حاول { ارم "x" } امسك(خ) { اطبع("ب") } أخيرا { اطبع("2") }
دالة ف() { حاول { ارجع "ر" } أخيراً { اطبع("3") } ارجع "لا" }
اطبع(ف())
حاول { حاول { ارم "y" } أخيراً { اطبع("4") } } امسك(خ) { اطبع("ج") }
حاول { حاول { ارم "z" } امسك(خ) { ارم "w" } أخيراً { اطبع("5") } } امسك(خ) { اطبع("د") }
متغير أخيرا = 1
اطبع(أخيرا)"#;
    check("finally", src, "أ | 1 | ب | 2 | 3 | ر | 4 | ج | 5 | د | 1");
}
#[test]
fn finally_with_loops() {
    let src = "متغير ع = 0\nطالما ع < 5 { ع = ع + 1 حاول { اذا ع == 1 { استمر } اذا ع == 3 { توقف } اطبع(\"ج\", ع) } أخيراً { اطبع(\"ن\", ع) } }\nلكل ن في [1, 2, 3] { حاول { حاول { اذا ن == 2 { توقف } } أخيراً { اطبع(ن) } } أخيراً { اطبع(\"خ\") } }\nلكل ن في [1, 2] { حاول { } أخيراً { استمر } اطبع(\"لا\") }\nاطبع(\"تم\")";
    check("finloop", src, "ن 1 | ج 2 | ن 2 | ن 3 | 1 | خ | 2 | خ | تم");
    assert!(run("finbreak", "حاول { توقف } أخيراً { }").1.contains("خارج حلقة"));
}
#[test]
fn recursion_limit_still_reports_cleanly_with_finally() {
    assert!(run("rec", "دالة ف() { حاول { ف() } أخيراً { } }\nف()").1.contains("الحد الأقصى"));
}
#[test]
fn built_app_keeps_same_named_modules_apart() {
    let d = dir("build", &[
        ("main.dad", "استورد \"a/m.dad\" باسم أ\nاستورد \"b/m.dad\" باسم ب\nاطبع(أ[\"ق\"], ب[\"ق\"])"),
        ("a/m.dad", "استورد \"x.dad\"\nمتغير ق = س"), ("a/x.dad", "متغير س = \"من-أ\""),
        ("b/m.dad", "استورد \"x.dad\"\nمتغير ق = س"), ("b/x.dad", "متغير س = \"من-ب\""),
    ]);
    let app = d.join(if cfg!(windows) { "app.exe" } else { "app" });
    assert!(Command::new(env!("CARGO_BIN_EXE_dad")).arg("build").arg(d.join("main.dad")).arg("-o").arg(&app).status().unwrap().success());
    for name in ["main.dad", "a", "b"] { let p = d.join(name); let _ = fs::remove_file(&p); let _ = fs::remove_dir_all(&p); }
    let o = Command::new(&app).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&o.stdout).trim(), "من-أ من-ب", "{}", String::from_utf8_lossy(&o.stderr));
    let _ = fs::remove_dir_all(d);
}
