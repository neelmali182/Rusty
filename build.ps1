param([switch]$StudioOnly)
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
$build = Join-Path $HOME 'RustyStudio\build'
New-Item -ItemType Directory -Force -Path $build | Out-Null
if (!$StudioOnly) {
    $previousFlags = $env:CARGO_ENCODED_RUSTFLAGS
    $previousCFlags = $env:CFLAGS
    try {
        $env:CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$HOME=rusty-build"
        $env:CFLAGS="$previousCFlags -DNDEBUG"
        cargo build --release --locked --target-dir "$HOME\RustyStudio\target"
        if ($LASTEXITCODE) { throw 'Rust build failed' }
    } finally {
        $env:CARGO_ENCODED_RUSTFLAGS=$previousFlags
        $env:CFLAGS=$previousCFlags
    }
    Copy-Item "$HOME\RustyStudio\target\release\rusty.exe" . -Force
}
$framework="$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319"
& "$framework\csc.exe" /nologo /target:winexe /codepage:65001 /optimize+ "/out:$build\Rusty Studio.exe" /resource:Studio.xaml,Studio.xaml /resource:AI.xaml,AI.xaml "/lib:$framework\WPF" /r:PresentationCore.dll,PresentationFramework.dll,WindowsBase.dll,System.Xaml.dll,System.Web.Extensions.dll,System.Windows.Forms.dll Studio.cs Review.cs
if ($LASTEXITCODE) { throw 'Studio build failed' }
Copy-Item "$build\Rusty Studio.exe" . -Force
New-Item -ItemType Directory -Force -Path dist | Out-Null
& "$framework\csc.exe" /nologo /target:winexe /platform:x64 /codepage:65001 /optimize+ "/out:$build\rusty.exe" /resource:Studio.xaml,Studio.xaml /resource:AI.xaml,AI.xaml /resource:rusty.exe,rusty.exe /resource:rust-toolchain,rust-toolchain /resource:examples\countdown.js,countdown.js /resource:examples\factorial.c,factorial.c /resource:examples\squares.py,squares.py "/lib:$framework\WPF" /r:PresentationCore.dll,PresentationFramework.dll,WindowsBase.dll,System.Xaml.dll,System.Web.Extensions.dll,System.Windows.Forms.dll Studio.cs Review.cs
if ($LASTEXITCODE) { throw 'Standalone desktop build failed' }
Copy-Item "$build\rusty.exe" dist -Force
