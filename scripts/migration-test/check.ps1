$ErrorActionPreference = 'Stop'
if ($env:RUNNER_ENVIRONMENT -ne 'github-hosted') { throw 'Requires isolated runner' }
$root = Join-Path $env:RUNNER_TEMP 'upgrade-profile'
if (Test-Path $root) { throw 'Expected a fresh migration profile' }
$old = Join-Path $root 'Mineradio'
$new = Join-Path $root 'Mineradio-Rust-Trial'
$electron = (Resolve-Path 'node_modules/electron/dist/electron.exe').Path
$seed = Start-Process $electron -ArgumentList 'scripts/migration-test/seed.cjs' -PassThru
if (!$seed.WaitForExit(60000) -or $seed.ExitCode -ne 0) { throw 'Electron fixture failed' }
function Get-Original {
    ((Get-ChildItem -Path $old,"$root/sample-cache/chromium/Mineradio" -Recurse -File -Force | Sort-Object FullName | Get-FileHash).Hash -join ',')
}
$before=Get-Original
$env:APPDATA=$root
$env:MINERADIO_APP_ROOT=(Resolve-Path 'scripts/migration-test').Path
$env:MINERADIO_DISABLE_SYSTEM_MEMORY_PURGE='1'
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class ImportUI {
    [DllImport("user32.dll")] static extern IntPtr GetDlgItem(IntPtr h, int id);
    [DllImport("user32.dll")] static extern bool PostMessageW(IntPtr h,uint msg, IntPtr w, IntPtr l);
    public static bool Answer(IntPtr h, int id){
        var button=GetDlgItem(h,id);
        return button!=IntPtr.Zero && GetDlgItem(h,6)!=IntPtr.Zero && GetDlgItem(h,7)!=IntPtr.Zero && PostMessageW(button,0xf5,IntPtr.Zero,IntPtr.Zero);
    }
}
'@
# Separate synthetic profile. Cancel must prompt again, No must persist a skip.
$declineRoot = Join-Path $env:RUNNER_TEMP 'decline-profile'
if (Test-Path $declineRoot) { throw 'Expected a fresh decline profile' }
$declineOld = Join-Path $declineRoot 'Mineradio'
$declineNew = Join-Path $declineRoot 'Mineradio-Rust-Trial'
New-Item -ItemType Directory $declineOld | Out-Null
$fixture = Join-Path $declineOld 'built-in-playlists.json'
Set-Content $fixture '{"version":1,"playlists":[{"id":"reject","name":"No import","createdAt":1,"updatedAt":1,"tracks":[]}]}'
$original = (Get-FileHash $fixture).Hash
$env:APPDATA = $declineRoot
foreach ($answer in @(2,7)) {
    $player = Start-Process '.\Mineradio-Rust-Trial\Mineradio.exe' -PassThru
    $answered = $false
    try {
        for ($i=0; $i -lt 120; $i++) {
            Start-Sleep -Milliseconds 500
            $player.Refresh()
            if ($player.HasExited) { throw 'Unexpected exit during migration refusal' }
            if (!$answered -and $player.MainWindowTitle -eq 'Mineradio · 导入旧版数据') {
                $answered = [ImportUI]::Answer($player.MainWindowHandle,$answer)
            }
            if ($answered -and $player.MainWindowTitle -eq 'Mineradio') { break }
        }
        if ($i -ge 120) { throw 'Missing migration prompt or main window after refusal' }
        $done = Join-Path $declineNew 'electron-import-v1.json'
        if ($answer -eq 2 -and (Test-Path $done)) { throw 'Cancel suppressed future prompts' }
        if ($answer -eq 7 -and (Get-Content $done -Raw | ConvertFrom-Json).skipped -ne $true) { throw 'No was not recorded' }
        if ((Test-Path "$declineNew/electron-import-native-v1.json") -or
            ((Test-Path "$declineNew/built-in-playlists.json") -and
             (Select-String -Quiet -SimpleMatch 'reject' -Path "$declineNew/built-in-playlists.json"))) { throw 'Imported without consent' }
        if ((Get-FileHash $fixture).Hash -ne $original) { throw 'Decline changed the source' }
    } finally {
        if (!$player.HasExited) { $player.Kill(); $player.WaitForExit() }
    }
}
$env:APPDATA = $root
$app=Start-Process '.\Mineradio-Rust-Trial\Mineradio.exe' -PassThru
$accepted=$false
try {
    for ($i=0;$i -lt 120;$i++) {
        Start-Sleep -Milliseconds 500
        $app.Refresh()
        if ($app.HasExited) { throw "Unexpected exit $($app.ExitCode)" }
        if (!$accepted -and $app.MainWindowTitle -eq 'Mineradio · 导入旧版数据') {
            $accepted=[ImportUI]::Answer($app.MainWindowHandle,6)
        }
        if (Test-Path "$new/current-fx-autosave.json") {
            $result=(Get-Content "$new/current-fx-autosave.json" -Raw | ConvertFrom-Json).migrationTest
            if ($result) { break }
        }
    }
    if (!$result -or !$accepted -or !($result.progress -and $result.statistics -and $result.volume -and $result.excluded -and $result.playlists -and $result.fx -and $result.'mineradio-custom-background-v1' -and $result.'mineradio-home-dashboard-video-v1')) {
        Write-Host "Accepted = $accepted, window = $($app.MainWindowTitle), result = $($result|ConvertTo-Json -Compress)"
        Get-ChildItem $root -Directory -Recurse -Force | Where-Object Name -Match 'leveldb|IndexedDB|\.blob|Local Storage' | Select-Object -ExpandProperty FullName | Write-Host
        throw 'Migration smoke check failed'
    }
    if (!(Test-Path "$new/electron-import-v1.json")) { throw 'Import not acknowledged' }
    foreach($name in @('.cookie','.qq-cookie','.kugou-cookie','.qishui-cookie')){
        if ((Get-FileHash "$old/$name").Hash -ne (Get-FileHash "$new/$name").Hash) {throw 'Synthetic session mismatch'}
    }
    if ($before -ne (Get-Original)) { throw 'Source was modified' }
    Write-Host "Migration verified, original unchanged. $($result|ConvertTo-Json -Compress)"
} finally {
    if (!$app.HasExited) { $app.Kill() }
}
