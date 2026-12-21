#requires -Version 7.0
param([switch]$Offline, [switch]$Test, [switch]$PlaybackTest)
$ErrorActionPreference = 'Stop'

function Expand-Dependency($archive, $dir, [string[]]$options) {
    New-Item -ItemType Directory -Force $dir | Out-Null
    tar.exe -xf $archive -C $dir @options
    if ($LASTEXITCODE) { throw "无法解压 $archive，请确认 tar.exe 支持 zstd 和 7z。" }
}

function Install-LocalTools {
    $stamp = '.build/dependencies.sha256'
    $hash = (Get-FileHash tools/dependencies.json).Hash
    if ((Test-Path $stamp) -and (Get-Content $stamp) -eq $hash) { return }
    New-Item -ItemType Directory -Force .build/downloads | Out-Null
    foreach ($dep in (Get-Content -Raw tools/dependencies.json | ConvertFrom-Json)) {
        $path = ".build/downloads/$($dep.file)"
        if (!(Test-Path -LiteralPath $path) -or (Get-FileHash -LiteralPath $path).Hash -ne $dep.sha256) {
            if ($Offline) { throw "缺少依赖或校验失败 $path，请联网构建一次。" }
            Write-Host "下载 $($dep.file)"
            Invoke-WebRequest -Uri $dep.url -OutFile $path
            if ((Get-FileHash -LiteralPath $path).Hash -ne $dep.sha256) { throw "SHA-256 校验失败 $path" }
        }
        Write-Host "解压 $($dep.file)"
        switch -Wildcard ($dep.file) {
            '*.tar.xz' { Expand-Dependency $path .build/rust @('--strip-components','2') }
            '*.tar.zst' {
                $files = if ($dep.file -like '*-binutils-*') {
                    'mingw64/bin/as.exe','mingw64/bin/dlltool.exe','mingw64/bin/windres.exe'
                } else { 'mingw64/bin' }
                Expand-Dependency $path .build/msys $files
            }
            'rune.tar.gz' {
                $rune = 'rune-' + $dep.url.Split('/')[-1]
                Expand-Dependency $path .build/vendor/rune @(
                    '--strip-components','1',"$rune/crates","$rune/Cargo.toml","$rune/Cargo.lock","$rune/examples","$rune/LICENSE"
                )
            }
            '*.7z' { Expand-Dependency $path .build/mpv @('libmpv-2.dll','libmpv.dll.a','include') }
            default { throw "未知依赖 $path" }
        }
    }
    Set-Content $stamp -Value $hash
}

function Copy-Notices {
    $dest = 'KTP/Notices'
    New-Item -ItemType Directory -Force $dest | Out-Null
    Copy-Item tools/notices/*.txt $dest
    $rune = '.build/vendor/rune'
    Copy-Item "$rune/LICENSE" "$dest/Rune-MIT.txt"
    Copy-Item "$rune/crates/rune-text-fonts/assets/*-LICENSE.txt" $dest
    Copy-Item "$rune/crates/rune-win32/LICENSE-MIT" "$dest/rune-win32-MIT.txt"
    Copy-Item "$rune/crates/rune-svg/LICENSE-BSD-3-CLAUSE" "$dest/rune-svg-BSD.txt"
    Copy-Item "$rune/crates/rune-brotli/LICENSE-MIT" "$dest/rune-brotli-MIT.txt"
    Copy-Item "$rune/crates/rune-brotli/LICENSE-BSD-3-CLAUSE" "$dest/rune-brotli-BSD.txt"
    Copy-Item "$env:CARGO_HOME/registry/src/*/bytemuck-*/LICENSE-MIT" "$dest/bytemuck-MIT.txt"
    Copy-Item "$env:CARGO_HOME/registry/src/*/raw-window-handle-*/LICENSE-MIT.md" "$dest/raw-window-handle-MIT.md"
}

$oldPath = $env:PATH
$oldHome = $env:CARGO_HOME
$oldTarget = $env:CARGO_TARGET_DIR
Push-Location -LiteralPath (Split-Path $PSScriptRoot)
try {
    Install-LocalTools
    $env:PATH = "$pwd\.build\rust\bin;$pwd\.build\msys\mingw64\bin;$pwd\KTP;$oldPath"
    $env:CARGO_HOME = "$pwd\.build\cargo"
    $env:CARGO_TARGET_DIR = "$pwd\.build\target"
    $flags = @('--locked', '--release', '--message-format', 'short')
    if ($Offline) { $flags += '--offline' }
    New-Item -ItemType Directory -Force KTP | Out-Null
    Copy-Item .build/mpv/libmpv-2.dll KTP/ -Force
    if ($Test) {
        cargo.exe test --workspace @flags
        if ($LASTEXITCODE) { throw '交互测试失败' }
    }
    if ($PlaybackTest) {
        cargo.exe run @flags --features playback-test -- --test-playback
        if ($LASTEXITCODE) { throw '显卡播放测试失败' }
    }
    cargo.exe build @flags
    if ($LASTEXITCODE) { throw '编译失败' }
    Copy-Item .build/target/release/ktp.exe KTP/KTP.exe -Force
    Copy-Notices
    Copy-Item README.md KTP/README.md
    Write-Host "已生成 $pwd\KTP\KTP.exe"
} finally {
    $env:PATH = $oldPath
    $env:CARGO_HOME = $oldHome
    $env:CARGO_TARGET_DIR = $oldTarget
    Pop-Location
}
