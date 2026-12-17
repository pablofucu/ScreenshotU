# Builds the self-contained Windows x64 VisorNexusEngine sidecar (.NET 10, no WPF).
param(
    [ValidateSet("Debug", "Release")]
    [string]$Configuration = "Release",
    [string]$OutDir = "sidecar\visor-nexus\dist\win-x64"
)

$ErrorActionPreference = "Stop"
$repoRoot = Split-Path -Parent $PSScriptRoot
$csproj = Join-Path $repoRoot "sidecar\visor-nexus\VisorNexusEngine\VisorNexusEngine.csproj"
$target = Join-Path $repoRoot $OutDir

Write-Host "Publishing VisorNexusEngine ($Configuration, win-x64, self-contained) -> $target"
dotnet publish $csproj `
    -c $Configuration `
    -r win-x64 `
    --self-contained true `
    -p:PublishSingleFile=false `
    -p:DebugType=none `
    -p:DebugSymbols=false `
    -o $target

if ($LASTEXITCODE -ne 0) {
    throw "dotnet publish failed with exit code $LASTEXITCODE"
}

$exe = Join-Path $target "VisorNexusEngine.exe"
$totalMb = [Math]::Round(((Get-ChildItem -Recurse $target -File | Measure-Object -Property Length -Sum).Sum / 1MB), 1)
Write-Host "OK: $exe (total folder: $totalMb MB)"
