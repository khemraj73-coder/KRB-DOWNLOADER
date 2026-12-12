@echo off
setlocal
py -3 -m venv .venv
if errorlevel 1 exit /b 1
.venv\Scripts\python.exe -c "import sys; raise SystemExit(0 if sys.version_info >= (3, 12) else 1)"
if errorlevel 1 (
  echo Python 3.12 or newer is required. Install a supported Python version and retry.
  exit /b 1
)
.venv\Scripts\python.exe -m pip install --upgrade pip
if errorlevel 1 exit /b 1
.venv\Scripts\python.exe -m pip install -e ".[dev,gui]"
if errorlevel 1 exit /b 1
echo Installation complete. Run run.bat to open the desktop app.
