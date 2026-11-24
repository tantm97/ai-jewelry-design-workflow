@echo off
rem jdw launcher for cmd.exe and PowerShell (Claude Code itself uses bin/jdw through Git Bash).
rem Runs the installed binary for this plugin version, downloading and verifying it first if needed.
setlocal EnableExtensions DisableDelayedExpansion
set "ROOT=%~dp0.."
for %%I in ("%ROOT%") do set "ROOT=%%~fI"
set "JDW_PLUGIN_DIR=%ROOT%"
if defined JDW_BIN if exist "%JDW_BIN%" goto run_bin
if exist "%ROOT%\native\target\release\jdw.exe" (set "EXE=%ROOT%\native\target\release\jdw.exe" & goto run_exe)
set "VER="
for /f "tokens=2 delims=:," %%V in ('findstr /r /c:"\"version\"" "%ROOT%\.claude-plugin\plugin.json"') do if not defined VER set "VER=%%~V"
set "VER=%VER: =%"
set "VER=%VER:"=%"
if defined JDW_HOME (set "HOME_DIR=%JDW_HOME%") else (set "HOME_DIR=%USERPROFILE%\.config\jdw")
set "EXE=%HOME_DIR%\bin\%VER%\jdw.exe"
if exist "%EXE%" goto run_exe
if /i "%~1"=="hook" exit /b 0
echo jdw: installing jdw-%VER%-win32-x64.exe (one time)>&2
powershell -NoProfile -ExecutionPolicy Bypass -Command ^
  "$ErrorActionPreference='Stop';" ^
  "$base='https://github.com/tantm97/ai-jewelry-design-workflow/releases/download/v%VER%';" ^
  "$name='jdw-%VER%-win32-x64.exe'; $dir=Split-Path '%EXE%'; New-Item -ItemType Directory -Force $dir | Out-Null;" ^
  "$tmp=Join-Path $dir ('.dl-'+$PID+'.exe');" ^
  "Invoke-WebRequest -UseBasicParsing \"$base/$name\" -OutFile $tmp;" ^
  "$sums=(Invoke-WebRequest -UseBasicParsing \"$base/SHA256SUMS\").Content;" ^
  "$want=($sums -split \"`n\" | Where-Object { $_ -match (' '+[regex]::Escape($name)+'$') }) -replace ' .*','';" ^
  "$got=(Get-FileHash -Algorithm SHA256 $tmp).Hash.ToLower();" ^
  "if (-not $want -or $want.Trim() -ne $got) { Remove-Item $tmp; throw 'checksum mismatch; nothing was installed' }" ^
  "Move-Item -Force $tmp '%EXE%'"
if errorlevel 1 exit /b 1
:run_exe
"%EXE%" %*
exit /b %ERRORLEVEL%
:run_bin
"%JDW_BIN%" %*
exit /b %ERRORLEVEL%
