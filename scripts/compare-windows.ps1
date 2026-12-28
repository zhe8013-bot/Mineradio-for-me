# Manual comparison of unmodified released builds. No local profiles or uploads.
$ErrorActionPreference = 'Stop'
if ($env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or $env:RUNNER_OS -ne 'Windows') {
    throw 'Requires an isolated GitHub-hosted Windows runner'
}
$root = 'https://github.com/zhe8013-bot/Mineradio-for-me/releases/download'
$old = 'D:\Mineradio'
$new = Join-Path $env:LOCALAPPDATA 'Programs\Mineradio Rust'
$oldData = Join-Path $env:APPDATA 'Mineradio'
$newData = Join-Path $env:RUNNER_TEMP 'preview-profile'
foreach ($path in $old,$new,$oldData,$newData) {
    if (Test-Path $path) { throw 'Expected a fresh Windows runner' }
}
function Install-Player($version, $hash, $folder, $installArgs) {
    $name = "Mineradio-$version-Setup.exe"
    $file = Join-Path $env:RUNNER_TEMP $name
    Invoke-WebRequest "$root/v$version/$name" -OutFile $file -MaximumRetryCount 2
    if ((Get-FileHash $file).Hash -ne $hash) { throw "Unexpected installer $name" }
    $p = Start-Process $file -ArgumentList $installArgs -PassThru
    if (!$p.WaitForExit(120000) -or $p.ExitCode -ne 0) { throw "Install failed $name" }
    $size = (Get-ChildItem $folder -Recurse -File -Force | Measure-Object Length -Sum).Sum
    Write-Host "SIZE $version download=$((Get-Item $file).Length) installed=$size"
}
Install-Player '2.2.4' '55223b4c4dfebdf1c5640e3f280bdf854060dac0c1848e15c819c8934d905e4e' $old @('/S',"/D=$old")
Install-Player '3.0.0-alpha.10' '0ac4b9533d6ed2eb57c4e33c7dfed594d0fc0685592f4a6c65d3d5ee6e9b821c' $new @('/S')
$env:MINERADIO_DISABLE_SYSTEM_MEMORY_PURGE = '1'
foreach ($path in $oldData,$newData) {
    New-Item -ItemType Directory -Path $path -Force | Out-Null
    Set-Content "$path/desktop-behavior.json" '{"closeBehavior":"exit"}'
}
# Include Chromium and WebView2 descendants. Private bytes are committed
# private memory, not resident RAM. Never emit process names or command lines.
function Get-TreeBytes([int]$rootId) {
    $processes = Get-CimInstance Win32_Process -Property ProcessId,ParentProcessId,PrivatePageCount
    $ids = [Collections.Generic.HashSet[uint32]]::new()
    [void]$ids.Add($rootId)
    do {
        $n = $ids.Count
        foreach ($p in $processes) {
            if ($ids.Contains($p.ParentProcessId)) { [void]$ids.Add($p.ProcessId) }
        }
    } while ($ids.Count -gt $n)
    if ($ids.Count -lt 2) { throw 'Missing child processes' }
    ($processes | Where-Object { $ids.Contains($_.ProcessId) } | Measure-Object PrivatePageCount -Sum).Sum
}
$http = [Net.Http.HttpClient]::new()
$http.Timeout = [TimeSpan]::FromSeconds(2)
function Measure-Player($kind,$round) {
    if ($kind -eq 'Rust') {
        $dir = $new
        $port = 38761
        $version = '3.0.0-alpha.10'
        $env:MINERADIO_USER_DATA_DIR = $newData
    } else {
        $dir = $old
        $port = 3000
        $version = '2.2.4'
        $env:MINERADIO_USER_DATA_DIR = $null
    }
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $app = Start-Process "$dir/Mineradio.exe" -WorkingDirectory $dir -PassThru
    try {
        # Both builds must have a visible player window and a responding
        # local version endpoint. This does not measure first audio or paint.
        do {
            if ($app.HasExited -or $clock.Elapsed.TotalSeconds -gt 30) { throw "Startup failed $kind" }
            $app.Refresh()
            if ($app.MainWindowHandle -ne [IntPtr]::Zero -and $app.MainWindowTitle -like '*Mineradio*') {
                try {
                    $body = $http.GetStringAsync("http://127.0.0.1:$port/api/app/version").GetAwaiter().GetResult()
                    $ms = $clock.ElapsedMilliseconds
                    break
                } catch [Net.Http.HttpRequestException] {}
            }
            Start-Sleep -Milliseconds 20
        } while ($true)
        if (($body | ConvertFrom-Json).version -ne $version) { throw 'Wrong player version' }
        Start-Sleep -Seconds 8
        $bytes = Get-TreeBytes $app.Id
        Write-Host "RESULT $round $kind ready_ms=$ms private_bytes=$bytes"
        if (!$app.CloseMainWindow() -or !$app.WaitForExit(15000)) { throw "Close failed $kind" }
        if ($app.ExitCode -ne 0) { throw "Unexpected exit $kind" }
    } finally {
        if (!$app.HasExited) { $app.Kill($true) }
        $app.Dispose()
    }
    Start-Sleep -Milliseconds 750
}
# Round 0 warms caches and is excluded. Alternate order to reduce bias.
foreach ($round in 0..6) {
    $order = if ($round % 2) { 'Rust','Electron' } else { 'Electron','Rust' }
    foreach ($kind in $order) { Measure-Player $kind $round }
}
$http.Dispose()
