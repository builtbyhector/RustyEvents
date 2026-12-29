[CmdletBinding()]
param(
    [ValidateSet('Probe','Baseline','Manual')] [string] $Mode = 'Probe',
    [ValidateSet('Elevated','StandardIndexed')] [string] $Campaign = 'Elevated',
    [ValidateRange(1,100)] [int] $Repetitions = 10,
    [string] $Executable = "$PSScriptRoot/../../target/release/rustyevents.exe",
    [string] $Output,
    [string] $EvtxPath,
    [UInt16] $EventId,
    [ValidatePattern('^[A-Za-z0-9]+$')] [string] $SearchText
)

$ErrorActionPreference = 'Stop'
Add-Type @'
using System;
using System.ComponentModel;
using System.Runtime.InteropServices;
using System.Security.Principal;
public static class BenchmarkDesktop {
    [DllImport("kernel32.dll", SetLastError=true)]
    static extern IntPtr OpenProcess(int access, bool inherit, int id);
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr handle);
    [DllImport("advapi32.dll", SetLastError=true)]
    static extern bool OpenProcessToken(IntPtr process, int access, out IntPtr token);
    [DllImport("advapi32.dll", SetLastError=true)]
    static extern bool GetTokenInformation(IntPtr token, int type, IntPtr value, int size, out int used);
    [DllImport("user32.dll")] public static extern short GetAsyncKeyState(int key);
    public static string Token(int id) {
        IntPtr process = OpenProcess(0x1000, false, id);
        if (process == IntPtr.Zero) throw new Win32Exception();
        try {
            IntPtr token;
            if (!OpenProcessToken(process, 8, out token)) throw new Win32Exception();
            try {
                int size;
                GetTokenInformation(token, 25, IntPtr.Zero, 0, out size);
                if (size <= 0) throw new Win32Exception();
                IntPtr value = Marshal.AllocHGlobal(size);
                try {
                    if (!GetTokenInformation(token, 25, value, size, out size)) throw new Win32Exception();
                    var integrity = new SecurityIdentifier(Marshal.ReadIntPtr(value));
                    if (!GetTokenInformation(token, 20, value, sizeof(int), out size)) throw new Win32Exception();
                    int elevated = Marshal.ReadInt32(value);
                    if (!GetTokenInformation(token, 18, value, sizeof(int), out size)) throw new Win32Exception();
                    using (var identity = new WindowsIdentity(token))
                        return identity.User.Value + "|" + integrity.Value + "|" + elevated + "|" + Marshal.ReadInt32(value);
                } finally { Marshal.FreeHGlobal(value); }
            } finally { CloseHandle(token); }
        } finally { CloseHandle(process); }
    }
}
'@

$exe = (Resolve-Path -LiteralPath $Executable).Path
$callerToken = [BenchmarkDesktop]::Token($PID)
$caller = $callerToken.Split('|')
$campaignProfile = Join-Path ([IO.Path]::GetTempPath()) ('rustyevents-campaign-' + [Guid]::NewGuid().ToString('N'))
$profilePath = $campaignProfile
$indexed = $Campaign -eq 'StandardIndexed'
$indexReady = $false

if ($Mode -ne 'Baseline') {
    if ($indexed) {
        $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
        try {
            $adminGroup = @($identity.Groups | Where-Object { $_.Value -eq 'S-1-5-32-544' }).Count -gt 0
        } finally { $identity.Dispose() }
        if ($caller[1] -ne 'S-1-16-8192' -or $caller[2] -ne '0' -or $caller[3] -ne '1' -or $adminGroup) {
            throw 'StandardIndexed necesita una cuenta estándar de Windows y una consola sin elevar.'
        }
    } elseif ($caller[1] -ne 'S-1-16-12288' -or $caller[2] -ne '1') {
        throw 'Elevated necesita una consola PowerShell abierta como administrador.'
    }
}

if (!$Output) {
    $fileName = if ($Mode -eq 'Baseline') { 'samples.csv' } elseif ($indexed) { 'standard-indexed.csv' } else { 'elevated.csv' }
    $Output = "$PSScriptRoot/../../target/desktop-benchmark/$fileName"
}
if ($Mode -eq 'Manual') {
    if (!$SearchText) { throw 'Indica con -SearchText una palabra presente en un mensaje del origen acordado.' }
    if (!$indexed) {
        if (!$EvtxPath -or !$PSBoundParameters.ContainsKey('EventId')) {
            throw 'Indica -EvtxPath y -EventId para la campaña elevada.'
        }
        $evtx = Get-Item -LiteralPath $EvtxPath
        if ($evtx.PSIsContainer -or $evtx.Extension -ne '.evtx') { throw 'Selecciona un archivo EVTX local.' }
        $evtxHash = (Get-FileHash -LiteralPath $evtx.FullName -Algorithm SHA256).Hash
    }
    if (Test-Path -LiteralPath $Output) { throw 'El CSV ya existe. Selecciona otro archivo con -Output.' }
}

