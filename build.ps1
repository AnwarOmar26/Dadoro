param([switch]$Check)
$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
try {
    # Prefer the workspace toolchain if installed. A normal x64 MSVC Rust
    # installation needs no custom linker configuration.
    if (Test-Path '.tools\cargo\bin\cargo.exe') {
        $env:RUSTUP_HOME="$PWD\.tools\rustup"
        $env:CARGO_HOME="$PWD\.tools\cargo"
        $env:Path="$env:CARGO_HOME\bin;$env:Path"
    }
    if ((rustc -vV) -match 'host: x86_64-pc-windows-gnu') {
        $bin="$(rustc --print sysroot)\lib\rustlib\x86_64-pc-windows-gnu\bin"
        if (!(Test-Path "$bin\llvm-ar.exe")) {throw 'Install llvm-tools-preview with rustup component add llvm-tools-preview'}
        New-Item -ItemType Directory -Force .tools | Out-Null
        # llvm-ar is a multi-call executable. Its name selects LLVM dlltool.
        Copy-Item -LiteralPath "$bin\llvm-ar.exe" -Destination .tools\llvm-dlltool.exe -Force
        $env:Path="$PWD\.tools;$bin;$env:Path"
        $env:RUSTFLAGS='-C dlltool=llvm-dlltool.exe -C linker=rust-lld.exe -C linker-flavor=ld.lld -C link-self-contained=yes'
    }
    if ($Check) {
        cargo fmt --check
        if ($LASTEXITCODE) {throw 'Formatting check failed'}
        cargo clippy --all-targets -- -D warnings
        if ($LASTEXITCODE) {throw 'Clippy failed'}
        cargo test
        if ($LASTEXITCODE) {throw 'Tests failed'}
    }
    cargo build --release --locked
    if ($LASTEXITCODE) {throw 'Release build failed'}
    New-Item -ItemType Directory -Path dist -Force | Out-Null
    Copy-Item -LiteralPath target\release\dadoro.exe -Destination dist\Dadoro.exe -Force
    Write-Host "Built $PWD\dist\Dadoro.exe"
} finally {
    Pop-Location
}
