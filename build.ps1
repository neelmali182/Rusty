param([switch]$StudioOnly)
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
$build = Join-Path $HOME 'RustyStudio\build'
New-Item -ItemType Directory -Force -Path $build | Out-Null
if (!$StudioOnly) {
    cargo build --release --locked --target-dir "$HOME\RustyStudio\target"
    if ($LASTEXITCODE) { throw 'Rust build failed' }
    Copy-Item "$HOME\RustyStudio\target\release\rusty.exe" . -Force
}
$framework="$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319"
& "$framework\csc.exe" /nologo /target:winexe /codepage:65001 /optimize+ "/out:$build\Rusty Studio.exe" /resource:Studio.xaml,Studio.xaml /resource:AI.xaml,AI.xaml "/lib:$framework\WPF" /r:PresentationCore.dll,PresentationFramework.dll,WindowsBase.dll,System.Xaml.dll,System.Web.Extensions.dll,System.Windows.Forms.dll Studio.cs Review.cs
if ($LASTEXITCODE) { throw 'Studio build failed' }
Copy-Item "$build\Rusty Studio.exe" . -Force
