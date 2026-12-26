param([string]$Name,[string]$Page,[string]$Prompt,[string]$Stage='basic-benchmark-1',[ValidateSet(960,1200)][int]$Width=1200)
$ErrorActionPreference='Stop'
Set-Location -LiteralPath (Split-Path $PSScriptRoot)
if ($Name -notmatch '^[a-z0-9-]+$' -or $Prompt -cnotmatch '^[a-z0-9 ]+$' -or (Get-Process dark -ErrorAction SilentlyContinue)){throw 'Invalid or busy'}
$dir=Join-Path $PWD.Path "results\$Stage\$Name"
New-Item -ItemType Directory -Path $dir | Out-Null
Add-Type -AssemblyName System.Drawing,System.Windows.Forms
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class Scope{
 [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
 [DllImport("user32.dll")] public static extern bool SetThreadDpiAwarenessContext(IntPtr v);
 [DllImport("user32.dll")] public static extern bool GetPhysicalCursorPos(out Point p);
 public struct Point {public int X,Y;}
 static Point previous;
 public static int physicalChanges,physicalSamples;
 public static void Mouse(){
   Point p; if(!GetPhysicalCursorPos(out p))return;
   if(physicalSamples++>0&&(p.X!=previous.X||p.Y!=previous.Y))physicalChanges++;
   previous=p;
 }
}
'@
$null=[Scope]::SetThreadDpiAwarenessContext([IntPtr](-4))
$app=$null
$dark=$null
$start=$null
try{
 $app=[Diagnostics.Process]::Start((Join-Path $PWD.Path 'target\drawing\Surface.exe'),"$Page $Width")
 $clock=[Diagnostics.Stopwatch]::StartNew()
 do {
   Start-Sleep -Milliseconds 100
   $app.Refresh()
   if($app.HasExited -or $app.MainWindowTitle -eq 'Failed' -or $clock.ElapsedMilliseconds -gt 16000){throw "Surface unavailable $Page"}
 }while($app.MainWindowTitle -ne 'Ready')
 Start-Sleep -Milliseconds 950
 $hw=$app.MainWindowHandle
 if($hw -eq [IntPtr]::Zero){throw 'No trial window'}
 $i=[Diagnostics.ProcessStartInfo]::new((Join-Path $PWD.Path 'dark.exe'))
 $i.UseShellExecute=$false
 $i.WorkingDirectory=$PWD.Path
 $i.EnvironmentVariables.Remove('DARK_MIC')
 $i.EnvironmentVariables['DARK_TEXT']=$Prompt
 $i.EnvironmentVariables['DARK_TRIAL_STOP']='five-clicks'
 $i.EnvironmentVariables['DARK_TRACE']=(Join-Path $dir 'live')
 $i.EnvironmentVariables['DARK_TRACE_PID']=[string]$app.Id
 $i.EnvironmentVariables['DARK_TRACE_HWND']=[string]$hw.ToInt64()
 $start=[DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
 $clock.Restart()
 $dark=[Diagnostics.Process]::Start($i)
 while(!$dark.HasExited){
    if($clock.ElapsedMilliseconds -ge 30000){throw 'Deadline'}
    [Scope]::Mouse()
    [Threading.Thread]::Sleep(3)
 }
}finally{
 $elapsed=$clock.ElapsedMilliseconds
 if($dark -and !$dark.HasExited){$dark.Kill();$dark.WaitForExit()}
 if($app -and !$app.HasExited){$null=$app.CloseMainWindow();if(!$app.WaitForExit(1200)){$app.Kill()}}
 if($start){
    "launch_ms=$start exit=$($dark.ExitCode) elapsed_ms=$elapsed physical_samples=$([Scope]::physicalSamples) physical_changes=$([Scope]::physicalChanges) width=$Width page=$Page" | Set-Content (Join-Path $dir 'run.txt')
    $trace=Join-Path $dir 'live\events.jsonl'
    if(Test-Path -LiteralPath $trace){
      Get-Content -LiteralPath $trace | ConvertFrom-Json | Where-Object event -eq runtime | Select-Object -ExpandProperty data | Set-Content -Encoding UTF8 (Join-Path $dir 'runtime.log')
    }
 }
}
Get-Content "$dir\run.txt","$dir\runtime.log" | Select-Object -Last 22
