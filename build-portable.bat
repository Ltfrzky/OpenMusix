@echo off
setlocal
REM One-click build of a portable OpenMusix .exe (no installer).
REM Output: release\OpenMusix-<version>-portable.exe
REM Needs: Node.js, Rust (rustup), and the Visual Studio C++ Build Tools.
REM The target PC needs the WebView2 runtime (preinstalled on Windows 10/11).

cd /d "%~dp0"

where npm >nul 2>&1 || (echo [ERROR] npm not found. Install Node.js first. & goto :fail)
where cargo >nul 2>&1 || (echo [ERROR] cargo not found. Install Rust from https://rustup.rs first. & goto :fail)

if not exist node_modules (
    echo === Installing npm dependencies ===
    call npm install || goto :fail
)

echo === Building OpenMusix (release, no installer) ===
call npm run tauri build -- --no-bundle || goto :fail

for /f "usebackq delims=" %%v in (`node -p "require('./src-tauri/tauri.conf.json').version"`) do set "VERSION=%%v"

if not exist release mkdir release
set "OUT=release\OpenMusix-%VERSION%-portable.exe"
copy /y "src-tauri\target\release\openmusix.exe" "%OUT%" >nul || goto :fail

echo.
echo === Done: %CD%\%OUT% ===
explorer /select,"%CD%\%OUT%"
pause
exit /b 0

:fail
echo.
echo === Build failed ===
pause
exit /b 1
