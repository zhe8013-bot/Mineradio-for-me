# Run in a fresh Windows Actions runner after stage-rust-trial.
$ErrorActionPreference = 'Stop'
$version = (Get-Content src-tauri/tauri.conf.json -Raw | ConvertFrom-Json).version
if ($version -notmatch '^(\d+\.\d+\.\d+)-alpha\.(\d+)$') { throw 'Expected an alpha version' }
$fileVersion = "$($Matches[1]).$($Matches[2])"
$stage = (Resolve-Path Mineradio-Rust-Trial).Path
$files = @(Get-ChildItem $stage -File -Recurse)
$installer = "Mineradio-$version-Setup.exe"
$zip = "Mineradio-$version-Windows-x64.zip"
$installed = Join-Path $env:LOCALAPPDATA 'Programs\Mineradio Rust'
if (Test-Path $installed) { throw 'Install check requires a fresh runner' }
if ($files | Where-Object { $_.Name -match '^(node|electron)\.exe$|\.node$|^\.cookie$' }) { throw 'Unexpected file' }
New-Item -Type Directory release | Out-Null
# Use paths relative to the staging directory, deepest directory first on removal.
$entries = @(
    foreach ($file in $files) {
        $relative = [IO.Path]::GetRelativePath($stage, $file.FullName)
        'Delete "$INSTDIR\' + $relative.Replace('$','$$') + '"'
    }
    foreach ($dir in (Get-ChildItem $stage -Recurse -Directory | Sort-Object FullName -Descending)) {
        $relative = [IO.Path]::GetRelativePath($stage, $dir.FullName)
        'RMDir "$INSTDIR\' + $relative.Replace('$','$$') + '"'
    }
)
$entries | Set-Content -Encoding utf8BOM uninstall-files.nsh
$compiler = "${env:ProgramFiles(x86)}\NSIS\makensis.exe"
if (!(Test-Path $compiler)) {
    choco install nsis --yes --no-progress
    if ($LASTEXITCODE -ne 0) { throw 'NSIS unavailable' }
}
& $compiler /NOCD /V3 "/DVERSION=$version" "/DFILEVERSION=$fileVersion" scripts/windows-trial.nsi
if ($LASTEXITCODE -ne 0) { throw 'Installer build failed' }
$setup = (Resolve-Path "release/$installer").Path
$proc = Start-Process $setup -ArgumentList '/S' -Wait -PassThru
if ($proc.ExitCode -ne 0) { throw "Setup failed $($proc.ExitCode)" }
foreach ($file in $files) {
    $dest = Join-Path $installed ([IO.Path]::GetRelativePath($stage,$file.FullName))
    if ((Get-FileHash $file.FullName).Hash -ne (Get-FileHash $dest).Hash) { throw "Installed file mismatch $dest" }
}
$env:MINERADIO_USER_DATA_DIR = Join-Path $env:RUNNER_TEMP 'isolated-profile'
$env:MINERADIO_DISABLE_SYSTEM_MEMORY_PURGE = '1'
$stderr = Join-Path $env:RUNNER_TEMP 'mineradio-stderr.log'
$app = Start-Process -RedirectStandardError $stderr -FilePath "$installed\Mineradio.exe" -WorkingDirectory $installed -PassThru
try {
    $ready = $false
    for ($i=0; $i -lt 60; $i++) {
        Start-Sleep -Seconds 1
        $app.Refresh()
        if ($app.HasExited) { throw "Application exited on startup $($app.ExitCode)" }
        if ($app.MainWindowHandle -eq 0) { continue }
        $base = 'http://127.0.0.1:38761'
        $runtime = Invoke-RestMethod "$base/api/desktop/runtime" -TimeoutSec 5
        $info = Invoke-RestMethod "$base/api/app/version" -TimeoutSec 5
        $page = Invoke-WebRequest "$base/" -TimeoutSec 5
        if ($runtime.backend -ne 'rust' -or $runtime.node -ne $false -or $info.version -ne $version -or $page.StatusCode -ne 200) { throw 'Unexpected runtime' }
        Start-Sleep -Seconds 3
        $app.Refresh()
        if ($app.HasExited -or !$app.Responding) { throw 'Application stopped responding' }
        Write-Host "Windows startup OK, version $version, Rust runtime, $($files.Count) matching files"
        $ready = $true
        break
    }
    if (!$ready) { throw 'No main window' }
} finally {
    if (!$app.HasExited) {
        $app.Refresh()
        $sent = $app.CloseMainWindow()
        Write-Host "Main HWND $($app.MainWindowHandle), title '$($app.MainWindowTitle)', close sent = $sent"
        if (!$app.WaitForExit(15000)) {
            $app.Refresh()
            Write-Host "Remaining HWND $($app.MainWindowHandle), title '$($app.MainWindowTitle)', responding = $($app.Responding)"
            $app.Kill()
            Get-Content $stderr -Tail 15
            throw 'Window did not close cleanly'
        }
        Get-Content $stderr -Tail 15
        if (!$sent -or $app.ExitCode -ne 0) { throw "Unexpected exit $($app.ExitCode)" }
    }
}
$remove = Start-Process "$installed\Uninstall.exe" -ArgumentList '/S' -PassThru -Wait
if ($remove.ExitCode -ne 0 -or (Test-Path "$installed\Mineradio.exe")) { throw 'Uninstall failed' }
Write-Host 'Silent installation and uninstall passed'
[IO.Compression.ZipFile]::CreateFromDirectory($stage, (Join-Path $PWD "release/$zip"), [IO.Compression.CompressionLevel]::Optimal, $true)
$sha = [Convert]::ToBase64String([Security.Cryptography.SHA512]::HashData([IO.File]::ReadAllBytes($setup)))
$url = "https://github.com/zhe8013-bot/Mineradio-for-me/releases/download/v$version/$installer"
@"
version: $version
files:
  - url: $url
    sha512: $sha
    size: $((Get-Item $setup).Length)
path: $url
sha512: $sha
"@ | Set-Content -Encoding utf8NoBOM release/latest-rust.yml
@(Get-ChildItem release -File -Exclude SHA256SUMS.txt) | ForEach-Object {
    (Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant() + '  ' + $_.Name
} | Set-Content -Encoding ascii release/SHA256SUMS.txt
Get-Content release/SHA256SUMS.txt
