param([Parameter(Mandatory=$true)][string]$Output, [Parameter(Mandatory=$true)][string]$Manifest)
$ErrorActionPreference='Stop'
$project=Split-Path $PSScriptRoot -Parent
$native=Join-Path $PSScriptRoot 'mod-tools/native-vfs'
$build=Join-Path $project 'target/native-vfs'
New-Item -ItemType Directory -Force -Path $build | Out-Null
if(!(Get-Command cl.exe -ErrorAction SilentlyContinue)) {
 $vswhere=Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio/Installer/vswhere.exe'
 $vs=& $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
 if(!$vs){throw 'Visual Studio C++ desktop tools are required to build the streaming adapter.'}
 Import-Module (Join-Path $vs 'Common7/Tools/Microsoft.VisualStudio.DevShell.dll')
 Enter-VsDevShell -VsInstallPath $vs -SkipAutomaticLocation -DevCmdArguments '-arch=x64 -host_arch=x64' | Out-Null
}
Push-Location -LiteralPath $build
try {
 $flags=@('/nologo','/std:c++20','/EHsc','/MT','/O2','/W4','/WX','/permissive-','/utf-8','/Brepro','/DUNICODE','/D_UNICODE','/DWIN32_LEAN_AND_MEAN','/DNOMINMAX')
 foreach($p in @('include','vendor/sdk/include','vendor/core/include','vendor/core/src','vendor/vfs/include','vendor/vfs/src')){$flags+=('/I'+(Join-Path $native $p))}
 $files=@('plugin_entry.cpp','native_probe_1021.cpp','fidevice_hook.cpp','stream_hook.cpp')|ForEach-Object {Join-Path $native ('vendor/vfs/src/'+$_)}
 $files+=@('call_hook.cpp','hook_memory.cpp','thread_suspend.cpp')|ForEach-Object {Join-Path $native ('vendor/core/src/'+$_)}
 New-Item -ItemType Directory -Force -Path (Split-Path $Output -Parent) | Out-Null
 & cl.exe @flags /LD @files /link /INCREMENTAL:NO psapi.lib ('/OUT:'+$Output)
 if($LASTEXITCODE -ne 0){throw 'Streaming adapter build failed'}
 foreach($test in @(@('vendor/vfs/tests/vfs_tests.cpp','vfs_tests'),@('tests/dependency_handle_tests.cpp','dependency_handle_tests'),@('tests/compat_smoke.cpp','compat_smoke'))) {
  & cl.exe @flags (Join-Path $native $test[0]) ('/Fe:'+ $test[1]+'.exe') /link /INCREMENTAL:NO
  if($LASTEXITCODE -ne 0){throw ('Streaming test build failed: '+$test[1])}
  if($test[1] -eq 'compat_smoke'){& (Join-Path $build ($test[1]+'.exe')) $Output}
  else{& (Join-Path $build ($test[1]+'.exe'))}
  if($LASTEXITCODE -ne 0){throw ('Streaming test failed: '+$test[1])}
 }
 $policy=@{schemaVersion=1;stockDependencyVersion=1;bundledSha256=(Get-FileHash -LiteralPath $Output).Hash.ToLowerInvariant();compatibleSha256=@('826832550f6faf96b4b41ddcae5b12d73436cc982ea0ce0e21bd3f5f12d0d709');upgradeSha256=@('f4633f336bf7ff25228889c2fca949cdbA09b54b91fd0eb1a42e9e872da68a08'.ToLowerInvariant(),'698bf422c8329a0dd3ceaa7cbfea9e4f29d3ea09b8fdd86d507eda27571e5f0b')}
 [IO.File]::WriteAllText($Manifest,($policy|ConvertTo-Json -Depth 5),[Text.UTF8Encoding]::new($false))
} finally {Pop-Location}
