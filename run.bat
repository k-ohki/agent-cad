@echo off
rem AgentCAD をブラウザで開く（初めてのときと、コードを変えたときはビルドする）。例: run.bat --demo
cd /d "%~dp0"
cargo run --release -- %*
