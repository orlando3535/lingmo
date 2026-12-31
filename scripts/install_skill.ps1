param(
    [switch]$SkipBuild
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$skillSrc = Join-Path $root 'skills\product-360-reconstruct'
$dist = Join-Path $root 'dist\win64'
$dest = Join-Path $HOME '.dsh\skills\product-360-reconstruct'

if (-not $SkipBuild) {
    Write-Host 'Building release engine...'
    Push-Location $root
    try {
        cargo build --release
        if ($LASTEXITCODE -ne 0) { throw 'cargo build --release failed' }
    } finally {
        Pop-Location
    }
}

$exe = Join-Path $root 'target\release\lingmo.exe'
if (-not (Test-Path -LiteralPath $exe)) {
    throw "Engine binary not found: $exe. Run without -SkipBuild first."
}

if (Test-Path -LiteralPath $dist) {
    Remove-Item -LiteralPath $dist -Recurse -Force
}
New-Item -ItemType Directory -Force -Path $dist | Out-Null
Copy-Item -LiteralPath $exe -Destination $dist -Force

$ucrt = 'C:\msys64\ucrt64\bin'
foreach ($dll in @('libstdc++-6.dll', 'libgcc_s_seh-1.dll', 'libwinpthread-1.dll')) {
    $source = Join-Path $ucrt $dll
    if (-not (Test-Path -LiteralPath $source)) {
        throw "Missing runtime DLL '$source'. Install MSYS2 UCRT64 GCC first."
    }
    Copy-Item -LiteralPath $source -Destination $dist -Force
}
foreach ($item in @('lib', 'docs', 'examples', 'licenses')) {
    Copy-Item -Recurse -Force (Join-Path $root $item) (Join-Path $dist $item)
}
Copy-Item -LiteralPath (Join-Path $root 'README.md') -Destination $dist -Force
Copy-Item -LiteralPath (Join-Path $root 'LICENSE') -Destination $dist -Force
Copy-Item -LiteralPath (Join-Path $root 'THIRD_PARTY_NOTICES.md') -Destination $dist -Force

New-Item -ItemType Directory -Force -Path $dest | Out-Null
Copy-Item -LiteralPath (Join-Path $skillSrc 'SKILL.md') -Destination $dest -Force
if (Test-Path -LiteralPath (Join-Path $skillSrc 'README.md')) {
    Copy-Item -LiteralPath (Join-Path $skillSrc 'README.md') -Destination $dest -Force
}
Copy-Item -Recurse -Force (Join-Path $skillSrc 'scripts\*') (Join-Path $dest 'scripts')

$engineDir = Join-Path $dest 'engine'
if (Test-Path -LiteralPath $engineDir) {
    Remove-Item -LiteralPath $engineDir -Recurse -Force
}
New-Item -ItemType Directory -Force -Path $engineDir | Out-Null
Copy-Item -Recurse -Force (Join-Path $dist '*') $engineDir

Write-Host "Skill installed: $dest"
Write-Host "Engine: $engineDir\lingmo.exe"
Write-Host "Tip: reload/restart the skill catalog if a running session cannot see the new skill yet."
