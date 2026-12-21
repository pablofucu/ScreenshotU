# Downloads and stages the pinned LunaHook DLLs (LunaHost64, LunaHook64, LunaHook32)
# from the official HIllya51/LunaTranslator release into sidecar/lunahook/dist/win-x64/.
param(
    [string]$OutDir = "sidecar\lunahook\dist\win-x64",
    [string]$Tag = "v12.1.2.9",
    [string]$Asset = "LunaTranslator_x64.zip",
    [string]$ExpectedSha256 = "1d8a2fd8ec0aade868471e0976491d2e97888d38f14d909f0e7628b9442410a3",
    [switch]$Force
)

$ErrorActionPreference = "Stop"
$repoRoot = Split-Path -Parent $PSScriptRoot
$sidecarRoot = Join-Path $repoRoot "sidecar\lunahook"
$target = Join-Path $repoRoot $OutDir
$required = @("LunaHost64.dll", "LunaHook64.dll", "LunaHook32.dll")
$optional = @("LunaTmpFontLoader.dll")

if (-not $Force) {
    $allPresent = $true
    foreach ($f in $required) {
        if (-not (Test-Path (Join-Path $target $f))) {
            $allPresent = $false
            break
        }
    }
    if ($allPresent) {
        Write-Host "OK: LunaHook already staged in $target"
        exit 0
    }
}

$tmpRoot = Join-Path ([System.IO.Path]::GetTempPath()) ("visor-lunahook-" + [Guid]::NewGuid().ToString("N"))
$zipPath = Join-Path $tmpRoot $Asset
$extractDir = Join-Path $tmpRoot "extract"

try {
    New-Item -ItemType Directory -Force -Path $tmpRoot, $extractDir, $target | Out-Null
    $url = "https://github.com/HIllya51/LunaTranslator/releases/download/$Tag/$Asset"
    Write-Host "Downloading $url ..."
    Invoke-WebRequest -Uri $url -OutFile $zipPath -UseBasicParsing

    $actual = (Get-FileHash -Path $zipPath -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($actual -ne $ExpectedSha256.ToLowerInvariant()) {
        throw "SHA-256 mismatch for ${Asset}: expected $ExpectedSha256, got $actual"
    }

    Expand-Archive -Path $zipPath -DestinationPath $extractDir -Force

    $hookDir = Get-ChildItem -Path $extractDir -Directory -Recurse | Where-Object {
        $_.Name -ieq "LunaHook" -and (Test-Path (Join-Path $_.FullName "LunaHost64.dll"))
    } | Select-Object -First 1

    if (-not $hookDir) {
        throw "Could not find files/LunaHook/LunaHost64.dll inside $Asset"
    }

    foreach ($f in $required) {
        $src = Join-Path $hookDir.FullName $f
        if (-not (Test-Path $src)) {
            throw "Required file missing in archive: $src"
        }
        Copy-Item -Force $src (Join-Path $target $f)
    }

    foreach ($f in $optional) {
        $src = Join-Path $hookDir.FullName $f
        if (Test-Path $src) {
            Copy-Item -Force $src (Join-Path $target $f)
        }
    }

    $notice = Join-Path $sidecarRoot "NOTICE"
    if (Test-Path $notice) {
        Copy-Item -Force $notice (Join-Path $target "NOTICE.txt")
    }

    $totalMb = [Math]::Round(((Get-ChildItem -Recurse $target -File | Measure-Object -Property Length -Sum).Sum / 1MB), 2)
    Write-Host "OK: staged LunaHook ($Tag) in $target ($totalMb MB)"
}
finally {
    if (Test-Path $tmpRoot) {
        Remove-Item -Recurse -Force $tmpRoot -ErrorAction SilentlyContinue
    }
}
