if(!('DarkBenchInput' -as [type])){
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class DarkBenchInput {
    [StructLayout(LayoutKind.Sequential)] struct Info {public uint size; public uint time;}
    [DllImport("user32.dll")] static extern bool GetLastInputInfo(ref Info info);
    [DllImport("kernel32.dll")] static extern uint GetTickCount();
    public static uint Age(uint now,uint last){
        var delta=unchecked(now-last);
        return delta>int.MaxValue ? 0 : delta;
    }
    public static uint IdleMs(){
        var info=new Info{size=8};
        if(!GetLastInputInfo(ref info)) throw new InvalidOperationException("Input timing unavailable");
        return Age(GetTickCount(),info.time);
    }
}
"@
}
function Wait-DarkBenchIdle {
    param([int]$TimeoutSeconds=35)
    $timer=[Diagnostics.Stopwatch]::StartNew()
    while([DarkBenchInput]::IdleMs() -lt 5500){
        if($timer.Elapsed.TotalSeconds -ge $TimeoutSeconds){throw 'Mouse or keyboard active. No trial opened.'}
        Start-Sleep -Milliseconds 250
    }
}
