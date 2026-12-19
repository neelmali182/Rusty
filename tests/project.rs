use serde_json::{json, Value};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    process::{Command, Stdio},
    thread,
    time::Duration,
};

fn exercise(success: bool) {
    let tmp = tempfile::tempdir().unwrap();
    let input = tmp.path().join("inputs");
    let out = tmp.path().join("result");
    fs::create_dir(&input).unwrap();
    fs::write(input.join("local.py"), "def twice(x): return x * 2").unwrap();
    fs::write(input.join("caller.ts"), "console.log(twice(12));").unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let url = format!(
        "http://{}/v1/chat/completions",
        listener.local_addr().unwrap()
    );
    let server = thread::spawn(move || {
        let count = if success { 3 } else { 5 };
        for n in 0..count {
            let mut stream = (0..600)
                .find_map(|_| {
                    if let Ok((s, _)) = listener.accept() {
                        Some(s)
                    } else {
                        thread::sleep(Duration::from_millis(50));
                        None
                    }
                })
                .expect("Missing request");
            stream
                .set_read_timeout(Some(Duration::from_secs(10)))
                .unwrap();
            let mut reader = BufReader::new(&stream);
            let mut length = 0;
            loop {
                let mut line = String::new();
                assert!(reader.read_line(&mut line).unwrap() > 0);
                if line.trim().is_empty() {
                    break;
                }
                if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length: ") {
                    length = v.trim().parse().unwrap()
                }
            }
            let mut data = vec![0; length];
            reader.read_exact(&mut data).unwrap();
            let req: Value = serde_json::from_slice(&data).unwrap();
            let user: Value =
                serde_json::from_str(req["messages"][1]["content"].as_str().unwrap()).unwrap();
            let response = if n == 0 {
                assert_eq!(user[0]["path"], "caller.ts");
                "fn main() { println!(\"{}\", twice(12)); }".into()
            } else {
                assert_eq!(user["units"].as_array().unwrap().len(), 2);
                assert!(user["units"][1]["code"]
                    .as_str()
                    .unwrap()
                    .contains("v_twice"));
                if n > 1 {
                    let error = user["errors"].as_str().unwrap();
                    assert!(error.contains("E0425"), "{error}");
                    assert!(!error.contains("Users/"));
                }
                let func = if n > 1 && success {
                    "v_twice"
                } else {
                    "missing_function"
                };
                json!({"kind":"bin","root":"fn main(){unit_001::run();}","edits":[{"id":"unit_001","code":format!("pub fn run() {{ println!(\"{{}}\",crate::unit_002::{func}(12)); }}")}]}).to_string()
            };
            let body = json!({"choices":[{"finish_reason":"stop","message":{"content":response}}]})
                .to_string();
            write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",body.len(),body).unwrap();
        }
    });
    let mut child = Command::new(env!("CARGO_BIN_EXE_rusty"))
        .arg("convert")
        .arg(&input)
        .arg("--out")
        .arg(&out)
        .arg("--project")
        .env("RUSTY_AI_ENDPOINT", url)
        .env("RUSTY_LOCAL_KIB", "12")
        .env("RUSTY_AI_KEY", "")
        .env("RUSTY_AI_MODEL", "mock")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(child.stdin.take().unwrap(), "SEND").unwrap();
    let result = child.wait_with_output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let report: Value =
        serde_json::from_slice(&fs::read(out.join("report.json")).unwrap()).unwrap();
    let log = fs::read_to_string(out.join("project-log.txt")).unwrap();
    assert_eq!(report["repairs"], if success { 1 } else { 3 }, "{log}");
    assert_eq!(out.join("combined").exists(), success, "{log}");
    if success {
        let run = Command::new("cargo")
            .args(["run", "--offline", "--quiet"])
            .current_dir(out.join("combined"))
            .env("CARGO_TARGET_DIR", tmp.path().join("test-target"))
            .output()
            .unwrap();
        assert!(
            run.status.success(),
            "{}",
            String::from_utf8_lossy(&run.stderr)
        );
        assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "24")
    } else {
        assert_eq!(report["project_file"], "");
        assert!(out.join("ai-drafts/batch-001.rs").exists())
    }
    server.join().unwrap();
}
#[test]
fn repairs_a_broken_multi_file_project() {
    exercise(true)
}
#[test]
fn stops_after_three_failed_repairs() {
    exercise(false)
}
