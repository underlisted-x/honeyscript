# HoneyScript (HTML+) v2.2.0 — Windows x64 1-Line Installer
# Usage: irm https://underlisted-x.com/honeyscript/downloads/install.ps1 | iex
$ErrorActionPreference = 'Stop'

$BinUrl = 'https://underlisted-x.com/honeyscript/downloads/honey-windows-x64.exe'
$SumUrl = 'https://underlisted-x.com/honeyscript/downloads/SHA256SUMS.txt'
$InstallDir = Join-Path $env:USERPROFILE '.honey\bin'
$Target = Join-Path $InstallDir 'honey.exe'

Write-Host ''
Write-Host '  HoneyScript (HTML+) v2.2.0 Installer' -ForegroundColor Green
Write-Host "  Don't break the internet or workflows. Extend it." -ForegroundColor DarkGray
Write-Host ''

New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
Write-Host "-> Downloading honey-windows-x64.exe..." -ForegroundColor Cyan
Invoke-WebRequest -Uri $BinUrl -OutFile $Target -UseBasicParsing

try {
    $sums = (Invoke-WebRequest -Uri $SumUrl -UseBasicParsing).Content
    $expected = ($sums -split "`n" | Where-Object { $_ -match 'honey-windows-x64\.exe' } | Select-Object -First 1) -replace '\s+.*$', ''
    if ($expected -and $expected.Length -eq 64) {
        $actual = (Get-FileHash -Path $Target -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($actual -ne $expected.Trim().ToLowerInvariant()) {
            Remove-Item -Force $Target -ErrorAction SilentlyContinue
            throw "SHA-256 checksum mismatch! Expected $expected, got $actual."
        }
        Write-Host "-> Verified SHA-256 checksum." -ForegroundColor Green
    }
} catch {
    Write-Warning "Checksum check skipped: $_"
}

$userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
if (-not $userPath) { $userPath = '' }
$parts = $userPath -split ';' | Where-Object { $_ }
if ($parts -notcontains $InstallDir) {
    [Environment]::SetEnvironmentVariable('Path', (($parts + $InstallDir) -join ';'), 'User')
    $env:Path = "$InstallDir;$env:Path"
    Write-Host "-> Added $InstallDir to your User PATH." -ForegroundColor Green
}

Write-Host ''
& $Target --version
Write-Host "Installed to $Target" -ForegroundColor Green
Write-Host 'Restart your terminal (or run directly) and try: honey check app.hny' -ForegroundColor DarkGray