function Start-Viewer([string] $App) {
    if ($App -eq 'EventViewer') {
        $msc = Join-Path $env:SystemRoot 'System32/eventvwr.msc'
        return Start-Process -FilePath (Join-Path $env:SystemRoot 'System32/mmc.exe') -ArgumentList ('"' + $msc + '"') -PassThru
    }
    $start = [Diagnostics.ProcessStartInfo]::new($exe)
    $start.UseShellExecute = $false
    $start.EnvironmentVariables['LOCALAPPDATA'] = $profilePath
    foreach ($name in @('WINTRACE_DEBUG','WINTRACE_INDEX_MAX_EVENTS','WINTRACE_INDEX_MAX_MB','WINTRACE_INDEX_CACHE_MB')) {
        $start.EnvironmentVariables.Remove($name)
    }
    return [Diagnostics.Process]::Start($start)
}

function Wait-Window($Process) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    do {
        $Process.Refresh()
        if ($Process.HasExited) { throw 'El visor terminó antes de abrir la ventana.' }
        if ($Process.MainWindowHandle -ne [IntPtr]::Zero) { return }
        Start-Sleep -Milliseconds 20
    } while ($clock.Elapsed.TotalSeconds -lt 20)
    throw 'La ventana principal no apareció en 20 s.'
}

function Close-Viewer($Process) {
    if ($null -ne $Process -and !$Process.HasExited) {
        if ($Process.CloseMainWindow()) { $null = $Process.WaitForExit(3000) }
        if (!$Process.HasExited -and $Process.ProcessName -eq 'rustyevents' -and $Mode -eq 'Baseline') {
            # Only our own fresh benchmark process with an isolated profile.
            $Process.Kill()
            $null = $Process.WaitForExit(3000)
        }
        if (!$Process.HasExited) {
            Write-Warning 'Cierra la ventana de prueba. En MMC elige salir sin guardar cambios en la consola si aparece el diálogo.'
            if ($Mode -ne 'Baseline' -and !$Process.WaitForExit(30000)) {
                throw 'No se cerró la ventana de prueba en 30 segundos.'
            }
        }
    }
}

function Sample([int] $Run, [string] $App, [string] $Operation, [string] $Unit, [double] $Value) {
    $number = $Value.ToString('R', [Globalization.CultureInfo]::InvariantCulture)
    [pscustomobject]@{ Run = $Run; App = $App; Operation = $Operation; Unit = $Unit; Value = $number }
}

function Wait-Key([int] $Wanted) {
    while (([BenchmarkDesktop]::GetAsyncKeyState($Wanted) -band 0x8000) -ne 0) { Start-Sleep -Milliseconds 5 }
    $timeout = [Diagnostics.Stopwatch]::StartNew()
    while ($timeout.Elapsed.TotalMinutes -lt 5) {
        if (([BenchmarkDesktop]::GetAsyncKeyState(0x79) -band 0x8000) -ne 0) { throw 'Ensayo descartado.' }
        if (([BenchmarkDesktop]::GetAsyncKeyState($Wanted) -band 0x8000) -ne 0) { return }
        Start-Sleep -Milliseconds 5
    }
    throw 'Sin confirmación del operador en cinco minutos.'
}

function Measure-Action([int] $Run, [string] $App, [string] $Name, [string] $Cue) {
    Write-Host "$App / $Run / $Name. $Cue"
    Write-Host 'F8 justo antes de ejecutar la acción. F9 al observar el resultado. F10 para abortar.'
    Wait-Key 0x77
    $clock = [Diagnostics.Stopwatch]::StartNew()
    Wait-Key 0x78
    Sample $Run $App $Name 'ms' $clock.Elapsed.TotalMilliseconds
}

function Measure-Resources([int] $Run, [string] $App, $Process) {
    $Process.Refresh()
    Sample $Run $App 'working_set' 'bytes' $Process.WorkingSet64
    Sample $Run $App 'private_memory' 'bytes' $Process.PrivateMemorySize64
    $cpu = $Process.TotalProcessorTime.TotalMilliseconds
    $interval = [Diagnostics.Stopwatch]::StartNew()
    Start-Sleep -Seconds 4
    $Process.Refresh()
    $delta = $Process.TotalProcessorTime.TotalMilliseconds - $cpu
    Sample $Run $App 'idle_cpu' 'cpu_ms_per_s' (1000 * $delta / $interval.Elapsed.TotalMilliseconds)
}

