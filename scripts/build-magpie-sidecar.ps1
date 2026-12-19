# Builds the Windows x64 VisorMagpie sidecar (Magpie.Core headless host + full effects/).
param(
    [ValidateSet("Debug", "Release")]
    [string]$Configuration = "Release",
    [string]$OutDir = "sidecar\visor-magpie\dist\win-x64",
    [switch]$SkipUpstreamFetch
)

$ErrorActionPreference = "Stop"
$repoRoot = Split-Path -Parent $PSScriptRoot
$sidecarRoot = Join-Path $repoRoot "sidecar\visor-magpie"
$upstreamMeta = Get-Content (Join-Path $sidecarRoot "upstream.json") -Raw | ConvertFrom-Json
$upstream = Join-Path $sidecarRoot "upstream"
$target = Join-Path $repoRoot $OutDir

# 1. Fetch/verify pinned upstream Blinue/Magpie commit.
if (-not $SkipUpstreamFetch) {
    $needsClone = -not (Test-Path (Join-Path $upstream ".git"))
    if (-not $needsClone) {
        $head = (git -C $upstream rev-parse HEAD 2>$null).Trim()
        if ($head -ne $upstreamMeta.commit) {
            Write-Host "Updating Magpie upstream to $($upstreamMeta.tag) ($($upstreamMeta.commit))..."
            $env:GIT_TERMINAL_PROMPT = "0"
            git -C $upstream fetch --depth 1 origin $upstreamMeta.tag
            git -C $upstream checkout --force $upstreamMeta.commit
        }
    } else {
        Write-Host "Cloning Magpie $($upstreamMeta.tag) ($($upstreamMeta.commit))..."
        $env:GIT_TERMINAL_PROMPT = "0"
        git clone --depth 1 --branch $upstreamMeta.tag --quiet $upstreamMeta.repo $upstream
    }
    $actual = (git -C $upstream rev-parse HEAD).Trim()
    if ($actual -ne $upstreamMeta.commit) {
        throw "Magpie upstream commit mismatch: expected $($upstreamMeta.commit), got $actual"
    }
}

# 1b. Apply tracked headless patches idempotently.
$patchesDir = Join-Path $sidecarRoot "patches"
if (Test-Path $patchesDir) {
    Get-ChildItem $patchesDir -Filter "*.patch" | Sort-Object Name | ForEach-Object {
        $p = $_.FullName
        $prevPref = $ErrorActionPreference
        $ErrorActionPreference = "Continue"
        $null = cmd /c "git -C `"$upstream`" apply --reverse --check `"$p`" 2>nul"
        $alreadyApplied = ($LASTEXITCODE -eq 0)
        $ErrorActionPreference = $prevPref
        if (-not $alreadyApplied) {
            Write-Host "Applying patch $($_.Name)..."
            & git -C $upstream apply --check $p
            if ($LASTEXITCODE -ne 0) {
                throw "Patch $($_.Name) does not apply cleanly"
            }
            & git -C $upstream apply $p
            if ($LASTEXITCODE -ne 0) {
                throw "Failed applying patch $($_.Name)"
            }
        }
    }
}

# 2. Locate MSBuild via vswhere.
$vswhere = Join-Path ${env:ProgramFiles(x86)} "Microsoft Visual Studio\Installer\vswhere.exe"
if (-not (Test-Path $vswhere)) {
    throw "vswhere.exe not found at $vswhere"
}
$msbuild = (& $vswhere -latest -products * -requires Microsoft.Component.MSBuild -find "MSBuild\**\Bin\MSBuild.exe" | Select-Object -First 1)
if (-not $msbuild -or -not (Test-Path $msbuild)) {
    throw "MSBuild.exe not found"
}

# 3. Restore NuGet packages (CppWinRT + WIL) if missing.
$packagesDir = Join-Path $upstream "packages"
if (-not (Test-Path $packagesDir)) {
    Write-Host "Restoring NuGet packages for Magpie..."
    & $msbuild (Join-Path $upstream "Magpie.slnx") -t:Restore -p:RestorePackagesConfig=true | Out-Host
    if ($LASTEXITCODE -ne 0) {
        throw "NuGet restore failed with exit code $LASTEXITCODE"
    }
}

# 4. Install Conan dependencies (without kuba-zip, unused by Magpie.Core).
$conanOut = Join-Path $upstream "obj\x64\$Configuration\_ConanDeps\Magpie"
$conanProps = Join-Path $conanOut "conandeps.props"
if (-not (Test-Path $conanProps)) {
    Write-Host "Installing Conan dependencies ($Configuration, x64)..."
    $cxxFlags = if ($Configuration -eq "Release") { "['/GR-','/GL']" } else { "['/GR-']" }
    & conan install (Join-Path $sidecarRoot "conanfile.txt") `
        "-pr:h=$(Join-Path $upstream 'src\_ConanDeps\host-msvc.profile')" `
        "-pr:b=$(Join-Path $upstream 'src\_ConanDeps\build.profile')" `
        --output-folder $conanOut `
        -s "build_type=$Configuration" -s:h arch=x86_64 -s:b arch=x86_64 `
        -c "tools.build:cxxflags=$cxxFlags" `
        -c "tools.build:cflags=$cxxFlags" `
        --build=missing
    if ($LASTEXITCODE -ne 0) {
        throw "Conan install failed with exit code $LASTEXITCODE"
    }
}

# 5. Build VisorMagpie (+ Magpie.Core dependency).
$vcxproj = Join-Path $sidecarRoot "VisorMagpie\VisorMagpie.vcxproj"
Write-Host "Building VisorMagpie ($Configuration|x64)..."
& $msbuild $vcxproj -m "-p:Configuration=$Configuration;Platform=x64;DisablePDB=true;SolutionDir=$upstream\"
if ($LASTEXITCODE -ne 0) {
    throw "MSBuild failed with exit code $LASTEXITCODE"
}

# 6. Stage VisorMagpie.exe, NOTICE and full effects/ folder into dist.
$binExe = Join-Path $upstream "bin\x64\$Configuration\VisorMagpie.exe"
if (-not (Test-Path $binExe)) {
    throw "Built binary not found: $binExe"
}

New-Item -ItemType Directory -Force $target | Out-Null
Get-ChildItem $target -Filter "*.pdb" -File -ErrorAction SilentlyContinue | Remove-Item -Force
Copy-Item -Force $binExe (Join-Path $target "VisorMagpie.exe")
Copy-Item -Force (Join-Path $sidecarRoot "NOTICE") (Join-Path $target "NOTICE.txt")

$srcEffects = Join-Path $upstream "src\Effects"
$dstEffects = Join-Path $target "effects"
if (Test-Path $dstEffects) {
    Remove-Item -Recurse -Force $dstEffects
}
New-Item -ItemType Directory -Force $dstEffects | Out-Null
Get-ChildItem $srcEffects -Recurse -File | Where-Object {
    $_.Extension -notin @(".vcxproj", ".filters")
} | ForEach-Object {
    $rel = $_.FullName.Substring($srcEffects.Length).TrimStart('\')
    $dest = Join-Path $dstEffects $rel
    $parent = Split-Path -Parent $dest
    if (-not (Test-Path $parent)) {
        New-Item -ItemType Directory -Force $parent | Out-Null
    }
    Copy-Item -Force $_.FullName $dest
}

$totalMb = [Math]::Round(((Get-ChildItem -Recurse $target -File | Measure-Object -Property Length -Sum).Sum / 1MB), 2)
Write-Host "OK: $(Join-Path $target 'VisorMagpie.exe') (total folder: $totalMb MB)"
