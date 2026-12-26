param([Parameter(Mandatory=$true)][string]$Compiler)
$ErrorActionPreference='Stop'
$compilerPath=(Resolve-Path -LiteralPath $Compiler).Path
Push-Location "$PSScriptRoot\windows"
try {
  $fx="$env:windir\Microsoft.NET\Framework64\v4.0.30319"
  $options=@('/nologo','/langversion:12','/deterministic+','/optimize+','/unsafe+','/platform:x64','/codepage:65001','/target:winexe','/out:..\CatCursorHome.exe','/win32manifest:app.manifest','/win32icon:paw.ico','/resource:cat.hlsl,cat.hlsl',"/lib:$fx,$fx\WPF",'/r:PresentationCore.dll,PresentationFramework.dll,WindowsBase.dll,System.Xaml.dll,System.Web.Extensions.dll,System.Windows.Forms.dll,System.Drawing.dll,WindowsFormsIntegration.dll')
  foreach($asset in (Get-ChildItem ..\Sounds\*.wav,..\Languages\*.json | Sort-Object Name)){
    $name=if($asset.Extension -eq '.json'){'lang.'+$asset.Name}else{$asset.Name}
    $options+="/resource:$($asset.FullName),$name"
  }
  $files=@('Effects.cs','Follower.cs','FirstRun.cs','Lang.cs','LoginStart.cs','Maths.cs','Model.cs','Native.cs','Overlay.cs','Play.cs','Pose.cs','Program.cs','Renderer.cs','Rig.cs','Sounds.cs','Still.cs','Studio.cs','Style.cs','Toys.cs')
  & $compilerPath @options @files
  if($LASTEXITCODE){throw 'Compilation failed'}
}finally{Pop-Location}
