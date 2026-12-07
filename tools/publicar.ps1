# Compila, arma el instalador y lo publica como Release de GitHub.
# Antes: subir "version" en Cargo.toml (p. ej. 0.1.0 -> 0.1.1). Las apps instaladas ven la Release y ofrecen actualizar.
# Uso: powershell -ExecutionPolicy Bypass -File tools\publicar.ps1 [-SoloInstalador]
param([switch]$SoloInstalador)
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot)

$version = (Select-String -Path Cargo.toml -Pattern '^version\s*=\s*"(.+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
Write-Host "Versión $version"

cargo test --release; if ($LASTEXITCODE) { throw 'Fallaron las pruebas' }
cargo build --release; if ($LASTEXITCODE) { throw 'Falló la compilación' }

$iscc = @("$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe", "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe") | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw 'Falta Inno Setup: winget install JRSoftware.InnoSetup' }
& $iscc /Q "/DVersion=$version" instalador\valid-form-3800.iss; if ($LASTEXITCODE) { throw 'Falló Inno Setup' }
$setup = 'target\instalador\valid-form-3800-setup.exe'
Write-Host "Instalador: $setup"
if ($SoloInstalador) { return }

if (-not (Get-Command gh -ErrorAction SilentlyContinue)) {
    Write-Host "Sin GitHub CLI. Publique a mano: GitHub > Releases > Draft a new release, etiqueta v$version, adjunte $setup."
    return
}
if (git status --porcelain) { throw 'Hay cambios sin commit: haga commit antes de publicar' }
git push; if ($LASTEXITCODE) { throw 'Falló git push' }
gh release create "v$version" $setup --title "v$version" --generate-notes; if ($LASTEXITCODE) { throw 'Falló gh release' }
Write-Host "Publicada v$version"
