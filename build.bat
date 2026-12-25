@echo off
setlocal
cd /d "%~dp0"
echo === Building DeskTask.exe ===
where cargo >nul 2>&1
if errorlevel 1 (
  echo Rust is not installed. Get it from https://rustup.rs
  pause & exit /b 1
)
taskkill /f /im DeskTask.exe >nul 2>&1
cargo build --release --locked
if errorlevel 1 ( echo Build failed. & pause & exit /b 1 )
if not exist dist mkdir dist
copy /y target\release\DeskTask.exe dist\DeskTask.exe >nul
echo.
echo Done. Your app is: dist\DeskTask.exe
pause
