@echo off
rem 用法: snap.cmd <输出PNG路径>
powershell -NoProfile -ExecutionPolicy Bypass -File "C:\Users\46712\WorkBuddy\lanMate\tools\snap.ps1" -ProcName lanmate-app -OutPath "%~1"
