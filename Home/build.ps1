param(
    [Parameter(Mandatory = $true)][string]$Compiler,
    [string]$Cargo = "cargo"
)
$ErrorActionPreference = 'Stop'
$compilerPath = (Resolve-Path -LiteralPath $Compiler).Path
$homeDir = $PSScriptRoot
$assetsDir = Join-Path $homeDir 'assets'
New-Item -ItemType Directory -Force -Path $assetsDir | Out-Null

# 1. Precompile HLSL shaders (vs_4_0, ps_4_0) via system d3dcompiler_47.dll
$shaderTool = Join-Path $assetsDir 'CompileShaders.exe'
try {
    & $compilerPath /nologo /langversion:12 /unsafe+ /platform:x64 /target:exe "/out:$shaderTool" (Join-Path $homeDir 'windows\CompileShaders.cs')
    if ($LASTEXITCODE) { throw 'Shader compiler build failed' }
    & $shaderTool (Join-Path $homeDir 'windows\cat.hlsl') $assetsDir
    if ($LASTEXITCODE) { throw 'Shader compilation failed' }
} finally {
    if (Test-Path -LiteralPath $shaderTool) { Remove-Item -LiteralPath $shaderTool -Force }
}

# 2. Build embedded C# WPF settings editor
& (Join-Path $homeDir 'editor\build-editor.ps1') -Compiler $compilerPath

# 3. Build single-EXE Rust Core (embeds precompiled shaders, languages, icon, manifest, and CatCursorEditor.exe)
Push-Location (Join-Path $homeDir 'rust')
try {
    & $Cargo build --release --features production --bin CatCursorHomeRust
    if ($LASTEXITCODE) { throw 'Rust Core build failed' }
} finally {
    Pop-Location
}

Copy-Item (Join-Path $homeDir 'rust\target\release\CatCursorHomeRust.exe') (Join-Path $homeDir 'CatCursorHome.exe') -Force
Write-Host "Built $(Join-Path $homeDir 'CatCursorHome.exe') successfully."
