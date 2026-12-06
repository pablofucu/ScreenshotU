<#
Mide lo que cuesta la app durante una partida (plan docs/planes/juego-primero.md, AES-2).

Cada 2 s apunta CPU, memoria privada y VRAM dedicada de:
  - la app: visor-capturas.exe y todos sus hijos (los msedgewebview2 de sus ventanas),
  - el juego (por nombre de ejecutable),
  - el sistema: RAM disponible y VRAM ocupada en la grafica principal.
A la vez, PresentMon graba los tiempos de fotograma del juego.

Uso (el juego ya abierto y en el punto de prueba):
  .\scripts\medir-partida.ps1 -Juego eden.exe -Escenario hoy
  .\scripts\medir-partida.ps1 -Juego eden.exe -Escenario cerrada -Segundos 120
Comparar tandas ya hechas:
  .\scripts\medir-partida.ps1 -Comparar

Escenarios habituales: cerrada (app cerrada), hoy (app como esta), cambios (app con los arreglos).
Los resultados van a %LOCALAPPDATA%\VisorMedidas\<fecha>-<juego>-<escenario>\.
#>
param(
    [string]$Juego,
    [string]$Escenario = 'hoy',
    [int]$Segundos = 300,
    [int]$Cada = 2,
    [string]$App = 'visor-capturas.exe',
    [string]$PresentMon = "$env:LOCALAPPDATA\Programs\PresentMon\PresentMon-2.6.1-x64.exe",
    [switch]$Comparar
)

$ErrorActionPreference = 'Stop'
$raiz = Join-Path $env:LOCALAPPDATA 'VisorMedidas'
$inv = [Globalization.CultureInfo]::InvariantCulture

function Get-Percentil([double[]]$v, [double]$p) {
    if (-not $v -or $v.Count -eq 0) { return [double]::NaN }
    $s = $v | Sort-Object
    $i = [math]::Min($s.Count - 1, [math]::Max(0, [math]::Ceiling($p / 100 * $s.Count) - 1))
    return [double]$s[$i]
}

function Format-Num($x, [int]$dec = 1) {
    if ($null -eq $x -or [double]::IsNaN([double]$x)) { return '-' }
    return ([double]$x).ToString("F$dec", $inv)
}

function Get-Resumen([string]$dir) {
    $m = @(Import-Csv (Join-Path $dir 'muestras.csv'))
    $r = [ordered]@{ Tanda = Split-Path $dir -Leaf }
    $num = { param($rows, $col) @($rows | ForEach-Object { [double]::Parse($_.$col, $inv) }) }
    $appCpu = & $num $m 'app_cpu'; $appMem = & $num $m 'app_priv_mb'; $appVram = & $num $m 'app_vram_mb'
    $r.'App CPU % media' = Format-Num (($appCpu | Measure-Object -Average).Average) 2
    $r.'App CPU % p95'   = Format-Num (Get-Percentil $appCpu 95) 2
    $r.'App RAM MB media' = Format-Num (($appMem | Measure-Object -Average).Average) 0
    $r.'App VRAM MB media' = Format-Num (($appVram | Measure-Object -Average).Average) 0
    $r.'App procesos' = ($m | ForEach-Object { [int]$_.app_procs } | Measure-Object -Maximum).Maximum
    $r.'Juego CPU % media' = Format-Num ((& $num $m 'juego_cpu' | Measure-Object -Average).Average) 1
    $r.'Juego VRAM MB max' = Format-Num ((& $num $m 'juego_vram_mb' | Measure-Object -Maximum).Maximum) 0
    $r.'RAM libre MB min' = Format-Num ((& $num $m 'ram_libre_mb' | Measure-Object -Minimum).Minimum) 0
    $r.'VRAM grafica MB max' = Format-Num ((& $num $m 'vram_grafica_mb' | Measure-Object -Maximum).Maximum) 0

    $pm = Join-Path $dir 'fotogramas.csv'
    if (Test-Path $pm) {
        $f = @(Import-Csv $pm)
        # Fotogramas que llegan a pantalla; si no hay dato de pantalla, entre presentaciones.
        $col = if ($f.Count -and $f[0].PSObject.Properties.Name -contains 'MsBetweenDisplayChange') { 'MsBetweenDisplayChange' } else { 'MsBetweenPresents' }
        $ms = @($f | Where-Object { $_.$col -and $_.$col -ne 'NA' } | ForEach-Object { [double]::Parse($_.$col, $inv) } | Where-Object { $_ -gt 0 })
        if ($ms.Count -gt 10) {
            $media = ($ms | Measure-Object -Average).Average
            $r.'FPS medio' = Format-Num (1000 / $media) 1
            $r.'1 % bajos FPS' = Format-Num (1000 / (Get-Percentil $ms 99)) 1
            $r.'0,1 % bajos FPS' = Format-Num (1000 / (Get-Percentil $ms 99.9)) 1
            $r.'Fotograma p99 ms' = Format-Num (Get-Percentil $ms 99) 2
            $r.'Tirones > 50 ms' = @($ms | Where-Object { $_ -gt 50 }).Count
        }
    }
    return [pscustomobject]$r
}

