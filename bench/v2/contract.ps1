$ErrorActionPreference='Stop'
$stage=(Get-Command "$PSScriptRoot/run.ps1").Parameters['Stage'].Attributes | Where-Object {$_ -is [System.Management.Automation.ValidateSetAttribute]}
if('profile' -notin $stage.ValidValues){throw "Profile cannot reach the observer"}

$workbench=Get-Content "$PSScriptRoot/Workbench.cs" -Raw
$launcher=Get-Content "$PSScriptRoot/run.ps1" -Raw
$observer=Get-Content "$PSScriptRoot/observe.cjs" -Raw
if($workbench -notmatch 'ShowWithoutActivation' -or $workbench -notmatch 'WS_EX_NOACTIVATE' -or $workbench -notmatch 'SWP_NOACTIVATE' -or $workbench -match 'SetForegroundWindow|AttachThreadInput|Activate\(' -or $workbench -notmatch 'GetForegroundWindow\(\)==focus'){throw 'Observer must preserve the original foreground'}
if($launcher -notmatch 'if\(\$Stage -ne "todo"\)\{Wait-DarkBenchIdle\}' -or $observer -notmatch 'maxDelta===0&&result.correct'){throw 'Canvas requires idle preflight and zero cursor motion'}
