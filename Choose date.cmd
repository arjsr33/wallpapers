@echo off
if exist "%~dp0publish\BingWallpaperDownloader.exe" (
    "%~dp0publish\BingWallpaperDownloader.exe" --pick-date
) else (
    dotnet run --project "%~dp0BingWallpaperDownloader" -- --pick-date
)
set "result=%errorlevel%"
pause
exit /b %result%
