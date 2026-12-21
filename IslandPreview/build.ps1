param([switch]$Test, [switch]$Package)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$oldPath = $env:PATH
$oldCargo = $env:CARGO_HOME
$oldTarget = $env:CARGO_TARGET_DIR
Push-Location -LiteralPath $PSScriptRoot
try {
    $env:PATH = "$root\.build\rust\bin;$root\.build\msys\mingw64\bin;$PSScriptRoot\KTP-Island;$oldPath"
    $env:CARGO_HOME = "$root\.build\cargo"
    $env:CARGO_TARGET_DIR = "$root\.build\target"
    $flags = @('--release','--locked','--offline','--message-format','short')
    if ($Test) {
        cargo.exe test @flags
        if ($LASTEXITCODE) { throw '播放岛测试失败' }
    }
    cargo.exe build @flags
    if ($LASTEXITCODE) { throw '编译预览版失败' }
    Copy-Item -LiteralPath "$env:CARGO_TARGET_DIR\release\ktp-island.exe" -Destination 'KTP-Island/KTP-Island.exe' -Force
    if ($Package) {
        Compress-Archive -LiteralPath 'KTP-Island' -DestinationPath 'KTP-Island-Windows-x64.zip' -Force
    }
} finally {
    $env:PATH = $oldPath
    $env:CARGO_HOME = $oldCargo
    $env:CARGO_TARGET_DIR = $oldTarget
    Pop-Location
}
