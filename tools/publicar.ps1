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

git push; if ($LASTEXITCODE) { throw 'Fallo git push' }
# Misma credencial de GitHub que usa git push (Git Credential Manager).
$token = ("protocol=https`nhost=github.com`n`n" | git credential fill | Where-Object { $_ -like 'password=*' }) -replace '^password=', ''
if (-not $token) { throw 'No hay credencial de GitHub guardada en git' }
[Net.ServicePointManager]::SecurityProtocol = 'Tls12'
$h = @{ Authorization = "Bearer $token"; Accept = 'application/vnd.github+json'; 'User-Agent' = 'valid-form-3800-publicar' }
$body = @{ tag_name = "v$version"; target_commitish = (git rev-parse HEAD); name = "v$version"; generate_release_notes = $true } | ConvertTo-Json
$rel = Invoke-RestMethod -Method Post "https://api.github.com/repos/$repo/releases" -Headers $h -Body $body -ContentType 'application/json'
try {
    Invoke-RestMethod -Method Post "https://uploads.github.com/repos/$repo/releases/$($rel.id)/assets?name=valid-form-3800-setup.exe" -Headers $h -InFile $setup -ContentType 'application/octet-stream' | Out-Null
} catch {
    # Sin instalador la Release no sirve a las apps: se borra para poder reintentar con la misma version.
    Invoke-RestMethod -Method Delete "https://api.github.com/repos/$repo/releases/$($rel.id)" -Headers $h | Out-Null
    Invoke-RestMethod -Method Delete "https://api.github.com/repos/$repo/git/refs/tags/v$version" -Headers $h | Out-Null
    throw "Fallo la subida del instalador: $_"
}
Write-Host "Publicada: $($rel.html_url)"
