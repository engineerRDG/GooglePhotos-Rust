@echo off
setlocal
cd /d "%~dp0"
where cargo >nul 2>&1
if errorlevel 1 (
  echo Rust/Cargo nao encontrado. Instale em https://rustup.rs/ e reabra este arquivo.
  goto fail
)
cargo test
if errorlevel 1 goto fail
cargo build --release
if errorlevel 1 goto fail
if not exist dist mkdir dist
copy /Y "target\release\google-photos-native.exe" "dist\GooglePhotosNative.exe" >nul
if errorlevel 1 goto fail
echo Compilacao concluida: dist\GooglePhotosNative.exe
pause
exit /b 0
:fail
echo Compilacao nao concluida. Confira a mensagem acima.
pause
exit /b 1
