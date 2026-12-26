@echo off
setlocal
cd /d "%~dp0"
if not exist ".venv\Scripts\python.exe" py -3.14 -m venv .venv
if errorlevel 1 exit /b 1
set "PATH=%CD%\.venv\Scripts;%PATH%"
python -m pip install -r requirements-dev.txt || exit /b 1
python build_panel.py || exit /b 1
python notices.py || exit /b 1
python -m PyInstaller --noconfirm lumacue.spec || exit /b 1
python tests/tools/check_packaged.py || exit /b 1

