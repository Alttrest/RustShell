param([string]$OutputDirectory = "")
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
if (-not $OutputDirectory) { $OutputDirectory = Join-Path $root 'dist' }
[IO.Directory]::CreateDirectory($OutputDirectory) | Out-Null
$OutputDirectory = [IO.Path]::GetFullPath($OutputDirectory)
$target = Join-Path $OutputDirectory 'build'
$previous = $env:CARGO_TARGET_DIR
try {
    $env:CARGO_TARGET_DIR = $target
    & cargo build --release --locked --manifest-path (Join-Path $root 'Cargo.toml')
    if ($LASTEXITCODE -ne 0) { throw 'Cargo build failed.' }
    $env:RUSTSHELL_PAYLOAD = Join-Path $target 'release/rust-shell.exe'
    $setup = Join-Path $OutputDirectory 'RustShell-Setup-7.1.1.exe'
    & rustc --edition 2021 -C opt-level=s -C strip=symbols (Join-Path $PSScriptRoot 'setup.rs') -o $setup
    if ($LASTEXITCODE -ne 0) { throw 'Installer build failed.' }
    Get-FileHash -Algorithm SHA256 $setup | ForEach-Object {
        "$($_.Hash.ToLowerInvariant())  RustShell-Setup-7.1.1.exe" | Set-Content -Encoding ascii (Join-Path $OutputDirectory 'SHA256SUMS.txt')
    }
} finally {
    $env:CARGO_TARGET_DIR = $previous
    Remove-Item Env:RUSTSHELL_PAYLOAD -ErrorAction SilentlyContinue
}
