$ErrorActionPreference = "Stop"
$extDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$pkg = Get-Content (Join-Path $extDir "package.json") -Raw | ConvertFrom-Json
$publisher = $pkg.publisher
$name = $pkg.name
$version = $pkg.version
$displayName = $pkg.displayName
$description = $pkg.description

$outVsix = Join-Path $extDir "$name-$version.vsix"
$stage = Join-Path $env:TEMP "honeyscript_vsix_stage"
if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
$extStage = Join-Path $stage "extension"
New-Item -ItemType Directory -Force -Path $extStage | Out-Null

# Copy extension payload files (exclude build scripts and previous .vsix)
$items = @("package.json", "language-configuration.json", "extension.js", "README.md", "syntaxes", "snippets")
foreach ($item in $items) {
  Copy-Item (Join-Path $extDir $item) (Join-Path $extStage $item) -Recurse -Force
}

$contentTypes = @'
<?xml version="1.0" encoding="utf-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension=".json" ContentType="application/json" />
  <Default Extension=".js" ContentType="application/javascript" />
  <Default Extension=".md" ContentType="text/markdown" />
  <Default Extension=".vsixmanifest" ContentType="text/xml" />
</Types>
'@
$utf8NoBom = New-Object System.Text.UTF8Encoding($false)
[System.IO.File]::WriteAllText((Join-Path $stage "[Content_Types].xml"), $contentTypes, $utf8NoBom)

$manifest = @"
<?xml version="1.0" encoding="utf-8"?>
<PackageManifest Version="2.0.0" xmlns="http://schemas.microsoft.com/developer/vsx-schema/2011" xmlns:d="http://schemas.microsoft.com/developer/vsx-schema-design/2011">
  <Metadata>
    <Identity Language="en-US" Id="$name" Version="$version" Publisher="$publisher" />
    <DisplayName>$displayName</DisplayName>
    <Description xml:space="preserve">$description</Description>
    <Categories>Programming Languages,Snippets,Linters</Categories>
    <Tags>honeyscript,html+,hny,htmp,html,css</Tags>
  </Metadata>
  <Installation>
    <InstallationTarget Id="Microsoft.VisualStudio.Code" />
  </Installation>
  <Dependencies />
  <Assets>
    <Asset Type="Microsoft.VisualStudio.Code.Manifest" Path="extension/package.json" Addressable="true" />
    <Asset Type="Microsoft.VisualStudio.Services.Content.Details" Path="extension/README.md" Addressable="true" />
  </Assets>
</PackageManifest>
"@
[System.IO.File]::WriteAllText((Join-Path $stage "extension.vsixmanifest"), $manifest, $utf8NoBom)

if (Test-Path $outVsix) { Remove-Item $outVsix -Force }
Add-Type -AssemblyName System.IO.Compression.FileSystem
[System.IO.Compression.ZipFile]::CreateFromDirectory($stage, $outVsix)
Remove-Item $stage -Recurse -Force

Write-Host "Packaged VSIX -> $outVsix ($((Get-Item $outVsix).Length) bytes)"
