# package.ps1 -Engine DIR -GStreamer DIR [-Arch x64|arm64] [-Out DIR] : makes DeskLink-setup-ARCH.exe.
# Needs the .NET SDK, Python, Inno Setup 7 and Microsoft's C++ build tools (for the runtime that goes along).
param([Parameter(Mandatory)] [string]$Engine, [Parameter(Mandatory)] [string]$GStreamer,
      [ValidateSet('x64', 'arm64')] [string]$Arch = 'x64', [string]$Out = "$PSScriptRoot\out",
      [string]$Runtime, [string]$Inno = 'iscc', [string]$Python = 'python')
$ErrorActionPreference = 'Stop'
function Run { & $args[0] @($args | Select-Object -Skip 1); if ($LASTEXITCODE) { throw "$($args[0]) ended with $LASTEXITCODE" } }

$stage = "$Out\$Arch"
if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
$engine = (Resolve-Path $Engine).Path.TrimEnd('\') + '\'
# The -p: words are in quotes: PowerShell gives a function an unquoted one in two pieces.
Run dotnet publish "$PSScriptRoot\DeskLink\DeskLink.csproj" -c Release -r "win-$Arch" "-p:Platform=$Arch" "-p:EngineDir=$engine" "-p:PublishReadyToRun=true" "-p:DebugType=none" -o $stage -v q --nologo

if (-not $Runtime) {
    $tools = & "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -latest -products * -property installationPath
    $Runtime = (Get-Item "$tools\VC\Redist\MSVC\*\$Arch\Microsoft.VC*.CRT" | Sort-Object FullName | Select-Object -Last 1).FullName
}
Run $Python "$PSScriptRoot\gstreamer.py" $GStreamer $stage $Runtime
if (-not (Test-Path "$stage\DeskLink.pri")) { throw 'The compiled screens are missing: DeskLink would not start' }
if (-not (Test-Path "$stage\vcruntime140.dll")) { throw 'The C++ runtime is missing: DeskLink would not start on a new Windows' }

$version = ([xml](Get-Content "$PSScriptRoot\DeskLink\DeskLink.csproj")).Project.PropertyGroup.Version | Where-Object { $_ } | Select-Object -First 1
Run $Inno /Qp "/DVersion=$version" "/DArch=$Arch" "/DStage=$stage" "/DOut=$Out" "$PSScriptRoot\DeskLink.iss"
Get-ChildItem "$Out\DeskLink-setup-$Arch.exe" | ForEach-Object { '{0}: {1:N0} MB' -f $_.Name, ($_.Length / 1MB) }
