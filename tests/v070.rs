use std::{fs, process::Command};

fn run(name: &str, source: &str, extra: &[(&str, &str)]) -> (bool, String, String) {
    let dir = std::env::temp_dir().join(format!("dad_v070_{name}_{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    for (f, s) in extra { fs::write(dir.join(f), s).unwrap(); }
    fs::write(dir.join("main.dad"), source).unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_dad")).arg(dir.join("main.dad")).env("TZ", "Africa/Cairo").output().unwrap();
    let _ = fs::remove_dir_all(dir);
    (o.status.success(), String::from_utf8_lossy(&o.stdout).trim().into(), String::from_utf8_lossy(&o.stderr).into())
}

#[test]
fn deep_nesting_is_an_error_not_a_crash() {
    let parens = format!("اطبع({}1{})", "(".repeat(100_000), ")".repeat(100_000));
    let blocks = format!("{}{}", "{".repeat(100_000), "}".repeat(100_000));
    let chain = format!("اطبع(1{})", " + 1".repeat(100_000));
    for (i, src) in [parens, blocks, chain, "حلل_جيسون(كرر(\"[\", 100000))".into(), "متغير أ = [1]\nاضف(أ, أ)\nولّد_جيسون(أ)".into()].iter().enumerate() {
        let (ok, _, err) = run(&format!("deep{i}"), src, &[]);
        assert!(!ok && err.contains("خطأ"), "{i}: {err}");
    }
}
#[test]
fn normal_long_code_still_works() {
    let src = format!("اطبع(1{})\nاطبع({}5{})", " + 1".repeat(100), "(".repeat(100), ")".repeat(100));
    let (ok, out, err) = run("long", &src, &[]);
    assert!(ok, "{err}");
    assert_eq!(out, "101\n5");
}
#[test]
fn cycles_and_big_numbers_print() {
    let (_, out, err) = run("print", "متغير أ = [1]\nاضف(أ, أ)\nاطبع(أ)\nاطبع(100000000000 * 1000000000)", &[]);
    assert_eq!(out, "[1, [...]]\n100000000000000000000", "{err}");
}
#[test]
fn formatting() {
    let (_, out, err) = run("fmt", "اطبع(نسّق(1 / 3, 2), نسق(-1234567.5, 2, صح), أرقام_عربية(2026), نسّق(-0.001, 1))", &[]);
    assert_eq!(out, "0.33 -1,234,567.50 ٢٠٢٦ 0.0", "{err}");
}
#[cfg(unix)]
#[test]
fn cairo_time_follows_daylight_saving() {
    // يناير 2026 شتوي (+02)، ويوليو 2026 صيفي (+03).
    let (_, out, err) = run("tz", "اطبع(التاريخ_المحلي(1767225600))\nاطبع(التاريخ_المحلي(1782864000))", &[]);
    assert_eq!(out, "2026-01-01T02:00:00+02:00\n2026-07-01T03:00:00+03:00", "{err}");
}
#[test]
fn errors_show_the_source_line() {
    let (_, _, err) = run("caret", "متغير س = 1\nاطبع(س / 0)", &[]);
    assert!(err.contains("السطر 2") && err.contains("اطبع(س »/ 0)") && err.contains('^'), "{err}");
    let (_, _, err) = run("syntax", "متغير = 5", &[]);
    assert!(err.contains("متغير »= 5") || err.contains('^'), "{err}");
    let (_, _, err) = run("modline", "استورد \"m.dad\"\nف()", &[("m.dad", "دالة ف() {\n  ارجع مجهول\n}")]);
    assert!(err.contains("m.dad") && err.contains("»مجهول"), "{err}");
}
#[test]
fn caught_error_text_is_unchanged() {
    let (_, out, err) = run("catch", "حاول { اطبع(1 / 0) } امسك(خ) { اطبع(خ) }", &[]);
    assert_eq!(out, "خطأ وقت التشغيل: القسمة على صفر غير مسموحة", "{err}");
}
#[test]
fn import_with_alias() {
    let m = "استورد \"n.dad\"\nثابت ع = 2\nدالة ضعف(س) { ارجع س * ع + ز }";
    let n = "متغير ز = 0";
    let src = "متغير ع = 100\nاستورد \"m.dad\" باسم ر\nاستورد \"m.dad\" باسم ص\nاطبع(ر[\"ضعف\"](4), ص[\"ع\"], ع)\nاستورد \"n.dad\"\nاطبع(ز)\nمتغير باسم = 1\nاطبع(باسم)";
    let (_, out, err) = run("alias", src, &[("m.dad", m), ("n.dad", n)]);
    assert_eq!(out, "8 2 100\n0\n1", "{err}");
}
#[test]
fn old_programs_may_reuse_new_names() {
    let (_, out, err) = run("shadow", "دالة نسق(س) { ارجع \"قديم\" }\nاطبع(نسق(1))", &[]);
    assert_eq!(out, "قديم", "{err}");
}
