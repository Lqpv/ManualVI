@echo off
rem Builds ManualVI.exe with the C# compiler that comes with Windows (.NET Framework 4.x).
setlocal
set CSC=%WINDIR%\Microsoft.NET\Framework64\v4.0.30319\csc.exe
if not exist "%CSC%" set CSC=%WINDIR%\Microsoft.NET\Framework\v4.0.30319\csc.exe
rem The typeface (app\fonts: IBM Plex Sans Arabic, SIL Open Font License) goes inside the exe.
rem The 3D view's libraries (WPF), beside the compiler.
for %%I in ("%CSC%") do set NET=%%~dpI
set NET=%NET:~0,-1%
"%CSC%" /nologo /target:winexe /optimize+ /codepage:65001 /out:"%~dp0ManualVI.exe" /win32icon:"%~dp0ManualVI.ico" /resource:"%~dp0shifter.png",shifter.png ^
  /resource:"%~dp0fonts\IBMPlexSansArabic-Regular.ttf",IBMPlexSansArabic-Regular.ttf /resource:"%~dp0fonts\IBMPlexSansArabic-SemiBold.ttf",IBMPlexSansArabic-SemiBold.ttf /resource:"%~dp0fonts\IBMPlexSansArabic-Bold.ttf",IBMPlexSansArabic-Bold.ttf ^
  /r:System.Windows.Forms.dll /r:System.Drawing.dll /r:System.Web.Extensions.dll ^
  /r:System.IO.Compression.dll /r:System.IO.Compression.FileSystem.dll /r:Microsoft.VisualBasic.dll ^
  /r:"%NET%\WPF\PresentationCore.dll" /r:"%NET%\WPF\PresentationFramework.dll" /r:"%NET%\WPF\WindowsBase.dll" /r:"%NET%\WPF\WindowsFormsIntegration.dll" /r:System.Xaml.dll ^
  "%~dp0ManualVI.cs" "%~dp0StickerEditor.cs" "%~dp0Liveries.cs" "%~dp0LiveryEditor.cs" "%~dp0CarModel.cs" "%~dp0Car3D.cs" "%~dp0Ui.cs" "%~dp0Theme.cs" "%~dp0Runners.cs" "%~dp0..\package\manual6\Gauges.cs" "%~dp0..\package\manual6\Stickers.cs"
