# CI only. No screenshots or user profiles. Read a few colour samples in the
# test window over an opaque synthetic wallpaper on a disposable runner.
$ErrorActionPreference = 'Stop'
if ($env:RUNNER_ENVIRONMENT -ne 'github-hosted') { throw 'Requires isolated runner' }
Add-Type -AssemblyName System.Windows.Forms
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class FrameProbe {
    [StructLayout(LayoutKind.Sequential)] struct Rect { public int l,t,r,b; }
    [StructLayout(LayoutKind.Sequential)] struct Point { public int x,y; }
    [DllImport("user32.dll")] static extern int GetWindowLongW(IntPtr h,int index);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h,out Rect r);
    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr h,out Rect r);
    [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr h,ref Point p);
    [DllImport("user32.dll")] static extern bool IsZoomed(IntPtr h);
    [DllImport("user32.dll")] static extern IntPtr GetDC(IntPtr h);
    [DllImport("user32.dll")] static extern int ReleaseDC(IntPtr h,IntPtr dc);
    [DllImport("gdi32.dll")] static extern uint GetPixel(IntPtr dc,int x,int y);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    static void CheckPixel(IntPtr dc,int x,int y,uint expected) {
        uint value=GetPixel(dc,x,y);
        for(int shift=0;shift<=16;shift+=8) {
            int diff=(int)((value>>shift)&255)-(int)((expected>>shift)&255);
            if(Math.Abs(diff)>6) throw new Exception($"Pixel ({x},{y}) BGR {value:X6}, expected {expected:X6}");
        }
    }
    public static void Check(IntPtr h,bool maximized,bool fullscreen) {
        var style=GetWindowLongW(h,-16);
        var ex=GetWindowLongW(h,-20);
        if((style&0xc00000)!=0 || (ex&0x200000)==0)
            throw new Exception($"Unexpected native frame: {style:X8}, {ex:X8}");
        Rect outer,client;
        Point p=new Point();
        if(!GetWindowRect(h,out outer) || !GetClientRect(h,out client) || !ClientToScreen(h,ref p))
            throw new Exception("Missing main window");
        int w=client.r, height=client.b;
        Console.WriteLine($"Client {p.x},{p.y} {w}x{height}, style {style:X8}, ex {ex:X8}");
        if(maximized!=IsZoomed(h)) throw new Exception("Unexpected maximized state");
        if(!maximized && (outer.l!=p.x || outer.t!=p.y || outer.r!=p.x+w || outer.b!=p.y+height))
            throw new Exception("Non-client inset");
        if(!maximized && !fullscreen && (style&0x40000)==0) throw new Exception("Lost resize style");
        IntPtr dc=GetDC(IntPtr.Zero);
        try {
            CheckPixel(dc,p.x+w/2,p.y+height/2,0x9d35e2);
            foreach(int d in new[]{1,3,12,20}) {
                foreach(int x in new[]{w/4,w/2,w*3/4}) {
                    CheckPixel(dc,p.x+x,p.y+d,0x805020);
                    CheckPixel(dc,p.x+x,p.y+height-1-d,0x805020);
                }
                CheckPixel(dc,p.x+d,p.y+height/2,0x805020);
                CheckPixel(dc,p.x+w-1-d,p.y+height/2,0x805020);
            }
        } finally { ReleaseDC(IntPtr.Zero,dc); }
    }
}
'@
$env:MINERADIO_USER_DATA_DIR=Join-Path $env:RUNNER_TEMP 'frame-profile'
$env:MINERADIO_APP_ROOT=(Resolve-Path 'scripts/frame-test').Path
$env:MINERADIO_DISABLE_SYSTEM_MEMORY_PURGE='1'
$report=Join-Path $env:MINERADIO_USER_DATA_DIR 'current-fx-autosave.json'
$cache=Join-Path $env:RUNNER_TEMP 'frame cache'
New-Item -Path $env:MINERADIO_USER_DATA_DIR -ItemType Directory -Force | Out-Null
ConvertTo-Json -InputObject $cache | Set-Content "$env:MINERADIO_USER_DATA_DIR/cache-settings.json" -Encoding utf8NoBOM
$wall=[System.Windows.Forms.Form]::new()
$wall.FormBorderStyle='None'
$wall.StartPosition='Manual'
$wall.Bounds=[System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$wall.BackColor=[System.Drawing.Color]::FromArgb(32,80,128)
$wall.Show()
$wall.Refresh()
try {
    $app=Start-Process '.\Mineradio-Rust-Trial\Mineradio.exe' -PassThru
    foreach ($phase in 'startup','maximized','restored','fullscreen1','windowed1','fullscreen2','windowed2','hotkey','unbound','power') {
        $end=[DateTime]::UtcNow.AddSeconds(30)
        do {
            [System.Windows.Forms.Application]::DoEvents()
            Start-Sleep -Milliseconds 100
            $app.Refresh()
            if (Test-Path $report) {
                $result=Get-Content $report -Raw | ConvertFrom-Json
                if ($result.phase -eq 'failed') {throw $result.error}
            }
            if ($app.HasExited -or [DateTime]::UtcNow -gt $end) {throw "No frame for $phase"}
        } until ((Test-Path $report) -and (Get-Content $report -Raw | ConvertFrom-Json).phase -eq $phase)
        Write-Host "Inspecting $phase"
        if ($app.MainWindowTitle -ne 'Mineradio') {throw 'Missing test player'}
        $h=$app.MainWindowHandle
        [FrameProbe]::Check($h,$phase -eq 'maximized',$phase.StartsWith('fullscreen'))
        if ($phase -in 'hotkey','unbound') {
            [System.Windows.Forms.SendKeys]::SendWait('^+{F8}')
        }
        if ($phase -eq 'startup') {
            $wall.Activate()
            [System.Windows.Forms.Application]::DoEvents()
            Start-Sleep -Milliseconds 200
            [void][FrameProbe]::SetForegroundWindow($h)
            Start-Sleep -Milliseconds 350
            [FrameProbe]::Check($h,$false,$false)
        }
    }
    if (!(Get-ChildItem "$cache/lyrics" -Filter '*.json')) {throw 'Missing lyric cache'}
    if (!(Get-ChildItem "$cache/chromium/webview2-cache" -File -Recurse)) {throw 'WebView2 ignored disk cache directory'}
    Write-Host 'Minimize, tray, restore, memory protection and disk cache verified'
    Write-Host 'Visible WebView2 frame and transparent edges verified'
} finally {
    if ($app -and !$app.HasExited) { $app.Kill(); $app.WaitForExit() }
    $wall.Dispose()
}
