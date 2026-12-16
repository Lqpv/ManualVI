@echo off
rem Builds ManualVI.exe with the C# compiler that comes with Windows (.NET Framework 4.x).
setlocal
set CSC=%WINDIR%\Microsoft.NET\Framework64\v4.0.30319\csc.exe
if not exist "%CSC%" set CSC=%WINDIR%\Microsoft.NET\Framework\v4.0.30319\csc.exe
"%CSC%" /nologo /target:winexe /optimize+ /codepage:65001 /out:"%~dp0ManualVI.exe" /win32icon:"%~dp0ManualVI.ico" /resource:"%~dp0shifter.png",shifter.png ^
  /r:System.Windows.Forms.dll /r:System.Drawing.dll /r:System.Web.Extensions.dll ^
  /r:System.IO.Compression.dll /r:System.IO.Compression.FileSystem.dll /r:Microsoft.VisualBasic.dll ^
  "%~dp0ManualVI.cs" "%~dp0StickerEditor.cs" "%~dp0Liveries.cs" "%~dp0LiveryEditor.cs" "%~dp0Theme.cs" "%~dp0..\package\manual6\Gauges.cs" "%~dp0..\package\manual6\Stickers.cs"
