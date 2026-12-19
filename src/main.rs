mod ai;
mod translate;
use serde::Serialize;
use std::{
    env, fs,
    io::{self, Read},
    path::{Path, PathBuf},
    process::Command,
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const MAX: u64 = 512 * 1024;
const LIMIT: usize = 5000;
#[derive(Serialize)]
struct Entry {
    source: String,
    status: &'static str,
    detail: String,
    output: String,
}
#[derive(Default, Serialize)]
struct Report {
    #[serde(skip)]
    threshold: Option<u64>,
    #[serde(skip)]
    pending: Vec<ai::Source>,
    ai_drafts: usize,
    ai_requests: usize,
    project_status: String,
    project_file: String,
    repairs: usize,
    entries: Vec<Entry>,
    converted: usize,
    review: usize,
    inspected: usize,
    skipped: usize,
    #[serde(skip)]
    used: u64,
    #[serde(skip)]
    attempts: usize,
}
fn ext(path: &str) -> String {
    Path::new(path)
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase()
}
fn ignore(name: &str) -> bool {
    matches!(
        name,
        ".git" | "node_modules" | "target" | ".venv" | "__pycache__" | "vendor" | ".next" | "dist"
    )
}
fn command(name: &str) -> Command {
    let mut cmd = Command::new(name);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd
}
fn inspect(data: &[u8], kind: &str) -> String {
    let mut msg = "Unrecognized header".to_string();
    if data.starts_with(b"MZ") && data.len() >= 64 {
        let offset = u32::from_le_bytes(data[60..64].try_into().unwrap()) as usize;
        msg = "MZ executable".into();
        if let Some(h) = data
            .get(offset..)
            .filter(|h| h.len() >= 24 && h.starts_with(b"PE\0\0"))
        {
            let arch = match u16::from_le_bytes([h[4], h[5]]) {
                0x8664 => "x64",
                0x14c => "x86",
                0xaa64 => "ARM64",
                _ => "unknown CPU",
            };
            msg = format!(
                "Windows PE / {arch} / {} sections",
                u16::from_le_bytes([h[6], h[7]])
            );
        }
    } else if data.starts_with(b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1") {
        msg = "OLE compound container (MSI-compatible header)".into()
    }
    format!("{kind}: {msg}. Inspection only. Supply source to convert.")
}
impl Report {
    fn fallback(&mut self, name: String, src: &str, reason: String, path: String) {
        if self.threshold.is_some() && !src.trim().is_empty() && !src.contains('\0') {
            self.pending.push(ai::Source {
                index: self.entries.len(),
                path: name.clone(),
                code: src.into(),
            });
        }
        self.add(name, "review", reason, path);
    }
    fn add(&mut self, source: String, status: &'static str, detail: String, output: String) {
        match status {
            "converted" => self.converted += 1,
            "review" => self.review += 1,
            "inspected" => self.inspected += 1,
            _ => self.skipped += 1,
        }
        self.entries.push(Entry {
            source,
            status,
            detail,
            output,
        });
    }
    fn note(&mut self, s: String, status: &'static str, msg: &str) {
        self.add(s, status, msg.into(), String::new())
    }
    fn file(&mut self, name: String, size: u64, reader: impl Read, out: &Path) -> Result<()> {
        let kind = ext(&name);
        let lang = match kind.as_str() {
            "py" => "py",
            "js" | "mjs" | "cjs" => "js",
            "c" => "c",
            "dll" | "exe" | "msi" => {
                let mut data = vec![];
                reader.take(4096).read_to_end(&mut data)?;
                self.note(name, "inspected", &inspect(&data, &kind));
                return Ok(());
            }
            _ if self.threshold.is_some() && ai::supported(&kind) => "other",
            _ => {
                self.note(name, "skipped", "Unsupported file type");
                return Ok(());
            }
        };
        if size > MAX || self.used + size > 16 * 1024 * 1024 || self.attempts >= 200 {
            self.note(name, "review", "Source exceeds conversion limits");
            return Ok(());
        }
        self.used += size;
        self.attempts += 1;
        let mut data = vec![];
        reader.take(MAX + 1).read_to_end(&mut data)?;
        if data.len() as u64 > MAX {
            self.note(name, "review", "File too large");
            return Ok(());
        }
        let src = match std::str::from_utf8(&data) {
            Ok(s) => s.trim_start_matches('\u{feff}'),
            Err(_) => {
                self.note(name, "review", "Expected UTF-8 source");
                return Ok(());
            }
        };
        if lang == "other" || self.threshold.is_some_and(|n| size >= n) {
            self.fallback(
                name,
                src,
                "AI candidate. No local translation attempted.".into(),
                String::new(),
            );
            return Ok(());
        }
        let (rust, bin) = match translate::translate(src, lang) {
            Ok(r) => r,
            Err(e) => {
                self.fallback(name, src, e, String::new());
                return Ok(());
            }
        };
        let stem: String = Path::new(&name)
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .chars()
            .take(40)
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_lowercase()
                } else {
                    '_'
                }
            })
            .collect();
        let id = format!("unit_{:03}_{stem}", self.attempts);
        let temp = tempfile::tempdir()?;
        let file = temp.path().join("unit.rs");
        fs::write(&file, rust)?;
        // Apply only compiler-suggested removals of redundant mut and parentheses.
        // The final compiler pass below always checks the edited text.
        let lint = command("rustc")
            .args([
                "--edition=2021",
                "--emit=metadata",
                "--crate-type",
                if bin { "bin" } else { "lib" },
                "--error-format=json",
                "--out-dir",
            ])
            .arg(temp.path())
            .arg(&file)
            .output()?;
        if lint.status.success() {
            let mut edits = Vec::new();
            for line in String::from_utf8_lossy(&lint.stderr).lines() {
                let Ok(d) = serde_json::from_str::<serde_json::Value>(line) else {
                    continue;
                };
                if !matches!(
                    d["code"]["code"].as_str(),
                    Some("unused_mut" | "unused_parens")
                ) {
                    continue;
                }
                for child in d["children"].as_array().into_iter().flatten() {
                    for span in child["spans"].as_array().into_iter().flatten() {
                        if span["suggestion_applicability"] == "MachineApplicable"
                            && span["suggested_replacement"] == ""
                        {
                            if let (Some(a), Some(b)) =
                                (span["byte_start"].as_u64(), span["byte_end"].as_u64())
                            {
                                edits.push((a as usize, b as usize));
                            }
                        }
                    }
                }
            }
            edits.sort_unstable();
            let mut code = fs::read_to_string(&file)?;
            let mut end = code.len();
            for (a, b) in edits.into_iter().rev() {
                if b <= end && matches!(code.get(a..b), Some("mut " | "(" | ")")) {
                    code.replace_range(a..b, "");
                    end = a;
                }
            }
            fs::write(&file, code)?;
        }
        let _ = command("rustfmt")
            .args(["--edition", "2021", "--config", "skip_children=true"])
            .arg(&file)
            .output();
        let check = command("rustc")
            .args([
                "--edition=2021",
                "--emit=metadata",
                "--crate-type",
                if bin { "bin" } else { "lib" },
                "--error-format=short",
                "-Awarnings",
                "--out-dir",
            ])
            .arg(temp.path())
            .arg(&file)
            .output()
            .map_err(|e| format!("Rust compiler unavailable: {e}"))?;
        if !check.status.success() {
            let msg = String::from_utf8_lossy(&check.stderr)
                .replace(&file.to_string_lossy().to_string(), "unit.rs");
            if msg.contains("rustup") || msg.contains("toolchain") {
                return Err(msg.into());
            }
            let path = format!("review/{id}.rs.txt");
            fs::create_dir_all(out.join("review"))?;
            fs::copy(&file, out.join(&path))?;
            self.fallback(name, src, msg.chars().take(500).collect(), path);
            return Ok(());
        }
        let path = if bin {
            format!("src/bin/{id}.rs")
        } else {
            format!("src/{id}.rs")
        };
        fs::create_dir_all(out.join("src/bin"))?;
        fs::copy(file, out.join(&path))?;
        let detail = if bin {
            format!("cargo run --bin {id}")
        } else {
            format!("Library module: {id}")
        };
        self.add(name, "converted", detail, path);
        Ok(())
    }
    fn walk(&mut self, root: &Path, path: &Path, out: &Path, depth: usize) -> Result<()> {
        if depth > 48 || self.entries.len() >= LIMIT {
            return Err("Folder exceeds depth or file limit".into());
        }
        let meta = fs::symlink_metadata(path)?;
        let name = path.strip_prefix(root)?.to_string_lossy().into_owned();
        #[cfg(windows)]
        let link = {
            use std::os::windows::fs::MetadataExt;
            meta.file_attributes() & 1024 != 0
        };
        #[cfg(not(windows))]
        let link = meta.is_symlink();
        if link {
            self.note(name, "skipped", "Link or reparse point");
            return Ok(());
        }
        if meta.is_dir() {
            if depth > 0
                && (ignore(&path.file_name().unwrap_or_default().to_string_lossy())
                    || path.join(".rusty-output").exists()
                    || path.canonicalize()? == out)
            {
                return Ok(());
            }
            let mut children = fs::read_dir(path)?
                .take(LIMIT + 1)
                .collect::<io::Result<Vec<_>>>()?;
            if children.len() > LIMIT {
                return Err("Too many directory entries".into());
            }
            children.sort_by_key(|a| a.file_name());
            for c in children {
                self.walk(root, &c.path(), out, depth + 1)?
            }
        } else if meta.is_file() {
            match fs::File::open(path) {
                Ok(f) => self.file(name, meta.len(), f, out)?,
                Err(e) => self.note(name, "review", &e.to_string()),
            }
        }
        Ok(())
    }
    fn zip(&mut self, path: &Path, out: &Path) -> Result<()> {
        if path.metadata()?.len() > 64 * 1024 * 1024 {
            return Err("ZIP exceeds 64 MiB".into());
        }
        let mut archive = zip::ZipArchive::new(fs::File::open(path)?)?;
        if archive.len() > LIMIT {
            return Err("ZIP exceeds 5000 entries".into());
        }
        for i in 0..archive.len() {
            let f = archive.by_index(i)?;
            if f.is_dir()
                || f.is_symlink()
                || f.enclosed_name().is_none()
                || f.name().split(['/', '\\']).any(ignore)
            {
                continue;
            }
            self.file(f.name().into(), f.size(), f, out)?;
        }
        Ok(())
    }
    fn finish(&self, out: &Path) -> Result<()> {
        let mut readme=format!("# RUSTY migration\n\n{} compiler-checked | {} need review | {} inspected | {} skipped\n\nEach source is independent. Review numeric types, edge cases, input/output and dependencies before running. Compiler checks do not establish equivalent behavior. See report.json for details.\n\n",self.converted,self.review,self.inspected,self.skipped);
        let mut modules = String::new();
        if !self.project_status.is_empty() {
            readme+=&format!("## Combined project\n\n{}\n\nRepair requests: {}. Check project-log.txt for details. Inspect generated code before running it.\n\n",self.project_status,self.repairs);
        }
        if self.ai_requests > 0 {
            readme+=&format!("{} AI requests attempted. {} input files have original drafts in ai-drafts/. The individual drafts are unverified.\n\n", self.ai_requests,self.ai_drafts);
        }
        for e in &self.entries {
            if e.status == "converted" {
                readme += &format!("- \x60{}\x60 - \x60{}\x60\n", e.output, e.detail);
                if !e.output.starts_with("src/bin/") {
                    modules += &format!("pub mod {};\n", &e.output[4..e.output.len() - 3]);
                }
            }
        }
        if self.converted > 0 {
            fs::write(out.join("Cargo.toml"),"[package]\nname = \"rusty_output\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[workspace]\n")?;
            if !modules.is_empty() {
                fs::write(out.join("src/lib.rs"), modules)?
            }
            if let Ok(info) = command("rustc").arg("--version").output() {
                if info.status.success() {
                    if let Some(v) = String::from_utf8_lossy(&info.stdout)
                        .split_whitespace()
                        .nth(1)
                        .filter(|v| v.bytes().all(|b| b.is_ascii_digit() || b == b'.'))
                    {
                        fs::write(out.join("rust-toolchain"), v)?
                    }
                }
            }
        } else {
            readme += "No separate local Cargo targets were created.\n"
        }
        fs::write(out.join("README.md"), readme)?;
        fs::write(out.join("report.json"), serde_json::to_vec_pretty(self)?)?;
        Ok(())
    }
}
fn github(url: &str) -> Result<String> {
    let parts: Vec<_> = url
        .trim_end_matches('/')
        .strip_prefix("https://github.com/")
        .ok_or("Use https://github.com/owner/repo")?
        .split('/')
        .collect();
    if parts.len() != 2
        || parts.iter().any(|s| {
            s.is_empty()
                || matches!(*s, "." | "..")
                || !s
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        })
    {
        return Err("Use a public GitHub repository URL without branch or query".into());
    }
    Ok(format!(
        "https://codeload.github.com/{}/{}/zip/HEAD",
        parts[0],
        parts[1].trim_end_matches(".git")
    ))
}
fn run() -> Result<()> {
    let mut args: Vec<_> = env::args().skip(1).collect();
    let project = args
        .last()
        .is_some_and(|a| a == "--project" || a == "--studio-project");
    let studio = args
        .last()
        .is_some_and(|a| a == "--studio" || a == "--studio-project");
    let hybrid = project || studio || args.last().is_some_and(|a| a == "--hybrid");
    if hybrid {
        args.pop();
    }
    let key = env::var("RUSTY_AI_KEY").unwrap_or_default();
    env::remove_var("RUSTY_AI_KEY");
    if args.is_empty() || args[0] == "--help" {
        println!(
            "rusty convert <file|folder|zip|https://github.com/owner/repo> [--out NEW_FOLDER] [--hybrid|--project]"
        );
        return Ok(());
    }
    if args[0] != "convert" || !(args.len() == 2 || args.len() == 4 && args[2] == "--out") {
        return Err("See rusty --help".into());
    }
    let input = &args[1];
    let temp = tempfile::tempdir()?;
    let path = if input.contains("://") {
        let url = github(input)?;
        let zip = temp.path().join("repo.zip");
        let download = command("curl")
            .args([
                "-q",
                "-fsS",
                "--max-time",
                "90",
                "--max-filesize",
                "67108864",
                "-o",
            ])
            .arg(&zip)
            .arg(url)
            .output()?;
        if !download.status.success() {
            return Err(format!(
                "GitHub download failed: {}",
                String::from_utf8_lossy(&download.stderr)
            )
            .into());
        }
        zip
    } else {
        PathBuf::from(input).canonicalize()?
    };
    let dest = if let Some(path) = args.get(3) {
        PathBuf::from(path)
    } else {
        let home = env::var_os("USERPROFILE")
            .or_else(|| env::var_os("HOME"))
            .ok_or("Specify --out NEW_FOLDER")?;
        let base = PathBuf::from(home).join("RustyStudio/Conversions");
        fs::create_dir_all(&base)?;
        base.join(format!(
            "run-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_millis()
        ))
    };
    fs::create_dir(&dest)
        .map_err(|e| format!("Choose a new output directory ({}): {e}", dest.display()))?;
    let out = dest.canonicalize()?;
    fs::write(out.join(".rusty-output"), "RUSTY 0.3\n")?;
    let mut r = Report::default();
    if hybrid {
        let kib = env::var("RUSTY_LOCAL_KIB")
            .unwrap_or_else(|_| "12".into())
            .parse::<u64>()?;
        if kib > 512 {
            return Err("Threshold must be 0 to 512 KiB".into());
        }
        r.threshold = Some(kib * 1024);
    }
    if path.is_file() && ext(&path.to_string_lossy()) == "zip" {
        r.zip(&path, &out)?
    } else {
        r.walk(
            if path.is_dir() {
                &path
            } else {
                path.parent().ok_or("Missing parent")?
            },
            &path,
            &out,
            0,
        )?
    }
    if hybrid {
        r.finish(&out)?;
        ai::process(&mut r, &out, studio, key, project)?;
        if !r.project_status.is_empty() {
            println!("{}", r.project_status);
        }
        println!(
            "{} AI requests, {} files with AI drafts",
            r.ai_requests, r.ai_drafts
        );
    }
    r.finish(&out)?;
    println!(
        "{} converted, {} review, {} inspected, {} skipped\nOutput: {}",
        r.converted,
        r.review,
        r.inspected,
        r.skipped,
        dest.display()
    );
    for e in r.entries.iter().take(30) {
        println!("{} {:?} {}", e.status, e.source, e.detail)
    }
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("RUSTY: {e}");
        std::process::exit(1)
    }
}
