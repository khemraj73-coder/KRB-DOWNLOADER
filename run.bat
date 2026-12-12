@echo off
if exist .venv\Scripts\python.exe (
  .venv\Scripts\python.exe -m krb_downloader %*
) else (
  py -3 -m krb_downloader %*
)
