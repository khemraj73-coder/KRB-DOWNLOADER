@echo off
if not exist .venv\Scripts\python.exe (
  echo Run install.bat first.
  exit /b 1
)
if "%~1"=="" (
  .venv\Scripts\python.exe -m krb_downloader.gui
) else (
  .venv\Scripts\python.exe -m krb_downloader %*
)
