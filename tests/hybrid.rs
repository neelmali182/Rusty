use serde_json::{json, Value};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    process::{Command, Stdio},
    thread,
    time::Duration,
};
#[test]
fn hybrid_routes_and_sends_only_approved_sources() {
    let root = tempfile::tempdir().unwrap();
    let input = root.path().join("input");
    let out = root.path().join("result");
    fs::create_dir(&input).unwrap();
    fs::write(input.join("small.py"), "print('local')").unwrap();
    fs::write(input.join("complex.py"), "import math\nprint(math.pi)").unwrap();
    fs::write(input.join("module.ts"), "export const x: number = 5;").unwrap();
    fs::write(
        input.join("z.py"),
        format!("#{}\nprint(1)", "x".repeat(50000)),
    )
    .unwrap();
    fs::write(input.join(".env"), "SENSITIVE=do-not-upload").unwrap();
    fs::write(input.join("setup.exe"), b"MZ").unwrap();
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    server.set_nonblocking(true).unwrap();
    let endpoint = format!(
        "http://{}/v1/chat/completions",
        server.local_addr().unwrap()
    );
    let handle = thread::spawn(move || {
        for _ in 0..300 {
            if let Ok((mut stream, _)) = server.accept() {
                stream
                    .set_read_timeout(Some(Duration::from_secs(8)))
                    .unwrap();
                let mut reader = BufReader::new(&stream);
                let mut length = 0;
                let mut auth = false;
                loop {
                    let mut line = String::new();
                    assert!(reader.read_line(&mut line).unwrap() > 0);
                    let line = line.trim().to_ascii_lowercase();
                    if line.is_empty() {
                        break;
                    }
                    if let Some(n) = line.strip_prefix("content-length: ") {
                        length = n.parse().unwrap()
                    }
                    if line == "authorization: bearer test-only" {
                        auth = true
                    }
                }
                assert!(auth);
                let mut bytes = vec![0; length];
                reader.read_exact(&mut bytes).unwrap();
                let body: Value = serde_json::from_slice(&bytes).unwrap();
                assert_eq!(body["model"], "demo");
                let sent: Value =
                    serde_json::from_str(body["messages"][1]["content"].as_str().unwrap()).unwrap();
                assert_eq!(sent.as_array().unwrap().len(), 2);
                assert_eq!(sent[0]["path"], "complex.py");
                assert_eq!(sent[1]["path"], "module.ts");
                let reply=json!({"choices":[{"finish_reason":"stop","message":{"content":"\x60\x60\x60rust\nfn main() {}\n\x60\x60\x60"}}]}).to_string();
                write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",reply.len(),reply).unwrap();
                return;
            }
            thread::sleep(Duration::from_millis(50));
        }
        panic!("Mock API did not receive a request");
    });
    let mut child = Command::new(env!("CARGO_BIN_EXE_rusty"))
        .arg("convert")
        .arg(&input)
        .arg("--out")
        .arg(&out)
        .arg("--studio")
        .env("RUSTY_LOCAL_KIB", "12")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    stdout.read_line(&mut line).unwrap();
    let plan: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(plan.as_array().unwrap().len(), 2);
    assert_eq!(plan[1][0]["path"], "z.py");
    assert!(!line.contains("do-not-upload"));
    writeln!(
        child.stdin.take().unwrap(),
        "{}",
        json!({"endpoint":endpoint,"model":"demo","key":"test-only","selected":[0]})
    )
    .unwrap();
    assert!(child.wait().unwrap().success());
    let raw = fs::read_to_string(out.join("report.json")).unwrap();
    assert!(!raw.contains("test-only"));
    let report: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(report["ai_drafts"], 2, "{report}");
    assert_eq!(report["ai_requests"], 1);
    assert_eq!(report["review"], 1);
    assert_eq!(report["converted"], 1);
    assert_eq!(report["inspected"], 1);
    assert_eq!(
        fs::read_to_string(out.join("ai-drafts/batch-001.rs")).unwrap(),
        "fn main() {}\n"
    );
    handle.join().unwrap();
}
#[test]
fn cancelled_cli_does_not_send() {
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path().join("result");
    let result = Command::new(env!("CARGO_BIN_EXE_rusty"))
        .args(["convert", "examples", "--out"])
        .arg(&out)
        .arg("--hybrid")
        .env(
            "RUSTY_AI_ENDPOINT",
            "http://127.0.0.1:1/v1/chat/completions",
        )
        .env("RUSTY_LOCAL_KIB", "0")
        .env("RUSTY_AI_MODEL", "demo")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(result.status.success());
    let report: Value =
        serde_json::from_slice(&fs::read(out.join("report.json")).unwrap()).unwrap();
    assert_eq!(report["ai_requests"], 0);
    assert_eq!(report["review"], 3);
}
