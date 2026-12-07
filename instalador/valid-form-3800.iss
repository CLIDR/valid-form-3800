; Instalador por usuario (sin permisos de administrador): así la app puede actualizarse sola.
; Se compila con tools/publicar.ps1, que pasa la versión de Cargo.toml: ISCC /DVersion=x.y.z
#ifndef Version
  #define Version "0.0.0"
#endif
#define Exe "valid-form-3800.exe"

[Setup]
; No cambiar AppId: es lo que identifica la instalación existente al actualizar.
AppId={{FC6EB16C-D33E-4BED-82A5-53D719DD4F9B}
AppName=valid-form-3800
AppVersion={#Version}
AppVerName=valid-form-3800 {#Version}
AppPublisher=Clider
DefaultDirName={autopf}\valid-form-3800
DisableProgramGroupPage=yes
DisableDirPage=auto
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\target\instalador
OutputBaseFilename=valid-form-3800-setup
SetupIconFile=..\assets\app.ico
UninstallDisplayIcon={app}\{#Exe}
WizardStyle=modern
Compression=lzma2
SolidCompression=yes
; Cierra la app si sigue abierta al actualizar.
CloseApplications=force

[Languages]
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"

[Tasks]
Name: "escritorio"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "..\target\release\{#Exe}"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\valid-form-3800"; Filename: "{app}\{#Exe}"
Name: "{autodesktop}\valid-form-3800"; Filename: "{app}\{#Exe}"; Tasks: escritorio

[Run]
; Instalación normal: casilla "Ejecutar" al final. Actualización (silenciosa): reabre la app sola.
Filename: "{app}\{#Exe}"; Description: "{cm:LaunchProgram,valid-form-3800}"; Flags: nowait postinstall skipifsilent
Filename: "{app}\{#Exe}"; Flags: nowait skipifnotsilent
