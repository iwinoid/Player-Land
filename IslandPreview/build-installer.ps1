param([switch]$SkipBuild)
$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $PSScriptRoot
$version = '0.1.0'
$oldPath = $env:PATH
$oldCargo = $env:CARGO_HOME
$oldTarget = $env:CARGO_TARGET_DIR

Push-Location -LiteralPath $PSScriptRoot
try {
    $env:PATH = "$root\.build\rust\bin;$root\.build\msys\mingw64\bin;$PSScriptRoot\KTP-Island;$oldPath"
    $env:CARGO_HOME = "$root\.build\cargo"
    $env:CARGO_TARGET_DIR = "$root\.build\target"

    if (-not $SkipBuild) {
        & "$PSScriptRoot\build.ps1" -Package
        if ($LASTEXITCODE) { throw '主程序编译失败' }
    }

    # 1. Stage clean PlayerLand release payload (`PlayerLand.exe` + `libmpv-2.dll` + `Notices` + `README.md`).
    $stageRoot = Join-Path $root '.build\installer-stage'
    $payloadDir = Join-Path $stageRoot 'PlayerLand'
    if (Test-Path -LiteralPath $stageRoot) {
        Remove-Item -LiteralPath $stageRoot -Recurse -Force
    }
    New-Item -ItemType Directory -Force -Path $payloadDir | Out-Null
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'KTP-Island\KTP-Island.exe') -Destination (Join-Path $payloadDir 'PlayerLand.exe') -Force
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'KTP-Island\libmpv-2.dll') -Destination (Join-Path $payloadDir 'libmpv-2.dll') -Force
    if (Test-Path -LiteralPath (Join-Path $PSScriptRoot 'KTP-Island\Notices')) {
        Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'KTP-Island\Notices') -Destination (Join-Path $payloadDir 'Notices') -Recurse -Force
    }
    if (Test-Path -LiteralPath (Join-Path $PSScriptRoot 'KTP-Island\README.md')) {
        Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'KTP-Island\README.md') -Destination (Join-Path $payloadDir 'README.md') -Force
    }

    # 2. Build portable ZIP (also embedded as the installer payload).
    $portableZip = Join-Path $PSScriptRoot "PlayerLand-$version-Windows-x64-Portable.zip"
    if (Test-Path -LiteralPath $portableZip) {
        Remove-Item -LiteralPath $portableZip -Force
    }
    Compress-Archive -LiteralPath $payloadDir -DestinationPath $portableZip -CompressionLevel Optimal -Force

    # 3. Compile native zero-dependency Rust Windows Setup stub (with Player Land icon + DPI-aware manifest).
    $installerManifest = Join-Path $PSScriptRoot 'installer\Cargo.toml'
    cargo.exe build --manifest-path $installerManifest --release --message-format short
    if ($LASTEXITCODE) { throw '安装程序桩编译失败' }

    $stubExe = Join-Path $env:CARGO_TARGET_DIR 'release\playerland-setup.exe'
    $setupExe = Join-Path $PSScriptRoot "PlayerLand-$version-Windows-x64-Setup.exe"

    # 4. Assemble single-file self-extracting installer: [stub.exe][portable.zip][u64 payload_len]["PLNDINST"].
    $outStream = [System.IO.File]::Create($setupExe)
    try {
        $stubBytes = [System.IO.File]::ReadAllBytes($stubExe)
        $outStream.Write($stubBytes, 0, $stubBytes.Length)

        $zipInfo = Get-Item -LiteralPath $portableZip
        $zipLen = [uint64]$zipInfo.Length
        $zipStream = [System.IO.File]::OpenRead($portableZip)
        try {
            $zipStream.CopyTo($outStream)
        } finally {
            $zipStream.Dispose()
        }

        $lenBytes = [System.BitConverter]::GetBytes($zipLen)
        $magicBytes = [System.Text.Encoding]::ASCII.GetBytes('PLNDINST')
        $outStream.Write($lenBytes, 0, 8)
        $outStream.Write($magicBytes, 0, 8)
    } finally {
        $outStream.Dispose()
    }

    Remove-Item -LiteralPath $stageRoot -Recurse -Force -ErrorAction SilentlyContinue
    Write-Output "Built installer: $setupExe ($([math]::Round((Get-Item $setupExe).Length / 1MB, 2)) MB)"
    Write-Output "Built portable : $portableZip ($([math]::Round((Get-Item $portableZip).Length / 1MB, 2)) MB)"
} finally {
    $env:PATH = $oldPath
    $env:CARGO_HOME = $oldCargo
    $env:CARGO_TARGET_DIR = $oldTarget
    Pop-Location
}
