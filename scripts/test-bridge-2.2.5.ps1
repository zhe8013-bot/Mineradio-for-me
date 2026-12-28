# Run only on a clean, disposable GitHub-hosted Windows runner.
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') { throw 'Requires hosted Windows CI' }
$base = 'https://github.com/zhe8013-bot/Mineradio-for-me/releases/download'
$preview = Join-Path $env:LOCALAPPDATA 'Programs\Mineradio Rust'
$legacy = 'D:\Mineradio'
$profile = Join-Path $env:APPDATA 'Mineradio'
foreach ($dest in @($preview, $legacy, $profile)) {
    if (Test-Path $dest) { throw "Expected a fresh runner at $dest" }
}
function Get-VerifiedAsset($url, $path, $hash) {
    Invoke-WebRequest $url -OutFile $path -MaximumRetryCount 2
    if ((Get-FileHash $path).Hash -ne $hash) { throw "Unexpected asset: $path" }
}
New-Item -ItemType Directory release | Out-Null
Get-VerifiedAsset "$base/v3.0.0-alpha.8/Mineradio-3.0.0-alpha.8-Setup.exe" 'Mineradio-3.0.0-alpha.8-Setup.exe' 'e09b1f87d93d5d5ad9f5f670f9d80b03cc72c2bf02c93b4930cb1cd58813e587'
Get-VerifiedAsset "$base/v3.0.0-alpha.8/latest-rust.yml" 'release/latest-rust.yml' '6be5c39fb64ac041e5dbc9e66b8dd528d0cf6c9f7ff7d79ad9b7f0c579ea56f2'
Get-VerifiedAsset "$base/v2.2.4/Mineradio-2.2.4-Setup.exe" 'old.exe' '55223b4c4dfebdf1c5640e3f280bdf854060dac0c1848e15c819c8934d905e4e'
$compiler = "${env:ProgramFiles(x86)}\NSIS\makensis.exe"
if (!(Test-Path $compiler)) {
    choco install nsis --yes --no-progress
    if ($LASTEXITCODE -ne 0) { throw 'NSIS unavailable' }
}
& $compiler /NOCD /INPUTCHARSET UTF8 /V3 scripts/upgrade-2.2.5.nsi
if ($LASTEXITCODE -ne 0) { throw 'Build failed' }
$name = 'Mineradio-2.2.5-Setup.exe'
$setup = (Resolve-Path "release/$name").Path
$url = "$base/v2.2.5/$name"
$sha = [Convert]::ToBase64String([Security.Cryptography.SHA512]::HashData([IO.File]::ReadAllBytes($setup)))
@"
version: 2.2.5
files:
  - url: $url
    sha512: $sha
    size: $((Get-Item $setup).Length)
path: $url
sha512: $sha
releaseDate: '$([DateTime]::UtcNow.ToString('o'))'
"@ | Set-Content -Encoding utf8NoBOM release/latest.yml
$sums = foreach ($file in @($name, 'latest.yml','latest-rust.yml')) {
    (Get-FileHash "release/$file").Hash.ToLowerInvariant() + '  ' + $file
}
Set-Content release/SHA256SUMS.txt -Value $sums -Encoding ascii
$sums
node scripts/check-legacy-update.cjs
if ($LASTEXITCODE -ne 0) { throw 'Legacy updater did not accept package' }

