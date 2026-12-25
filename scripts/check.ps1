#Requires -Version 5.1
<#
.SYNOPSIS
    Гейт безопасности oh_my_harness: одна команда — все проверки подряд.

.DESCRIPTION
    Состав (контракт — GPT_Audit/11_security_foundation.md, этап 5):
      1-2.  cargo fmt --check          (root workspace и src-tauri)
      3-4.  cargo clippy -D warnings   (root workspace и src-tauri)
      5-6.  cargo test                 (root workspace и src-tauri)
      7-8.  npm test + tsc --noEmit    (ui)
      9-10. cargo audit                (оба Cargo.lock; исключение RUSTSEC-2026-0543,
                                        см. GPT_Audit/12_zapusk.md)

    Все шаги выполняются до конца; в конце — сводка.
    Exit 0 — дерево чистое; exit 1 — хотя бы один шаг упал.

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File scripts\check.ps1
    (pwsh 7: pwsh -File scripts/check.ps1)
#>
[CmdletBinding()]
param()

$ErrorActionPreference = 'Continue'
$repo = Split-Path -Parent $PSScriptRoot
$failed = @()

# ---------- preflight: окружение ----------
if (-not (Test-Path (Join-Path $repo 'ui\node_modules'))) {
    Write-Host 'preflight: нет ui\node_modules — сначала выполни `npm install` в каталоге ui\' -ForegroundColor Red
    exit 1
}
cmd.exe /c 'cargo audit --version' *> $null
if ($LASTEXITCODE -ne 0) {
    Write-Host 'preflight: cargo audit не установлен — выполни `cargo install cargo-audit`' -ForegroundColor Red
    exit 1
}
$LASTEXITCODE = 0

function Run-Step {
    param([string]$Name, [string]$Dir, [string]$CommandLine)
    Write-Host ('==> ' + $Name) -ForegroundColor Cyan
    Push-Location $Dir
    cmd.exe /c $CommandLine 2>&1 | ForEach-Object { Write-Host ([string]$_) }
    $code = $LASTEXITCODE
    Pop-Location
    if ($code -ne 0) {
        Write-Host ('    FAIL: ' + $Name + ' (exit ' + $code + ')') -ForegroundColor Red
        $script:failed += $Name
    }
    else {
        Write-Host '    ok' -ForegroundColor Green
    }
}

# ---------- шаги гейта ----------
$tauri = Join-Path $repo 'src-tauri'
$ui = Join-Path $repo 'ui'

$steps = @(
    @{ Name = 'fmt: root workspace';          Dir = $repo;   Cmd = 'cargo fmt --all --check' }
    @{ Name = 'fmt: src-tauri';               Dir = $tauri;  Cmd = 'cargo fmt --all --check' }
    @{ Name = 'clippy: root workspace';       Dir = $repo;   Cmd = 'cargo clippy --workspace --all-targets -- -D warnings' }
    @{ Name = 'clippy: src-tauri';            Dir = $tauri;  Cmd = 'cargo clippy --workspace --all-targets -- -D warnings' }
    @{ Name = 'test: root workspace';         Dir = $repo;   Cmd = 'cargo test --workspace' }
    @{ Name = 'test: src-tauri';              Dir = $tauri;  Cmd = 'cargo test' }
    @{ Name = 'test: ui (vitest)';            Dir = $ui;     Cmd = 'npm test' }
    @{ Name = 'tsc: ui --noEmit';             Dir = $ui;     Cmd = 'npx tsc --noEmit' }
    @{ Name = 'audit: root Cargo.lock';       Dir = $repo;   Cmd = 'cargo audit --ignore RUSTSEC-2026-0543' }
    @{ Name = 'audit: src-tauri Cargo.lock';  Dir = $tauri;  Cmd = 'cargo audit --ignore RUSTSEC-2026-0543' }
)

foreach ($s in $steps) {
    Run-Step -Name $s.Name -Dir $s.Dir -CommandLine $s.Cmd
}

# ---------- сводка ----------
Write-Host ''
if ($failed.Count -eq 0) {
    Write-Host 'gate: все проверки пройдены' -ForegroundColor Green
    exit 0
}
Write-Host ('gate: проваленные шаги (' + $failed.Count + '): ' + ($failed -join '; ')) -ForegroundColor Red
exit 1