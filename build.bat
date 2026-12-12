@echo off
setlocal
if not exist .venv\Scripts\python.exe (
  echo Run install.bat first.
  exit /b 1
)
.venv\Scripts\python.exe -m pip install -e ".[gui,build]"
if errorlevel 1 exit /b 1
.venv\Scripts\python.exe freeze.py build_exe
if errorlevel 1 exit /b 1
echo Build output: build\KRB-DOWNLOADER
