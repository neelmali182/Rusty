# RUSTY 0.3

RUSTY converts small Python, JavaScript and C programs locally and offers opt-in AI translation for larger files and project batches. The engine uses Rust and Tree-sitter. The Windows desktop interface uses C# and WPF.

[Download rusty.exe for Windows x64](https://github.com/neelmali182/Rusty/releases/latest/download/rusty.exe) · [Release notes](https://github.com/neelmali182/Rusty/releases/latest) · [Build from source](#building-and-testing)

The single-file desktop download contains the converter and examples. It requires Windows x64 with .NET Framework 4.8, rustup with Rust 1.98.1 MSVC, Cargo and the Visual Studio C++ build tools with Windows SDK. Install Rust with rustup and run **rustup toolchain install 1.98.1** if needed. After setup, local translation needs no network or API key. Public GitHub imports and hosted AI use the network.

## First run

1. Open the release download **rusty.exe**. It unpacks the embedded engine, toolchain selector and examples into a temporary folder for this session.
2. Choose **Convert the examples**. Click a row to see the generated code. Select **Open output** to view the Cargo project and report.
3. Drop one file, folder or ZIP into the app, or paste a public repository URL such as `https://github.com/owner/repo`. Click **Convert to Rust**.
4. If the output has a Cargo.toml, review the code and run `cargo check --all-targets` in that folder. The generated README lists the run command for each binary.

Default exports go to a new directory in `%USERPROFILE%\RustyStudio\Conversions`. Choose a writable local location if Windows prevents an export to OneDrive. The app does not overwrite an existing project. A failed job may leave a partial export.

## Combine + repair

1. Enable **Hybrid AI** and leave **Combine + repair** checked. Choose a folder or public repository and click **Convert to Rust**.
2. Inspect the preview. Small locally converted units appear as generated Rust. Other eligible files appear as original source. **Select all batches** includes every candidate. Unchecked batches and skipped files stay outside the combined project.
3. Enter your provider, model ID and API key. **Combine selected** approves selected translations, one assembly call and up to three additional repair calls. Assembly and repair send generated modules and source diagnostics to the chosen provider. **Keep local only** cancels AI processing.
4. Open the **combined/** folder after a successful build. Its Cargo.toml describes one binary or library, with a Rust module per local unit and per translated AI batch. The top-level project still contains independent local conversions. See **project-log.txt** for module mappings and build errors.

RUSTY creates its own dependency-free manifest, checks generated tokens for unsupported constructs and runs an offline Cargo build in a temporary directory. The converter never runs the output. A successful build does not establish behavioral equivalence or safety. Inspect the sources and test with known inputs before use. Use trusted inputs and providers. The compiler runs without an OS sandbox.

**Limits.** Assembly accepts up to 512 KiB of combined Rust source, subject to your model's context limit. Only standard-library code is supported. External dependencies, build scripts, unsafe code, environment and include macros, custom macro definitions, external module declarations and most attributes are excluded. If assembly fails, original conversions remain available. No generated project or input is automatically pushed to GitHub.

## Hybrid AI

1. Enable **Hybrid AI**. Files smaller than 12 KiB use the local translator first by default. Larger files, unsupported syntax, local compiler failures and additional source types go to a review queue. Choose 0 KiB to queue all eligible files.
2. Click **Convert to Rust**. If there are AI candidates, review their contents. Up to eight files in scan order share a request, with a 48 KiB combined source target. A single larger file goes alone, up to the 512 KiB input limit. Check your provider's input and output limits before sending.
3. Choose a preset or enter a full OpenAI-compatible Chat Completions endpoint. Enter the provider's model ID and key. Presets include OpenAI, Gemini, Claude, OpenRouter and a local server. The client expects non-streaming messages and a text response at `choices[0].message.content`. APIs requiring different payloads, query parameters or custom authentication need a compatible gateway.
4. For drafts only, clear **Combine + repair** before converting. **Send selected** shares the checked relative paths and source texts with the service. Each successful translation produces a shared draft in ai-drafts/. Draft-only mode skips assembly and compilation of AI code.

**Privacy and cost** — Hosted providers may bill requests and retain code. Check all selected files for embedded credentials, personal data and licensing restrictions. There is no automatic secret redaction. Binary files, .env files and unrecognized extensions are excluded. The Studio key is passed through a process pipe and is not saved to settings, reports or command arguments. Use a trusted endpoint. HTTP is limited to loopback servers, where the key may be blank.

AI candidates include C++, headers, TS/TSX, JSX, Java, C#, Go, Ruby, PHP, Kotlin, Swift, Lua, Scala, Dart, Zig, Rust, Perl, R, shell and PowerShell source.

## PowerShell

The CLI is the **repository-root** rusty.exe built by build.ps1. The release asset and dist/rusty.exe are desktop applications. Run CLI commands from the source checkout so rustup sees the pinned toolchain.

```powershell
.\rusty.exe convert .\examples
.\rusty.exe convert .\examples\squares.py --out "$HOME\my-squares-project"
.\rusty.exe convert "C:\path with spaces\sources.zip"
.\rusty.exe convert https://github.com/owner/repo
```

An explicit output folder must be new and its parent must exist. GitHub import uses curl and downloads a snapshot of the default branch. It does not use credentials, initialize submodules, or run the repository's code. Use a local checkout for private repositories. Check redistribution rights and retain any applicable notices.

For hybrid CLI runs, set `RUSTY_AI_ENDPOINT` and `RUSTY_AI_MODEL` in your process environment. For hosted services supply `RUSTY_AI_KEY` through a secret manager. Keep credentials out of the repository. This example targets a local compatible server.

```powershell
$env:RUSTY_AI_ENDPOINT = "http://127.0.0.1:11434/v1/chat/completions"
$env:RUSTY_AI_MODEL = "your-installed-model"
$env:RUSTY_LOCAL_KIB = "0"
.\rusty.exe convert .\examples --hybrid
.\rusty.exe convert .\examples --project
```

The CLI lists paths and sizes before sending. Type request numbers such as `1,3`, type `SEND` for all, or press Enter to cancel. The desktop review window also shows full source text.

## Reading the report

| Status | Meaning |
|---|---|
| converted | Rust passed a standalone rustc metadata check. Each program is in src/bin. Function-only units become modules in src/lib.rs. |
| AI draft | A provider returned an unverified translation. The report counts input files and requests separately. |
| review | Unsupported syntax, an input limit or a compiler error. Failed compiler drafts are kept under review as text. See report.json. |
| inspected | EXE, DLL or MSI header information only. No execution, extraction or decompilation. |
| skipped | Unrecognized file type or link. |

The CLI returns success for a completed scan even when no file converted. Check the counts in report.json. A nonempty project_file indicates a successful combined build. project_status describes the result and repairs counts additional AI repair requests.

## Local translation scope

- Python (.py), JavaScript (.js, .mjs, .cjs) and C (.c) subsets. UTF-8 only.
- Simple numeric functions, variables, arithmetic, comparisons, conditionals, loops and console output. Includes Python range loops, simple f-strings, expression-bodied JS arrows, template literals, C puts and a limited printf. The examples are executable specifications.
- No cross-file linking, import resolution, classes, frameworks, C pointers, general macros, asynchronous code, or full language runtimes. Dependencies and assets are not copied. A single unsupported statement can put the entire file in review.
- Function parameters and numeric returns generally use i64. Rust inference, overflow, integer division, negative remainders, truthiness, formatting, Unicode length, variable scope and collection access can change results. Test against the original before relying on any translation.
- Source files up to 512 KiB, 200 attempts and 16 MiB of source per job. ZIP up to 64 MiB and 5,000 entries. Folders up to 5,000 files and 48 levels. Nested archives and common generated or dependency directories are ignored. ZIP members are processed in memory without extracting their paths.
- Use trusted inputs. Parsing and compiler checks run on this machine without a sandbox. RUSTY does not run translated programs during conversion.

## Building and testing

Requires Windows x64 with .NET Framework 4.8, rustup with Rust 1.98.1 (MSVC), rustfmt, the MSVC C++ build tools, CMake and Windows SDK. Building from source downloads the locked Rust dependencies on first use. The desktop build uses the .NET Framework compiler installed with Windows. The converter needs rustc on PATH even when using the prebuilt app.

```powershell
.\build.ps1
cargo test --release --locked --target-dir "$HOME\RustyStudio\target"
cargo clippy --release --all-targets --target-dir "$HOME\RustyStudio\target" -- -D warnings
```

Tests compile and run the included examples and synthetic fixtures. Expected countdown output is 6, 4, 2, Go! on separate lines. The factorial example prints 6! = 720 and the squares program prints Total: 55.
