$ErrorActionPreference='Stop'
$stage=(Get-Command "$PSScriptRoot/run.ps1").Parameters['Stage'].Attributes | Where-Object {$_ -is [System.Management.Automation.ValidateSetAttribute]}
if('profile' -notin $stage.ValidValues){throw "Profile cannot reach the observer"}

$workbench=Get-Content "$PSScriptRoot/Workbench.cs" -Raw
if ($workbench -notmatch "TryActivateMarker\(" -or $workbench -notmatch 'finally\s*\{\s*if\s*\(attached\)' -or $workbench.IndexOf('if(!TryActivateMarker(') -gt $workbench.IndexOf('new Thread(()=>Poll(')){throw "Denied initial foreground must be resolved and detached before measurement"}
