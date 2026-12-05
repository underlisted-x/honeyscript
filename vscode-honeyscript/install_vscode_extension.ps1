$ErrorActionPreference = "Stop"
$src = Split-Path -Parent $MyInvocation.MyCommand.Path
$dest = Join-Path $env:USERPROFILE ".vscode\extensions\underlistedx.honeyscript-2.0.0"

if (Test-Path $dest) {
  Remove-Item $dest -Recurse -Force
}
Copy-Item $src $dest -Recurse -Force
Write-Host "Installed HoneyScript (HTSL v2) VS Code extension -> $dest"
Write-Host "Reload VS Code (Ctrl+Shift+P -> Developer: Reload Window) to activate."