if ($Comparar) {
    if (-not (Test-Path $raiz)) { Write-Host "No hay medidas en $raiz"; exit 1 }
    $dirs = Get-ChildItem $raiz -Directory | Where-Object { Test-Path (Join-Path $_.FullName 'muestras.csv') } | Sort-Object Name
    $dirs | ForEach-Object { Get-Resumen $_.FullName } | Format-List
    exit 0
}

if (-not $Juego) { throw 'Falta -Juego (nombre del ejecutable, por ejemplo eden.exe).' }
$juegoNombre = [IO.Path]::GetFileNameWithoutExtension($Juego)
if (-not (Get-Process -Name $juegoNombre -ErrorAction SilentlyContinue)) { throw "El juego $Juego no esta abierto." }
if (-not (Test-Path $PresentMon)) { throw "No encuentro PresentMon en $PresentMon" }

$sal = Join-Path $raiz ('{0}-{1}-{2}' -f (Get-Date -Format 'yyyyMMdd-HHmm'), $juegoNombre, $Escenario)
New-Item -ItemType Directory -Force $sal | Out-Null
# El propio medidor no debe competir con el juego.
(Get-Process -Id $PID).PriorityClass = 'BelowNormal'

# Grafica principal: la que mas VRAM dedicada tiene ocupada (la otra es la pantalla virtual del streaming).
$luid = ((Get-Counter '\GPU Adapter Memory(*)\Dedicated Usage').CounterSamples |
    Sort-Object CookedValue -Descending | Select-Object -First 1).InstanceName -replace '_phys_\d+$', ''

$pmArgs = @('--process_name', $Juego, '--timed', $Segundos, '--terminate_after_timed', '--no_console_stats',
    '--stop_existing_session', '--session_name', 'VisorMedida', '--output_file', (Join-Path $sal 'fotogramas.csv'))
