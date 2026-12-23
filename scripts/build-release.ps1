# Tests the app, then writes the installer, the portable program and their checksums to releases/.
# Needs Rust and Inno Setup 6.7 or newer.
$ErrorActionPreference = 'Stop'

$root = Split-Path $PSScriptRoot
$manifest = Join-Path $root 'src-tauri\Cargo.toml'
$releases = Join-Path $root 'releases'
$name = 'Web-Uploader-for-Cloudflare'

function Invoke-Cargo {
    cargo @args
    if ($LASTEXITCODE -ne 0) { throw "cargo $($args[0]) failed" }
}

function Find-InnoSetup {
    $folders = "$env:LOCALAPPDATA\Programs", ${env:ProgramFiles(x86)}, $env:ProgramFiles
    $compiler = $folders | ForEach-Object { "$_\Inno Setup 6\ISCC.exe" } | Where-Object { Test-Path $_ } | Select-Object -First 1
    if (-not $compiler) { throw 'Inno Setup 6 was not found. Install it from https://jrsoftware.org/isdl.php' }
    return $compiler
}

$inno = Find-InnoSetup
# Panic messages hold source paths: keeps the name of this computer's user out of the program.
if ($env:USERPROFILE -notmatch ' ') { $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = "--remap-path-prefix=$env:USERPROFILE=~" }
Push-Location $root
try {
    Invoke-Cargo test --manifest-path $manifest
    # What `tauri build` does without its bundles: the interface is built into the program.
    Invoke-Cargo build --release --locked --features tauri/custom-protocol --manifest-path $manifest

    $package = (cargo metadata --manifest-path $manifest --no-deps --format-version 1 | ConvertFrom-Json)
    $version = $package.packages[0].version
    $built = Join-Path $package.target_directory 'release'

    New-Item -ItemType Directory -Force $releases | Out-Null
    $setup = Join-Path $releases "$name-Setup-$version.exe"
    $portable = Join-Path $releases "$name-Portable-$version.exe"
    Copy-Item (Join-Path $built 'web-uploader-for-cloudflare.exe') $portable
    & $inno /Qp "/DAppVersion=$version" "/DAppExe=$portable" "/DOutputDir=$releases" (Join-Path $root 'installer\setup.iss')
    if ($LASTEXITCODE -ne 0) { throw 'Inno Setup failed' }

    $setup, $portable | ForEach-Object {
        "$((Get-FileHash $_ -Algorithm SHA256).Hash.ToLower())  $(Split-Path $_ -Leaf)"
    } | Set-Content (Join-Path $releases 'SHA256SUMS.txt') -Encoding ascii
    Get-ChildItem $releases | Select-Object Name, Length
}
finally {
    Pop-Location
}
