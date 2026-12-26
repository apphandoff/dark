$ErrorActionPreference='Stop'
. "$PSScriptRoot/idle.ps1"
if([DarkBenchInput]::Age(448790546,448787984) -ne 2562){throw 'Kernel input age calculation failed'}
if([DarkBenchInput]::Age(448791625,448791625) -ne 0){throw 'Current input reported idle'}
if([DarkBenchInput]::Age(219315183,448787984) -ne 0){throw 'Clock mismatch accepted as idle'}
if([DarkBenchInput]::Age(24,4294967286) -ne 34){throw 'Rollover failed'}
if([DarkBenchInput]::Age(123456,123457) -ne 0){throw 'Future timestamp reported idle'}
if([DarkBenchInput]::Age(123456,63456) -ne 60000){throw 'Actual idle time lost'}
