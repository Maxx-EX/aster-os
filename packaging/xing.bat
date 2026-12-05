@echo off
rem 星语跨平台统一入口（Windows）
setlocal
set 'DIR=%~dp0'
where python >nul 2>nul
if %errorlevel%==0 (
  python "%DIR%xing.py" %*
  exit /b %errorlevel%
)
where py >nul 2>nul
if %errorlevel%==0 (
  py -3 "%DIR%xing.py" %*
  exit /b %errorlevel%
)
echo 未找到 Python。请先安装 Python 3.9+，安装时勾选 Add Python to PATH。
exit /b 127