$installer = Start-Process .\old.exe -ArgumentList '/S','/D=D:\Mineradio' -PassThru
if (!$installer.WaitForExit(90000) -or $installer.ExitCode -ne 0) { throw 'Old installer failed' }
$oldApp = Join-Path $legacy 'resources\app'
if ((Get-Content "$oldApp\package.json" -Raw | ConvertFrom-Json).version -ne '2.2.4') { throw 'Old version mismatch' }
foreach ($script in @('desktop\app-updater.js', 'server.js')) {
    if ((Get-Content $script -Raw).Replace("`r","") -cne (Get-Content "$oldApp\$script" -Raw).Replace("`r","")) { throw "Legacy code mismatch $script" }
}
New-Item -ItemType Directory $profile -Force | Out-Null
Set-Content "$profile\desktop-behavior.json" '{"closeBehavior":"exit"}'
$shortcut = Join-Path ([Environment]::GetFolderPath('DesktopDirectory')) 'Mineradio.lnk'
if (!(Test-Path $shortcut)) { $shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) 'Mineradio.lnk' }
$files = @("$legacy\Mineradio.exe","$oldApp\package.json",$shortcut,"$profile\desktop-behavior.json")
$initial = (Get-FileHash -LiteralPath $files).Hash -join ','
function Assert-LegacyIntact {
    if (((Get-FileHash -LiteralPath $files).Hash -join ',') -ne $initial) { throw 'Legacy files changed' }
}
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class BridgeUI {
    private delegate bool Callback(IntPtr h, IntPtr param);
    [DllImport("user32.dll")] static extern bool EnumWindows(Callback cb, IntPtr p);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr h,StringBuilder b,int n);
    [DllImport("user32.dll")] static extern IntPtr GetDlgItem(IntPtr h,int id);
    [DllImport("user32.dll")] static extern bool PostMessageW(IntPtr h,uint msg,IntPtr w,IntPtr l);
    public static IntPtr Find(uint pid, string name) {
        IntPtr found=IntPtr.Zero;
        EnumWindows((h,p)=>{
            uint id;
            GetWindowThreadProcessId(h,out id);
            if(id!=pid || !IsWindowVisible(h)) return true;
            var b=new StringBuilder(256);
            GetWindowText(h,b,b.Capacity);
            if(b.ToString()!=name) return true;
            found=h;
            return false;
        },IntPtr.Zero);
        return found;
    }
    public static bool Answer(uint pid,int answer) {
        var h=Find(pid,"Mineradio 2.2.5");
        if(h==IntPtr.Zero || GetDlgItem(h,6)==IntPtr.Zero || GetDlgItem(h,7)==IntPtr.Zero) return false;
        return PostMessageW(GetDlgItem(h,answer),0xf5,IntPtr.Zero,IntPtr.Zero);
    }
    public static bool Close(IntPtr h) {return PostMessageW(h,0x10,IntPtr.Zero,IntPtr.Zero);}
}
'@
function Test-Consent([int]$answer) {
    $p = Start-Process $setup -ArgumentList '--updated','/S','--force-run' -PassThru
    for ($i=0; $i -lt 60; $i++) {
        if ($p.HasExited) { throw "Missing consent prompt ($($p.ExitCode))" }
        if ([BridgeUI]::Answer($p.Id,$answer)) { break }
        Start-Sleep -Milliseconds 250
    }
    if ($i -ge 60) { throw "Consent dialog not found: $($p.MainWindowTitle)" }
    if (!$p.WaitForExit(30000) -or $p.ExitCode -ne 0) { throw 'Bridge did not exit successfully' }
    Assert-LegacyIntact
}
Test-Consent 7
if (Test-Path $preview) { throw 'Cancel installed the preview' }
Write-Host 'Declining leaves the old installation and profile unchanged'
$env:MINERADIO_DISABLE_SYSTEM_MEMORY_PURGE = '1'
Test-Consent 6
for ($i=0; $i -lt 60; $i++) {
    $app = Get-Process -Name Mineradio -ErrorAction SilentlyContinue | Where-Object Path -eq "$preview\Mineradio.exe"
    if ($app) {
        $window = [BridgeUI]::Find($app.Id,'Mineradio')
        if ($window -ne [IntPtr]::Zero) { break }
    }
    Start-Sleep -Seconds 1
}
if ($i -ge 60) { throw 'Preview launch failed' }
$ver = Invoke-RestMethod 'http://127.0.0.1:38761/api/app/version' -TimeoutSec 5
if ($ver.version -ne '3.0.0-alpha.8') { throw 'Wrong version launched' }
# Keep the OS process handle open before posting WM_CLOSE. Unlike
# Start-Process -PassThru, Get-Process only has an ID until first use.
$null = $app.Handle
Start-Sleep -Seconds 3
if ($app.HasExited -or !$app.Responding) { throw 'Preview did not stay responsive' }
if (![BridgeUI]::Close($window)) { throw 'WM_CLOSE failed' }
if (!$app.WaitForExit(15000)) { throw 'Preview exit timed out' }
Write-Host "Preview version $($ver.version) exited with code $($app.ExitCode)"
if ($app.ExitCode -ne 0) { throw 'Unexpected exit code' }
Assert-LegacyIntact
Write-Host 'Accepted: Alpha.8 started and exited, old EXE, package metadata, shortcut and profile unchanged'
