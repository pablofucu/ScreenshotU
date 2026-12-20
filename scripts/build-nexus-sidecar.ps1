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

$cargoToml = Join-Path $repoRoot "src-tauri\Cargo.toml"
$cargoProfile = if ($Configuration -eq "Release") { "release" } else { "debug" }
$cargoArgs = @("build", "--manifest-path", $cargoToml, "-p", "visor-haptics")
if ($Configuration -eq "Release") {
    $cargoArgs += "--release"
}
Write-Host "Building visor_haptics.dll ($cargoProfile)..."
cargo @cargoArgs
if ($LASTEXITCODE -ne 0) {
    throw "cargo build -p visor-haptics failed with exit code $LASTEXITCODE"
}
$hapticsDll = Join-Path $repoRoot "src-tauri\target\$cargoProfile\visor_haptics.dll"
if (-not (Test-Path $hapticsDll)) {
    throw "visor_haptics.dll not found at $hapticsDll"
}
Copy-Item -Force $hapticsDll (Join-Path $target "visor_haptics.dll")

$exe = Join-Path $target "VisorNexusEngine.exe"
$totalMb = [Math]::Round(((Get-ChildItem -Recurse $target -File | Measure-Object -Property Length -Sum).Sum / 1MB), 1)
Write-Host "OK: $exe (total folder: $totalMb MB)"