if ($Mode -eq 'Probe') {
    foreach ($app in @('RustyEvents','EventViewer')) {
        $process = $null
        try {
            $process = Start-Viewer $app
            Wait-Window $process
            $observed = [BenchmarkDesktop]::Token($process.Id)
            $token = $observed.Split('|')
            [pscustomobject]@{
                App = $app; Integrity = $token[1]; Elevated = [int]$token[2]
                SameUser = $token[0] -eq $caller[0]; MatchesRunner = $observed -eq $callerToken
            }
            if ($observed -ne $callerToken) { throw "Token diferente para $app. Cambia de sesión antes de medir." }
        } finally { Close-Viewer $process }
    }
    return
}

$rows = [Collections.Generic.List[object]]::new()
try {
    for ($run = 1; $run -le $Repetitions; $run++) {
        $round = [Collections.Generic.List[object]]::new()
        if ($Mode -eq 'Manual' -and !$indexed) { $profilePath = Join-Path $campaignProfile "run-$run" }
        $order = if ($Mode -eq 'Baseline') { @('RustyEvents') }
            elseif ($run % 2 -eq 1) { @('RustyEvents','EventViewer') }
            else { @('EventViewer','RustyEvents') }
        foreach ($app in $order) {
            $process = $null
            try {
                if ($Mode -eq 'Manual' -and !$indexed) {
                    Write-Host "$app / $run. F8 para abrir el visor. En Event Viewer abre Registros de Windows > Sistema. F9 al notar la primera fila utilizable."
                    Wait-Key 0x77
                }
                $clock = [Diagnostics.Stopwatch]::StartNew()
                $process = Start-Viewer $app
                Wait-Window $process
                $windowElapsed = $clock.Elapsed.TotalMilliseconds
                if ([BenchmarkDesktop]::Token($process.Id) -ne $callerToken) { throw "Token diferente para $app. Par inválido." }
                if ($Mode -eq 'Manual' -and !$indexed) {
                    Wait-Key 0x78
                    $round.Add((Sample $run $app 'launch_to_row_manual' 'ms' $clock.Elapsed.TotalMilliseconds))
                }
                if ($Mode -eq 'Baseline') {
                    $remaining = 3000 - $clock.Elapsed.TotalMilliseconds
                    if ($remaining -le 0) { throw 'La ventana superó el intervalo de CPU inicial de 3 s.' }
                    Start-Sleep -Milliseconds ([int]$remaining)
                    $process.Refresh()
                    $rows.Add((Sample $run $app 'initial_cpu' 'cpu_ms_per_s' (1000 * $process.TotalProcessorTime.TotalMilliseconds / $clock.Elapsed.TotalMilliseconds)))
                    $rows.Add((Sample $run $app 'main_window_probe' 'ms' $windowElapsed))
                    Start-Sleep -Seconds 8
                    foreach ($row in (Measure-Resources $run $app $process)) { $rows.Add($row) }
                } elseif ($indexed) {
                    if ($app -eq 'RustyEvents' -and !$indexReady) {
                        $rows.Add((Measure-Action $run $app 'index_initial' 'Abre Índices. Habilita solo System y confirma cuando figure listo, con cobertura completa.'))
                        $indexReady = $true
                    }
                    $round.Add((Measure-Action $run $app 'search_live_first' "Abre System, espera a que el índice de RustyEvents esté listo si corresponde, y empieza desde la fila más reciente. Prepara '$SearchText'. F9 al ver la primera coincidencia acordada."))
                } else {
                    $cases = [ordered]@{
                        system_to_application = 'En System sin filtros, cambia a Application y confirma su primera fila.'
                        filter_id = "Vuelve a System antes de medir. Prepara el filtro ID $EventId. Mide desde Aplicar hasta la primera coincidencia."
                        evtx_open = "Quita el filtro. Prepara el diálogo para '$($evtx.FullName)'. Mide desde Abrir hasta la primera fila utilizable."
                        search_evtx_first = "En el EVTX, empieza por la fila más reciente. Prepara '$SearchText' y confirma al ver la primera coincidencia acordada."
                    }
                    foreach ($case in $cases.GetEnumerator()) { $round.Add((Measure-Action $run $app $case.Key $case.Value)) }
                }
            } finally { Close-Viewer $process }
        }
        if ($Mode -eq 'Manual') {
            if (!$indexed -and (Get-FileHash -LiteralPath $evtx.FullName -Algorithm SHA256).Hash -ne $evtxHash) {
                throw 'El archivo EVTX cambió durante la campaña. Se descarta el par actual.'
            }
            if ((Read-Host "Par $run. ¿Ambos visores devolvieron los resultados esperados? [S/N]") -eq 'S') {
                $rows.AddRange($round)
            } else {
                Write-Warning "Par $run descartado."
            }
        }
    }
} finally {
    if ($rows.Count -gt 0) {
        $null = New-Item -ItemType Directory -Force -Path (Split-Path -Parent ([IO.Path]::GetFullPath($Output)))
        $rows | Export-Csv -LiteralPath $Output -NoTypeInformation -Encoding UTF8
    }
}
