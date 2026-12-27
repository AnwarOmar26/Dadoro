param([string]$Executable="$PSScriptRoot\..\target\release\dadoro.exe",
    [ValidateRange(1,120)][int]$Seconds=5,[switch]$ScreenshotsOnly,[switch]$Interactions,
    [ValidateSet("1","1.25","1.5")][string]$Scale="1")
$ErrorActionPreference="Stop"
$qa=[IO.Path]::GetFullPath("$PSScriptRoot\..\qa")
New-Item -ItemType Directory -Path $qa -Force | Out-Null
Add-Type -AssemblyName System.Drawing
if (-not ('DadoroTest' -as [type])) {
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class DadoroTest {
    [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern IntPtr FindWindow(string cls,string name);
    public static IntPtr Find(string cls,string name){return FindWindow(String.IsNullOrEmpty(cls)?null:cls,String.IsNullOrEmpty(name)?null:name);}
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h,out uint pid);
    [DllImport("user32.dll", EntryPoint="GetWindowLongW")] public static extern int GetWindowLong(IntPtr h,int index);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h,int msg,int w,int l);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h,IntPtr dc,uint flags);
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h,out Rect rect);
    [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr ctx);
    [DllImport("kernel32.dll")] public static extern bool GetExitCodeProcess(IntPtr handle,out uint code);
    [DllImport("kernel32.dll")] public static extern uint SetErrorMode(uint mode);
    [DllImport("psapi.dll")] static extern bool GetProcessMemoryInfo(IntPtr p,out Counters c,int size);
    public struct Rect { public int x,y,w,h; }
    struct Counters {
        public uint size,faults;
        public ulong peak,ws,peakPaged,paged,peakNon,non,page,peakPage,priv,privateWs,sharedCommit;
    }
    public static ulong PrivateWs(IntPtr process) {
        Counters c;
        if (!GetProcessMemoryInfo(process,out c,Marshal.SizeOf(typeof(Counters)))) throw new Exception("GetProcessMemoryInfo failed");
        return c.privateWs;
    }
    public static bool Owns(IntPtr h,int id) { uint pid; GetWindowThreadProcessId(h,out pid); return pid==id; }
}
"@
}
$oldDpi=[DadoroTest]::SetThreadDpiAwarenessContext([IntPtr](-4))
$oldMode=[DadoroTest]::SetErrorMode(3)
$oldScale=$env:SLINT_SCALE_FACTOR
function Send-DadoroAction([int]$Action,[int]$Delay=350) {
    if ($proc.HasExited) { throw "Exited with code $($proc.ExitCode)" }
    if (![DadoroTest]::PostMessage($shell,32788,$Action,0)) { throw "Command $Action failed" }
    Start-Sleep -Milliseconds $Delay
}
function Get-DadoroWindow([string]$Name) {
    $h=[DadoroTest]::Find($null,$Name)
    if (![DadoroTest]::Owns($h,$proc.Id)) {throw "$Name window unavailable for benchmark"}
    return $h
}
function Save-DadoroWindow([string]$Label) {
    $name=if($Label -like 'mini*'){'Dadoro Mini'}else{'Dadoro'}
    $h=Get-DadoroWindow $name
    $r=New-Object DadoroTest+Rect
    [void][DadoroTest]::GetClientRect($h,[ref]$r)
    $b=New-Object Drawing.Bitmap($r.w,$r.h)
    $g=[Drawing.Graphics]::FromImage($b)
    $dc=$g.GetHdc()
    $ok=[DadoroTest]::PrintWindow($h,$dc,3)
    $g.ReleaseHdc($dc)
    $g.Dispose()
    if (!$ok) {throw "PrintWindow failed"}
    $b.Save("$qa\$Label-$Scale.png",[Drawing.Imaging.ImageFormat]::Png)
    $b.Dispose()
    Write-Host "$Label $($r.w) x $($r.h)"
}
function Invoke-DadoroClick([int]$X,[int]$Y,[string]$Name='Dadoro') {
    $h=Get-DadoroWindow $Name
    $pos=$X+65536*$Y
    foreach ($msg in (512,513,514)) {
        [void][DadoroTest]::PostMessage($h,$msg,[int]($msg -eq 513),$pos)
        Start-Sleep -Milliseconds 40
    }
    Start-Sleep -Milliseconds 180
}
function Confirm-DadoroState([string]$Label,[scriptblock]$Check) {
    $saved=Get-Content -Raw "$env:TEMP\Dadoro-bench-$($proc.Id)\state.json" | ConvertFrom-Json
    if (!(& $Check $saved)) {throw "Failed $Label"}
    Write-Host "PASS $Label"
}
function Measure-DadoroState([string]$Label) {
    $proc.Refresh()
    $start=$proc.TotalProcessorTime
    $watch=[Diagnostics.Stopwatch]::StartNew()
    Start-Sleep -Seconds $Seconds
    $proc.Refresh()
    $cpu=($proc.TotalProcessorTime-$start).TotalSeconds/$watch.Elapsed.TotalSeconds
    $privateWs=[DadoroTest]::PrivateWs($proc.Handle)
    if (!$privateWs) {throw "Private working set unavailable"}
    [pscustomobject]@{
        Mode=$Label
        PrivateWorkingMiB=[math]::Round($privateWs/1MB,2)
        WorkingMiB=[math]::Round($proc.WorkingSet64/1MB,2)
        PrivateMiB=[math]::Round($proc.PrivateMemorySize64/1MB,2)
        CpuPercent=[math]::Round($cpu*100/[Environment]::ProcessorCount,4)
        CorePercent=[math]::Round($cpu*100,3)
        Handles=$proc.HandleCount
    }
}
$proc=$null
$shell=[IntPtr]::Zero
try {
    if ([DadoroTest]::Find("Dadoro.Test.Shell",$null) -ne [IntPtr]::Zero) {throw "A benchmark is already open."}
    $env:SLINT_SCALE_FACTOR=$Scale
    $proc=Start-Process -FilePath (Resolve-Path $Executable).Path -ArgumentList '--benchmark' -PassThru -WindowStyle Hidden -RedirectStandardError "$qa\run-$Scale.log"
    $processHandle=$proc.Handle
    for ($i=0;$i -lt 60 -and !$proc.HasExited;$i++) {
        $shell=[DadoroTest]::Find("Dadoro.Test.Shell",$null)
        if ([DadoroTest]::Owns($shell,$proc.Id)) {break}
        Start-Sleep -Milliseconds 100
    }
    if (![DadoroTest]::Owns($shell,$proc.Id)) {throw "No benchmark window. Exit code $($proc.ExitCode)"}
    Start-Sleep -Milliseconds 1200
    if ($Interactions) {
        if ($Scale -ne "1") {throw "Interaction probes require scale 1"}
        Invoke-DadoroClick 225 443
        Confirm-DadoroState "Start" {param($s) $s.timer.state.Running}
        Invoke-DadoroClick 225 443
        Confirm-DadoroState "Pause" {param($s) $s.timer.state.Paused}
        Invoke-DadoroClick 370 443
        Confirm-DadoroState "Reset" {param($s) $s.timer.state -eq 'Idle'}
        Invoke-DadoroClick 330 145
        Confirm-DadoroState "Break" {param($s) $s.timer.mode -eq 'Break'}
        Invoke-DadoroClick 210 145
        Invoke-DadoroClick 914 93
        $h=Get-DadoroWindow "Dadoro"
        foreach($c in "READ".ToCharArray()) {
            [void][DadoroTest]::PostMessage($h,256,[int]$c,1)
            [void][DadoroTest]::PostMessage($h,257,[int]$c,-1073741823)
            Start-Sleep -Milliseconds 25
        }
        Start-Sleep -Milliseconds 150
        Invoke-DadoroClick 740 375
        Save-DadoroWindow "interaction"
        Confirm-DadoroState "Create activity" {param($s) $s.agenda.entries[0].name -eq "Read"}
        Invoke-DadoroClick 914 174
        Confirm-DadoroState "Toggle reminder" {param($s) !$s.agenda.entries[0].reminder}
        Invoke-DadoroClick 575 174
        Confirm-DadoroState "Complete activity" {param($s) $s.agenda.entries[0].done}
        Invoke-DadoroClick 723 174
        Invoke-DadoroClick 851 375
        Confirm-DadoroState "Delete activity" {param($s) $s.agenda.entries.Count -eq 0}
        Invoke-DadoroClick 790 21
        Invoke-DadoroClick 841 188
        Confirm-DadoroState "Warm Minimal" {param($s) $s.light}
        Invoke-DadoroClick 625 188
        Confirm-DadoroState "Midnight Forest" {param($s) !$s.light}
        Invoke-DadoroClick 225 443
        Invoke-DadoroClick 936 21
        [void](Get-DadoroWindow 'Dadoro Mini')
        Send-DadoroAction 9
        $r=New-Object DadoroTest+Rect
        [void][DadoroTest]::GetClientRect((Get-DadoroWindow 'Dadoro Mini'),[ref]$r)
        if ($r.w -ne 226) {throw "Expansion failed"}
        Invoke-DadoroClick 19 19 'Dadoro Mini'
        Confirm-DadoroState "Mini pause" {param($s) $s.timer.state.Paused}
        $mini=Get-DadoroWindow 'Dadoro Mini'
        Send-DadoroAction 17
        if (!([DadoroTest]::GetWindowLong($mini,-20) -band 32)) {throw 'Click-through not enabled'}
        Send-DadoroAction 17
        if ([DadoroTest]::GetWindowLong($mini,-20) -band 32) {throw 'Click-through not disabled'}
        Write-Host "PASS click-through style on/off"
        Send-DadoroAction 3
        [void][DadoroTest]::PostMessage($shell,32769,1,514)
        Start-Sleep -Milliseconds 500
        [void](Get-DadoroWindow "Dadoro")
        Write-Host "PASS tray open"
        $duplicate=Start-Process -FilePath (Resolve-Path $Executable).Path -ArgumentList '--benchmark' -PassThru -WindowStyle Hidden
        if (!$duplicate.WaitForExit(4000) -or $proc.HasExited) {throw 'Duplicate process detected'}
        Write-Host "PASS single instance"
    } elseif (!$ScreenshotsOnly) {
        [void](Get-DadoroWindow "Dadoro")
        $results=@(Measure-DadoroState 'Full idle')
        Send-DadoroAction 1
        $results+=Measure-DadoroState 'Full running'
        Send-DadoroAction 2
        [void](Get-DadoroWindow "Dadoro Mini")
        $results+=Measure-DadoroState 'Mini running'
        Send-DadoroAction 3
        $results+=Measure-DadoroState 'Tray running'
        for ($i=1;$i -le 30;$i++) {
            Send-DadoroAction 0 250
            [void](Get-DadoroWindow "Dadoro")
            Send-DadoroAction 2 120
            Send-DadoroAction 3 100
            if ($i%10 -eq 0) { $results+=Measure-DadoroState "Tray after $i" }
        }
        Send-DadoroAction 0
        $results+=Measure-DadoroState 'Full after 30'
        $results | Export-Csv "$qa\performance.csv" -NoTypeInformation
        $results | Format-Table -AutoSize
    } else {
        Save-DadoroWindow 'empty'
        $fixture="$env:TEMP\Dadoro-bench-$($proc.Id)\fixture.json"
        $sample=@("Review notes","Samt development","Engineering training","Foxvoid planning","A very long activity title that should be truncated without moving the reminder button")
        $rows=for ($i=0;$i -lt 5;$i++) {
            @{name=$sample[$i];start=@(540,600,810,960,1200)[$i];duration=$null;reminder=($i -gt 1);notified=$true;done=($i -eq 0)}
        }
        [IO.File]::WriteAllText($fixture,($rows|ConvertTo-Json))
        Send-DadoroAction 12
        Save-DadoroWindow 'paused'
        Send-DadoroAction 1
        Save-DadoroWindow 'main-dark'
        Send-DadoroAction 4
        Save-DadoroWindow 'appearance'
        Send-DadoroAction 15
        Send-DadoroAction 2
        Save-DadoroWindow 'mini-dark'
        Send-DadoroAction 9
        Save-DadoroWindow 'mini-dark-hover'
        Send-DadoroAction 0
        Send-DadoroAction 6
        Send-DadoroAction 11
        Save-DadoroWindow 'main-light'
        Send-DadoroAction 4
        Save-DadoroWindow 'appearance-light'
        Send-DadoroAction 13
        Save-DadoroWindow 'duration'
        Send-DadoroAction 14
        Save-DadoroWindow 'edit'
        Send-DadoroAction 15
        Send-DadoroAction 1
        Send-DadoroAction 2
        Save-DadoroWindow 'mini-light'
        Send-DadoroAction 9
        Save-DadoroWindow 'mini-light-hover'
        Send-DadoroAction 0
        Send-DadoroAction 16 1700
        Save-DadoroWindow 'finished'
    }
    Send-DadoroAction 5
    if (!$proc.WaitForExit(5000)) {throw "Quit timed out"}
    [uint32]$status=259
    if (![DadoroTest]::GetExitCodeProcess($processHandle,[ref]$status)) {throw 'Cannot read exit code'}
    if ($status -ne 0) {throw "Unexpected exit code $status"}
    Write-Host "Exit code $status"
} finally {
    if ($proc -and !$proc.HasExited -and [DadoroTest]::Owns($shell,$proc.Id)) {
        [void][DadoroTest]::PostMessage($shell,32788,5,0)
        [void]$proc.WaitForExit(3000)
    }
    $env:SLINT_SCALE_FACTOR=$oldScale
    [void][DadoroTest]::SetThreadDpiAwarenessContext($oldDpi)
    [void][DadoroTest]::SetErrorMode($oldMode)
}
