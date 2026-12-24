@echo off
setlocal
if not exist .venv\Scripts\python.exe (
  echo Run install.bat first.
  exit /b 1
)
.venv\Scripts\python.exe -m pip install --upgrade pip
if errorlevel 1 exit /b 1
.venv\Scripts\python.exe -m pip install -e ".[gui,build]"
if errorlevel 1 exit /b 1
.venv\Scripts\python.exe -m pip check
if errorlevel 1 exit /b 1
.venv\Scripts\python.exe scripts\check_licenses.py
if errorlevel 1 exit /b 1
.venv\Scripts\python.exe scripts\check_docs.py
if errorlevel 1 exit /b 1
.venv\Scripts\python.exe freeze.py build_exe
if errorlevel 1 exit /b 1
for /f "delims=" %%V in ('".venv\Scripts\python.exe" -c "from krb_downloader._meta import __version__; print(__version__)"') do set KRB_APP_VERSION=%%V
if exist "C:\Program Files (x86)\Inno Setup 6\ISCC.exe" (
  "C:\Program Files (x86)\Inno Setup 6\ISCC.exe" installer\krb_downloader.iss
  if errorlevel 1 exit /b 1
  echo Installer output: Output\KRB-DOWNLOADER-Setup.exe
) else (
  echo Inno Setup 6 was not found. The executable is built; install Inno Setup 6 to compile the installer.
)
echo Build output: build\KRB-DOWNLOADER
