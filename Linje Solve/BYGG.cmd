@echo off
setlocal
call "%~dp0..\BYGG.cmd" -Product "Linje Solve" %*
set "result=%ERRORLEVEL%"
if "%~1"=="" pause
exit /b %result%
