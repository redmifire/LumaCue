@echo off
setlocal
cd /d "%~dp0"
cargo test --release --locked || exit /b 1
cargo build --release --locked || exit /b 1
if not exist dist mkdir dist
copy /y "target\release\LumaCue.exe" "dist\LumaCue.exe" >nul || exit /b 1
echo Built dist\LumaCue.exe
