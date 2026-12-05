@echo off
rem Builds the audio oracle and regenerates crates\effects-core\tests\fixtures\audio_out.json.
rem Needs the C++ Effects plugin sources (ORGB_EFFECTS, default C:\orgb-effects) and Visual
rem Studio's x64 tools. Compiled with the flags qmake uses for the plugin's release build.
setlocal
if "%ORGB_EFFECTS%"=="" set ORGB_EFFECTS=C:\orgb-effects
call "C:\Program Files\Microsoft Visual Studio\18\Community\VC\Auxiliary\Build\vcvars64.bat" >nul || exit /b 1
set HERE=%~dp0
set FIX=%HERE%..\..\crates\effects-core\tests\fixtures
set OUT=%TEMP%\orgb-audio-oracle
if not exist "%OUT%" mkdir "%OUT%"
pushd "%OUT%"
cl /nologo /O2 /MD /EHsc /std:c++17 /utf-8 /DNOMINMAX /D_CRT_SECURE_NO_WARNINGS ^
   /I "%ORGB_EFFECTS%" /I "%ORGB_EFFECTS%\Audio" /I "%ORGB_EFFECTS%\Dependencies\chuck_fft" ^
   /I "%ORGB_EFFECTS%\OpenRGB\dependencies\json" ^
   "%HERE%audio_oracle.cpp" "%ORGB_EFFECTS%\Audio\AudioSignalProcessor.cpp" ^
   "%ORGB_EFFECTS%\Dependencies\chuck_fft\chuck_fft.c" /Fe:audio_oracle.exe || exit /b 1
"%OUT%\audio_oracle.exe" "%FIX%\audio_cases.json" > "%FIX%\audio_out.json" || exit /b 1
popd
echo audio_out.json written