$pm = Start-Process -FilePath $PresentMon -ArgumentList $pmArgs -WindowStyle Hidden -PassThru `
    -RedirectStandardError (Join-Path $sal 'presentmon.log')

$nucleos = [Environment]::ProcessorCount
Add-Type -AssemblyName Microsoft.VisualBasic
$equipo = New-Object Microsoft.VisualBasic.Devices.ComputerInfo
$csv = Join-Path $sal 'muestras.csv'
't,app_procs,app_cpu,app_priv_mb,app_vram_mb,juego_cpu,juego_priv_mb,juego_vram_mb,ram_libre_mb,vram_grafica_mb' |
    Set-Content -Encoding ascii $csv

function Get-ArbolApp {
    # La app (visor-capturas.exe) y todos sus descendientes (hijos de hijos incluidos).
    $todos = @(Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId, Name)
    $ids = [Collections.Generic.HashSet[int]]::new()
    $todos | Where-Object { $_.Name -eq $App } | ForEach-Object { [void]$ids.Add([int]$_.ProcessId) }
    do {
        $antes = $ids.Count
        $todos | Where-Object { $ids.Contains([int]$_.ParentProcessId) } | ForEach-Object { [void]$ids.Add([int]$_.ProcessId) }
    } while ($ids.Count -ne $antes)
    return , $ids
}

$cpuAntes = @{}
$t0 = Get-Date
$arbol = Get-ArbolApp
$ultimoArbol = Get-Date
Write-Host "Midiendo $Juego ($Escenario) durante $Segundos s en $sal"

while (((Get-Date) - $t0).TotalSeconds -lt $Segundos) {
    $vuelta = Get-Date
    if (((Get-Date) - $ultimoArbol).TotalSeconds -ge 10) { $arbol = Get-ArbolApp; $ultimoArbol = Get-Date }

    $procs = @(Get-Process -ErrorAction SilentlyContinue | Where-Object { $arbol.Contains($_.Id) -or $_.ProcessName -eq $juegoNombre })
    $vram = @{}
    foreach ($s in (Get-Counter '\GPU Process Memory(*)\Dedicated Usage' -ErrorAction SilentlyContinue).CounterSamples) {
        if ($s.InstanceName -like "*$luid*") {
            $id = [int](($s.InstanceName -split '_')[1])
            $vram[$id] = $vram[$id] + $s.CookedValue
        }
    }
    # Los contadores de memoria van traducidos segun el idioma de Windows; los de la GPU no.
    $ramLibre = $equipo.AvailablePhysicalMemory / 1MB
    $vramGrafica = (Get-Counter "\GPU Adapter Memory($($luid)_phys_0)\Dedicated Usage" -ErrorAction SilentlyContinue).CounterSamples[0].CookedValue / 1MB

    $acc = @{ app = @(0.0, 0.0, 0.0, 0); juego = @(0.0, 0.0, 0.0, 0) }
    foreach ($p in $procs) {
        $k = if ($p.ProcessName -eq $juegoNombre -and -not $arbol.Contains($p.Id)) { 'juego' } else { 'app' }
        $cpu = $p.TotalProcessorTime.TotalSeconds
        $d = if ($cpuAntes.ContainsKey($p.Id)) { $cpu - $cpuAntes[$p.Id] } else { 0 }
        $cpuAntes[$p.Id] = $cpu
        $acc[$k][0] += $d
        $acc[$k][1] += $p.PrivateMemorySize64 / 1MB
        $acc[$k][2] += [double]$vram[$p.Id] / 1MB
        $acc[$k][3] += 1
    }
    $pct = { param($seg) 100 * $seg / ($Cada * $nucleos) }
    $fila = @(
        [math]::Round(((Get-Date) - $t0).TotalSeconds, 1),
        $acc.app[3], (& $pct $acc.app[0]), $acc.app[1], $acc.app[2],
        (& $pct $acc.juego[0]), $acc.juego[1], $acc.juego[2],
        $ramLibre, $vramGrafica
    ) | ForEach-Object { ([double]$_).ToString('F2', $inv) }
    # La primera vuelta no tiene CPU anterior con que comparar: no se apunta.
    if (((Get-Date) - $t0).TotalSeconds -ge $Cada) { ($fila -join ',') | Add-Content -Encoding ascii $csv }

    $resto = $Cada - ((Get-Date) - $vuelta).TotalSeconds
    if ($resto -gt 0) { Start-Sleep -Milliseconds ([int]($resto * 1000)) }
}

if (-not $pm.HasExited) { $pm.WaitForExit(15000) | Out-Null }
$r = Get-Resumen $sal
$r | Format-List | Out-String | Set-Content -Encoding utf8 (Join-Path $sal 'resumen.txt')
$r | Format-List
