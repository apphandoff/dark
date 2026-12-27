param([ValidateSet("todo","canvas","profile")][string]$Stage="todo",[switch]$Prepare,[switch]$ProfileUIA)
$ErrorActionPreference="Stop"
$root=(Resolve-Path "$PSScriptRoot/../..").Path
$cache="$root\target\v2\observer-bin"
$site="$cache/todo"
$null=New-Item -ItemType Directory -Path $site -Force
$sdk="$root/target/drawing"
$files="Microsoft.Web.WebView2.WinForms.dll","Microsoft.Web.WebView2.Core.dll","WebView2Loader.dll"
foreach($file in $files){Copy-Item -LiteralPath "$sdk/$file" -Destination "$cache/$file" -Force}
$csc="$env:WINDIR/Microsoft.NET/Framework64/v4.0.30319/csc.exe"
& $csc /nologo /target:winexe /platform:x64 "/out:$cache\Workbench.exe" "/reference:$cache\$($files[0])" "/reference:$cache\$($files[1])" "$PSScriptRoot\Workbench.cs"
if($LASTEXITCODE){throw "WebView2 host build failed"}
if(!(Test-Path "$cache/node_modules/ws/index.js")){
    npm install --ignore-scripts --prefix $cache --no-audit --no-fund --no-save ws@8.23.4
    if($LASTEXITCODE){throw "Cannot install observer WebSocket library"}
}
if($Stage -eq "todo" -or $Prepare){
    $base="https://raw.githubusercontent.com/tastejs/todomvc/4e301c7014093505dcf6678c8f97a5e8dee2d250/examples/vanillajs"
    $manifest=Get-Content "$PSScriptRoot/todo.json" -Raw | ConvertFrom-Json -AsHashtable
    $manifest.Keys | ForEach-Object -Parallel {
        $file=Join-Path $using:site $_
        if(!(Test-Path -LiteralPath $file)){
            $null=New-Item -Type Directory -Force (Split-Path $file)
            Invoke-WebRequest "$using:base/$_" -OutFile $file
        }
    }
    foreach($key in $manifest.Keys){
        if((Get-FileHash "$site/$key").Hash -ne $manifest[$key]){throw "Unexpected TodoMVC source $key"}
    }
}
if($Stage -eq "canvas" -or $Prepare){
    $python="$root/target/v2/ocr/Scripts/python.exe"
    if(!(Test-Path $python)){
        py -3.11 -m venv "$root/target/v2/ocr"
        if($LASTEXITCODE){throw "Python 3.11 required for canvas OCR"}
    }
    & $python -c "from importlib.metadata import version; assert version('rapidocr-onnxruntime')=='1.4.4' and version('onnxruntime')=='1.23.2'" 2>$null
    if($LASTEXITCODE){
        & $python -m pip install --disable-pip-version --only-binary=:all: rapidocr-onnxruntime==1.4.4 onnxruntime==1.23.2
        if($LASTEXITCODE){throw "OCR installation failed"}
    }
}
if($Prepare){return}
if($ProfileUIA){$Stage="profile"}
if(Get-Process dark -ErrorAction SilentlyContinue){throw "Dark is already running"}
$tool=(Get-ChildItem "C:\Program Files*\Microsoft Visual Studio\*\*\VC\Tools\MSVC\*\bin\Hostx64\x64\dumpbin.exe" | Sort-Object FullName -Descending | Select-Object -First 1).FullName
& $tool /imports "$root\dark.exe" | Set-Content "$cache/imports.txt"
if($LASTEXITCODE -or (Select-String -Path "$cache/imports.txt" -Pattern '\b(SendInput|SetCursorPos|SetPhysicalCursorPos|mouse_event)\b')){throw "Cannot exclude cursor mutation imports"}
node "$PSScriptRoot/observe.cjs" $Stage $cache $root
if($LASTEXITCODE){throw "Trial failed, inspect local artifacts"}
