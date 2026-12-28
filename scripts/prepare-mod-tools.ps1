param([string]$Python = 'python', [string]$Bundle = '')
$ErrorActionPreference = 'Stop'
$project = Split-Path $PSScriptRoot -Parent
$output = Join-Path $project 'apps\desktop\src-tauri\resources\mod-tools'
$build = Join-Path $project 'target\mod-tools-build'
New-Item -ItemType Directory -Path $build -Force | Out-Null
# Do not retain the prebuilt scripting plugin from an earlier generated bundle.
# Defender quarantined it; streaming builds exclude it pending independent review.
foreach ($excludedLua in @(
    (Join-Path $output 'vise/plugins/vise-luau.asi'),
    (Join-Path $project 'target/debug/mod-tools/vise/plugins/vise-luau.asi')
)) {
    $resolvedExcluded = [IO.Path]::GetFullPath($excludedLua)
    if (!$resolvedExcluded.StartsWith(([IO.Path]::GetFullPath($project) + [IO.Path]::DirectorySeparatorChar), [StringComparison]::OrdinalIgnoreCase)) { throw 'Unexpected generated plugin path' }
    if (Test-Path -LiteralPath $resolvedExcluded) { Remove-Item -LiteralPath $resolvedExcluded -Force }
}

$env:PYINSTALLER_CONFIG_DIR = Join-Path $build 'cache'
if (!$Bundle) {
    $Bundle = Join-Path $build 'VISE-0.9.1.zip'
    if (!(Test-Path -LiteralPath $Bundle)) {
        Invoke-WebRequest 'https://github.com/letilav0/VISE/releases/download/v0.9.1/VISE-Runner-Bundle-0.9.1-windows-x64.zip' -OutFile $Bundle
    }
}
$expected = '22237d6acde43eb4e04fc2fcad8d23ce2191569620d764fead37f52ffe84a0b9'
if ((Get-FileHash -LiteralPath $Bundle -Algorithm SHA256).Hash.ToLowerInvariant() -ne $expected) { throw 'VISE bundle checksum mismatch' }
Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = [IO.Compression.ZipFile]::OpenRead($Bundle)
try {
    foreach ($name in @('xinput1_4.dll','vise_core.dll','profiles/1.0.2.1.json','profiles/natives.1.0.2.1.json','plugins/vise-vfs.asi','plugins/vise-textures.asi','licenses/VISE.txt','licenses/Luau.txt')) {
        $entry = $zip.GetEntry('VISE-Runner-Bundle-0.9.1-windows-x64/' + $name)
        if (!$entry) { throw "Missing VISE bundle file: $name" }
        $dest = Join-Path $output ('vise/' + $name)
        New-Item -ItemType Directory -Path (Split-Path $dest -Parent) -Force | Out-Null
        [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $dest, $true)
    }
} finally { $zip.Dispose() }
Copy-Item -LiteralPath (Join-Path $output 'vise/plugins/vise-textures.asi') -Destination (Join-Path $output 'vise-pristine-textures.asi') -Force
& (Join-Path $PSScriptRoot 'build-native-textures.ps1') -Output (Join-Path $output 'vise/plugins/vise-textures.asi')
& (Join-Path $PSScriptRoot 'build-native-vfs.ps1') -Output (Join-Path $output 'vise/plugins/vise-vfs.asi') -Manifest (Join-Path $output 'vfs-runtime.json')
$tool = Join-Path $PSScriptRoot 'mod-tools'
& $Python -B -m unittest discover -s $tool -p 'test_*.py'
if ($LASTEXITCODE -ne 0) { throw 'Texture adapter tests failed' }
& $Python -m PyInstaller --noconfirm --clean --onedir --name openvi-texture-tool --distpath $build --workpath (Join-Path $build 'work') --specpath $build --paths (Join-Path $tool 'vendor/stream-texture') --paths (Join-Path $tool 'vendor/stream-prop') --hidden-import numpy --hidden-import PIL.DdsImagePlugin --add-data ((Join-Path $tool 'vendor') + ';vendor') (Join-Path $tool 'texture_tool.py')
if ($LASTEXITCODE -ne 0) { throw 'Texture converter packaging failed' }
$dest = Join-Path $output 'texture-tool'
New-Item -ItemType Directory -Path $dest -Force | Out-Null
# PyInstaller's --add-data copies the vendor tree, including local Python
# caches. A previous installer build may also have left bytecode in $dest.
function Remove-ConverterBytecode([string]$root) {
    $vendor = Join-Path $root '_internal/vendor'
    if (Test-Path -LiteralPath $vendor) {
        Get-ChildItem -LiteralPath $vendor -Recurse -File -Filter '*.pyc' |
            Where-Object { $_.Directory.Name -eq '__pycache__' } |
            ForEach-Object { Remove-Item -LiteralPath $_.FullName }
    }
}
Remove-ConverterBytecode (Join-Path $build 'openvi-texture-tool')
Remove-ConverterBytecode $dest
Copy-Item -Path (Join-Path $build 'openvi-texture-tool/*') -Destination $dest -Recurse -Force
# Include dependency license metadata rather than relying on the freezer to discover it.
& $Python (Join-Path $tool 'copy_licenses.py') (Join-Path $output 'licenses')
if ($LASTEXITCODE -ne 0) { throw 'Collecting dependency licenses failed' }
Copy-Item -LiteralPath (Join-Path $tool 'vendor/model_geometry/OpenRage-LICENSE.txt') -Destination (Join-Path $output 'licenses/OpenRage.txt') -Force
Copy-Item -LiteralPath (Join-Path $project 'LICENSE') -Destination (Join-Path $output 'licenses/VehicleForge-GPL-3.0.txt') -Force
$oldTest = Join-Path $output 'smoke-test.luau'
if (Test-Path -LiteralPath $oldTest -PathType Leaf) { Remove-Item -LiteralPath $oldTest }
$previousTool = $env:OPENVI_TEXTURE_TOOL
try {
    $env:OPENVI_TEXTURE_TOOL = Join-Path $dest 'openvi-texture-tool.exe'
    & $Python -B -m unittest discover -s $tool -p 'test_*.py'
    if ($LASTEXITCODE -ne 0) { throw 'Packaged texture converter tests failed' }
} finally { $env:OPENVI_TEXTURE_TOOL = $previousTool }
Remove-ConverterBytecode $dest
Write-Output "Prepared VISE 0.9.1 and standalone texture converter in $output"
