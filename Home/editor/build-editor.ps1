param(
    [Parameter(Mandatory = $true)][string]$Compiler,
    [string]$OutExe = "..\CatCursorEditor.exe"
)
$ErrorActionPreference = 'Stop'
$compilerPath = (Resolve-Path -LiteralPath $Compiler).Path
$assetsDir = (Resolve-Path "$PSScriptRoot\..\assets").Path
$langsDir = (Resolve-Path "$PSScriptRoot\..\Languages").Path
Push-Location "$PSScriptRoot\src"
try {
    $fx = "$env:windir\Microsoft.NET\Framework64\v4.0.30319"
    $options = @(
        '/nologo', '/langversion:12', '/deterministic+', '/optimize+', '/unsafe+', '/platform:x64',
        '/codepage:65001', '/target:winexe', "/out:$OutExe",
        '/win32manifest:app.manifest', '/win32icon:paw.ico',
        "/resource:$assetsDir\vs.cso,vs.cso",
        "/resource:$assetsDir\fs.cso,fs.cso",
        "/lib:$fx,$fx\WPF",
        '/r:PresentationCore.dll,PresentationFramework.dll,WindowsBase.dll,System.Xaml.dll,System.Web.Extensions.dll,System.Windows.Forms.dll,System.Drawing.dll,WindowsFormsIntegration.dll'
    )
    foreach ($asset in (Get-ChildItem "$langsDir\*.json" | Sort-Object Name)) {
        $options += "/resource:$($asset.FullName),lang.$($asset.Name)"
    }
    $files = @(
        'EditorProgram.cs', 'Effects.cs', 'FirstRun.cs', 'Follower.cs', 'Lang.cs', 'LoginStart.cs',
        'Maths.cs', 'Model.cs', 'Native.cs', 'Play.cs', 'Pose.cs',
        'Renderer.cs', 'Rig.cs', 'Still.cs', 'Studio.cs', 'Style.cs', 'Toys.cs'
    )
    & $compilerPath @options @files
    if ($LASTEXITCODE) { throw 'CatCursorEditor compilation failed' }
} finally {
    Pop-Location
}
