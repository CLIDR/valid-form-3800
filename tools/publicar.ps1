# Compila, arma el instalador y lo publica como Release de GitHub.
# Antes: subir "version" en Cargo.toml (p. ej. 0.1.0 -> 0.1.1) y hacer commit.
# Las apps instaladas ven la Release y ofrecen actualizar.
# Uso: powershell -ExecutionPolicy Bypass -File tools\publicar.ps1 [-SoloInstalador]
# (Mensajes sin tildes: PowerShell 5.1 lee los .ps1 sin BOM como ANSI.)
param([switch]$SoloInstalador)
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot)
$repo = 'CLIDR/valid-form-3800'

$version = (Select-String -Path Cargo.toml -Pattern '^version\s*=\s*"(.+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
Write-Host "Version $version"
if (-not $SoloInstalador -and (git status --porcelain)) { throw 'Hay cambios sin commit: haga commit antes de publicar' }

cargo test --release; if ($LASTEXITCODE) { throw 'Fallaron las pruebas' }
cargo build --release; if ($LASTEXITCODE) { throw 'Fallo la compilacion' }

$iscc = @("$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe", "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe") | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw 'Falta Inno Setup: winget install JRSoftware.InnoSetup' }
& $iscc /Q "/DVersion=$version" instalador\valid-form-3800.iss; if ($LASTEXITCODE) { throw 'Fallo Inno Setup' }
$setup = Resolve-Path 'target\instalador\valid-form-3800-setup.exe'
Write-Host "Instalador: $setup"
if ($SoloInstalador) { return }

# PATH del usuario recargado: winget agrega gh ahí y una consola ya abierta no lo ve.
$env:Path += ';' + [Environment]::GetEnvironmentVariable('Path', 'User')
$gh = (Get-Command gh -ErrorAction SilentlyContinue).Source
if (-not $gh) { throw 'Falta GitHub CLI: winget install GitHub.cli, luego gh auth login' }
& $gh auth status *> $null; if ($LASTEXITCODE) { throw 'Inicie sesion una vez con: gh auth login' }
git push; if ($LASTEXITCODE) { throw 'Fallo git push' }
# El instalador sube en la misma llamada: no queda una Release sin instalador.
& $gh release create "v$version" $setup --repo $repo --target (git rev-parse HEAD) --title "v$version" --generate-notes
if ($LASTEXITCODE) { throw 'Fallo gh release create' }
Write-Host "Publicada v$version"
