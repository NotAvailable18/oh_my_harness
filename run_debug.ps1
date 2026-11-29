# run_debug.ps1 — отладочное окно Tauri с acrylic-блюром (запасной путь).
# Обычный путь: `npm run tauri dev` в корне репозитория (хук сам поднимает vite на 5173).
# Запускать в ordinary терминале (не внутри песочницы DSH): песочница запрещает
# создавать нативное окно, moh-shell падает с «Отказано в доступе (os error 5)».
#
#   powershell -ExecutionPolicy Bypass -File .\run_debug.ps1
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $MyInvocation.MyCommand.Path

Write-Host "1/3 сборка оболочки" 
Push-Location "$root\src-tauri"
cargo build -p moh-shell
Pop-Location

Write-Host "2/3 dev-сервер UI (127.0.0.1:5173)"
$dev = Start-Process -FilePath "node" `
  -ArgumentList "node_modules/vite/bin/vite.js", "--port", "5173", "--strictPort", "--host", "127.0.0.1" `
  -WorkingDirectory "$root\ui" -PassThru -WindowStyle Hidden
Start-Sleep -Seconds 2

Write-Host "3/3 окно Moh (transparent + acrylic)"
try {
  & "$root\target\debug\moh-shell.exe"
} finally {
  Stop-Process -Id $dev.Id -ErrorAction SilentlyContinue
}
