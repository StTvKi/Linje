@echo off
setlocal
pushd "%~dp0" || (
    echo Finner ikke byggemappen. Pakk ut hele ZIP-filen og start BYGG.cmd fra mappen Linje.
    if "%~1"=="" pause
    exit /b 1
)
set "ps=%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe"
if not exist "Bygg.ps1" (
    echo Bygg.ps1 mangler. Pakk ut hele ZIP-filen og start BYGG.cmd fra mappen Linje.
    set "result=1"
    goto finish
)

rem A cmd intermediary can pass PowerShell 7 modules to Windows PowerShell.
rem Let powershell.exe find its own modules for both invocations under setlocal.
set "PSModulePath="

rem RemoteSigned checks downloaded scripts before the first line of Bygg.ps1 runs.
"%ps%" -NoLogo -NoProfile -ExecutionPolicy RemoteSigned -Command ^
    "$ErrorActionPreference = 'Stop'; $file = Get-Item -LiteralPath '.\Bygg.ps1';" ^
    "$zone = Get-Content -LiteralPath $file.FullName -Stream Zone.Identifier -ErrorAction SilentlyContinue;" ^
    "if ($zone -match '^ZoneId=3$' -and (Get-ExecutionPolicy) -eq 'RemoteSigned' -and (Get-AuthenticodeSignature -LiteralPath $file.FullName).Status -eq 'NotSigned') {" ^
    "  Write-Host 'Windows har merket dette usignerte byggeskriptet som lastet ned fra Internett:' $file.FullName;" ^
    "  Write-Host 'Fortsett bare hvis du har kontrollert skriptet og vet at kildekoden er trygg.';" ^
    "  if ((Read-Host 'Fjern blokkeringen av denne filen og start byggingen? [j/N]') -ne 'j') { Write-Host 'Avbrutt.'; exit 2 };" ^
    "  Unblock-File -LiteralPath $file.FullName" ^
    "}"
set "result=%ERRORLEVEL%"
if not "%result%"=="0" goto finish
"%ps%" -NoLogo -NoProfile -ExecutionPolicy RemoteSigned -File ".\Bygg.ps1" %*
set "result=%ERRORLEVEL%"

:finish
popd
if not "%result%"=="0" echo Byggingen stoppet med feilkode %result%. Se meldingen ovenfor og BUILD.md.
if "%~1"=="" pause
exit /b %result%
