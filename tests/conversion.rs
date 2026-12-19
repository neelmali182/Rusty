use serde_json::Value;
use std::{fs, io::Write, path::Path, process::Command};
fn convert(input: &Path, out: &Path) -> Value {
    let result = Command::new(env!("CARGO_BIN_EXE_rusty"))
        .arg("convert")
        .arg(input)
        .arg("--out")
        .arg(out)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    serde_json::from_slice(&fs::read(out.join("report.json")).unwrap()).unwrap()
}
fn run(out: &Path, bin: &str) -> String {
    let result = Command::new("cargo")
        .current_dir(out)
        .args(["run", "--quiet", "--offline", "--bin", bin])
        .env("CARGO_TARGET_DIR", out.join("target"))
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    String::from_utf8(result.stdout)
        .unwrap()
        .replace("\r\n", "\n")
}
#[test]
fn examples_compile_and_print_expected_values() {
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path().join("output");
    let r = convert(Path::new("examples"), &out);
    assert_eq!(r["converted"], 3, "{r}");
    assert_eq!(run(&out, "unit_001_countdown"), "6\n4\n2\nGo!\n");
    assert_eq!(run(&out, "unit_002_factorial"), "6! = 720\n");
    assert_eq!(run(&out, "unit_003_squares"), "Total: 55\n");
}
#[test]
fn review_does_not_break_valid_units() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let out = root.join("output");
    fs::write(root.join("bad.py"), "import os").unwrap();
    fs::write(root.join("broken.js"), "console.log(missing);").unwrap();
    fs::write(
        root.join("installer.msi"),
        b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1",
    )
    .unwrap();
    fs::write(root.join("lib.py"), "def inc(x: int) -> int: return x+1").unwrap();
    fs::write(
        root.join("script.py"),
        "for i in range(3):\n    print(f'item {i}')",
    )
    .unwrap();
    let r = convert(root, &out);
    assert_eq!(r["review"], 2, "{r}");
    assert_eq!(r["converted"], 2, "{r}");
    assert_eq!(r["inspected"], 1);
    assert!(out.join("src/lib.rs").exists());
    assert_eq!(run(&out, "unit_004_script"), "item 0\nitem 1\nitem 2\n");
    let result = Command::new(env!("CARGO_BIN_EXE_rusty"))
        .arg("convert")
        .arg(root)
        .arg("--out")
        .arg(&out)
        .output()
        .unwrap();
    assert!(!result.status.success());
}
#[test]
fn zip_uses_safe_names() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let out = root.join("output");
    let path = root.join("repo.zip");
    let mut z = zip::ZipWriter::new(fs::File::create(&path).unwrap());
    for file in [
        "../escape.js",
        "repo/node_modules/a.js",
        "repo/hello world.js",
    ] {
        z.start_file(file, zip::write::SimpleFileOptions::default())
            .unwrap();
        z.write_all(b"const twice = x => x * 2; console.log(\x60result = \x24{twice(4)}\x60);")
            .unwrap();
    }
    z.finish().unwrap();
    let r = convert(&path, &out);
    assert_eq!(r["converted"], 1, "{r}");
    assert_eq!(run(&out, "unit_001_hello_world"), "result = 8\n");
    assert!(!root.join("escape.js").exists());
}
