$ErrorActionPreference='Stop'
$repo=$PSScriptRoot
$rustBin=Join-Path $HOME '.rustup\toolchains\stable-x86_64-pc-windows-msvc\bin'
if (Test-Path -LiteralPath "$rustBin\cargo.exe") { $env:Path="$rustBin;$env:Path" }
$target='x86_64-pc-windows-msvc'
$env:CARGO_BUILD_TARGET=$target
$env:CARGO_TERM_COLOR='never'
$env:CARGO_BUILD_JOBS='5'
$kits=Get-ChildItem -Path "$([Environment]::GetFolderPath('ProgramFilesX86'))\Windows Kits\10\Lib\*" -Directory -ErrorAction SilentlyContinue |
    Where-Object {(Test-Path -LiteralPath "$($_.FullName)\um\x64\kernel32.lib") -and (Test-Path -LiteralPath "$($_.FullName)\ucrt\x64\ucrt.lib")} | Sort-Object Name -Descending | Select-Object -First 1
$vc=Get-ChildItem -Path "$env:ProgramFiles\Microsoft Visual Studio\*\*\VC\Tools\MSVC\*","$([Environment]::GetFolderPath('ProgramFilesX86'))\Microsoft Visual Studio\*\*\VC\Tools\MSVC\*" -Directory -ErrorAction SilentlyContinue |
    Where-Object {Test-Path -LiteralPath "$($_.FullName)\bin\Hostx64\x64\link.exe"} | Sort-Object Name -Descending | Select-Object -First 1
if ($vc) {
    $bin="$($vc.FullName)\bin\Hostx64\x64"
    $env:Path="$bin;$env:Path"
    $env:LIB="$($vc.FullName)\lib\x64;$env:LIB"
    if ($kits) {
        $env:LIB="$($kits.FullName)\um\x64;$($kits.FullName)\ucrt\x64;$env:LIB"
    } else {
        $libRoot=Join-Path $repo "target\imports-$([Environment]::OSVersion.Version.Build)"
        New-Item -ItemType Directory -Force -Path $libRoot | Out-Null
        $env:LIB="$libRoot;$env:LIB"
        $names='hid','cfgmgr32','kernel32','ntdll','userenv','ws2_32','dbghelp','ucrtbase','user32','gdi32','ole32','oleaut32','advapi32','secur32','crypt32','bcrypt','mmdevapi','d3d11','dwrite','d2d1','shcore','combase'
        foreach ($name in $names) {
            $dll=Join-Path $env:WINDIR "System32\$name.dll"
            $outName=if($name -eq 'ucrtbase'){'ucrt'}else{$name}
            $lib=Join-Path $libRoot "$outName.lib"
            if ((Test-Path -LiteralPath $lib) -or !(Test-Path -LiteralPath $dll)) {continue}
            $def=Join-Path $libRoot "$outName.def"
            $symbols= & "$bin\dumpbin.exe" /nologo /exports $dll | ForEach-Object {
                if ($_ -match '^\s+\d+\s+[0-9A-F]+\s+(?:[0-9A-F]{8}\s+)?([\w$]+)(?:\s+.*)?$') { '    '+$Matches[1] }
            }
            @("LIBRARY $name.dll",'EXPORTS')+$symbols | Set-Content -LiteralPath $def -Encoding ASCII
            & "$bin\lib.exe" /nologo /machine:x64 "/def:$def" "/out:$lib" | Out-Null
            if ($LASTEXITCODE) { throw "Import library build failed for $name" }
        }
    }
}
Push-Location -LiteralPath $repo
try {
    if ($args.Count -eq 0) { $args=@('build','--release','--locked') }
    & cargo.exe @args
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
    if ($args[0] -eq 'build' -and $args -contains '--release' -and !($args -match 'features|--bin')) {
        Copy-Item -LiteralPath "target\$target\release\dark.exe" -Destination dark.exe -Force
    }
} finally {Pop-Location}

