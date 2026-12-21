param([Parameter(Mandatory=$true)][string]$Output)
$ErrorActionPreference = 'Stop'
$project = Split-Path $PSScriptRoot -Parent
$native = Join-Path $PSScriptRoot 'mod-tools/native-textures'
$build = Join-Path $project 'target/native-textures'
New-Item -ItemType Directory -Path $build -Force | Out-Null
if (!(Get-Command cl.exe -ErrorAction SilentlyContinue)) {
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio/Installer/vswhere.exe'
    $vs = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    if (!$vs) { throw 'Install the Visual Studio C++ desktop build tools to build the VISE texture adapter.' }
    Import-Module (Join-Path $vs 'Common7/Tools/Microsoft.VisualStudio.DevShell.dll')
    Enter-VsDevShell -VsInstallPath $vs -SkipAutomaticLocation -DevCmdArguments '-arch=x64 -host_arch=x64' | Out-Null
}
Push-Location -LiteralPath $build
try {
    $flags=@('/nologo','/std:c++20','/O2','/MT','/EHsc','/W4','/WX','/permissive-','/utf-8','/Brepro',('/I'+(Join-Path $native 'include')),('/I'+(Join-Path $native 'src')))
    $source=@('plugin_entry.cpp','dgtex.cpp','planner.cpp','pool_io.cpp','runtime.cpp') | ForEach-Object {Join-Path $native ('src/'+$_)}
    New-Item -ItemType Directory -Path (Split-Path $Output) -Force | Out-Null
    & cl.exe @flags /LD @source /link ('/OUT:'+$Output)
    if ($LASTEXITCODE -ne 0) { throw 'Native texture adapter build failed' }
    & cl.exe @flags (Join-Path $native 'tests/path_config_tests.cpp') /Fe:path_config_tests.exe
    if ($LASTEXITCODE -ne 0) { throw 'Path configuration test build failed' }
    & (Join-Path $build 'path_config_tests.exe') (Join-Path $build 'fixtures')
    if ($LASTEXITCODE -ne 0) { throw 'Path configuration tests failed' }
    & cl.exe @flags (Join-Path $native 'tests/texture_tests.cpp') (Join-Path $native 'src/dgtex.cpp') (Join-Path $native 'src/planner.cpp') (Join-Path $native 'src/pool_io.cpp') /Fe:texture_tests.exe
    if ($LASTEXITCODE -ne 0) { throw 'Native texture test build failed' }
    & (Join-Path $build 'texture_tests.exe')
    if ($LASTEXITCODE -ne 0) { throw 'Native texture tests failed' }
    & cl.exe @flags (Join-Path $native 'tests/standby_tests.cpp') (Join-Path $native 'src/runtime.cpp') (Join-Path $native 'src/dgtex.cpp') (Join-Path $native 'src/planner.cpp') (Join-Path $native 'src/pool_io.cpp') /Fe:standby_tests.exe
    if ($LASTEXITCODE -ne 0) { throw 'Standby test build failed' }
    & (Join-Path $build 'standby_tests.exe') (Join-Path $build 'fixtures')
    if ($LASTEXITCODE -ne 0) { throw 'Standby tests failed' }
} finally {Pop-Location}
