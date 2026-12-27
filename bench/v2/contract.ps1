$ErrorActionPreference='Stop'
$stage=(Get-Command "$PSScriptRoot/run.ps1").Parameters['Stage'].Attributes | Where-Object {$_ -is [System.Management.Automation.ValidateSetAttribute]}
if('profile' -notin $stage.ValidValues){throw "Profile cannot reach the observer"}

$workbench=Get-Content "$PSScriptRoot/Workbench.cs" -Raw
$launcher=Get-Content "$PSScriptRoot/run.ps1" -Raw
$observer=Get-Content "$PSScriptRoot/observe.cjs" -Raw
if($workbench -notmatch 'ShowWithoutActivation' -or $workbench -notmatch 'WS_EX_NOACTIVATE' -or $workbench -notmatch 'SWP_NOACTIVATE' -or $workbench -notmatch 'if\(!background\)\s*\{\s*marker.Show\('){throw 'Structured observation must never activate the target or marker'}
if($launcher -notmatch 'if\(\$Stage -ne "todo"\)\{Wait-DarkBenchIdle\}' -or $observer -notmatch 'maxDelta===0&&result.correct'){throw 'Canvas requires idle preflight and zero cursor motion'}
if ($workbench -notmatch "TryActivateMarker\(" -or $workbench -notmatch 'finally\s*\{\s*if\s*\(attached\)' -or $workbench.IndexOf('if(!TryActivateMarker(') -gt $workbench.IndexOf('new Thread(()=>Poll(')){throw "Denied initial foreground must be resolved and detached before measurement"}
