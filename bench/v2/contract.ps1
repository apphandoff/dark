$ErrorActionPreference='Stop'
$stage=(Get-Command "$PSScriptRoot/run.ps1").Parameters['Stage'].Attributes | Where-Object {$_ -is [System.Management.Automation.ValidateSetAttribute]}
if('profile' -notin $stage.ValidValues){throw "Profile cannot reach the observer"}

$workbench=Get-Content "$PSScriptRoot/Workbench.cs" -Raw
$launcher=Get-Content "$PSScriptRoot/run.ps1" -Raw
$observer=Get-Content "$PSScriptRoot/observe.cjs" -Raw
if($workbench -notmatch 'ShowWithoutActivation' -or $workbench -notmatch 'WS_EX_NOACTIVATE' -or $workbench -notmatch 'SWP_NOACTIVATE' -or $workbench -match 'SetForegroundWindow|AttachThreadInput|Activate\(' -or $workbench -notmatch 'current==target' -or $workbench -notmatch 'current==focus'){throw 'Observer must preserve the original foreground'}
if($launcher -match 'Wait-DarkBenchIdle' -or $observer -notmatch 'maxDelta===0'){throw 'Observe cursor motion without gating execution'}
if($workbench -notmatch 'SetWindowPos\(Handle,HWND_TOPMOST,0,0,0,0,SWP_NOACTIVATE' -or $workbench -notmatch 'HWND_TOPMOST=new IntPtr\(-1\)'){throw 'Target hidden below pointer'}
