@echo off
rem Builds the oracle and regenerates crates\effects-core\tests\fixtures\oracle_out.json.
rem Needs the C++ Effects plugin sources (ORGB_EFFECTS, default C:\orgb-effects), Qt 6 (QMAKE)
rem and Visual Studio's x64 tools. Builds in %TEMP%\orgb-oracle.
setlocal
if "%ORGB_EFFECTS%"=="" set ORGB_EFFECTS=C:/orgb-effects
if "%QMAKE%"=="" set QMAKE=G:\_TEMP\Qt-aqt\6.8.3\msvc2022_64\bin\qmake.exe
for %%I in ("%QMAKE%") do set QTBIN=%%~dpI
call "C:\Program Files\Microsoft Visual Studio\18\Community\VC\Auxiliary\Build\vcvars64.bat" >nul || exit /b 1
set HERE=%~dp0
set OUT=%TEMP%\orgb-oracle
if not exist "%OUT%" mkdir "%OUT%"
pushd "%OUT%"
"%QMAKE%" CONFIG+=release CONFIG-=debug_and_release ORGB_EFFECTS=%ORGB_EFFECTS% "%HERE%oracle.pro" || exit /b 1
nmake /nologo || exit /b 1
set PATH=%QTBIN%;%PATH%
"%OUT%\oracle.exe" "%HERE%..\..\crates\effects-core\tests\fixtures\oracle_cases.json" > "%HERE%..\..\crates\effects-core\tests\fixtures\oracle_out.json" || exit /b 1
popd
echo oracle_out.json written
