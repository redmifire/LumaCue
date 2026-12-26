@echo off
cd /d "%~dp0"
if not exist build\edge\Tray.exe .venv\Scripts\python.exe build_panel.py || exit /b 1
start "" ".venv\Scripts\pythonw.exe" lumacue.pyw
