; Instalador do Kitsune. Compile antes com `cargo build --release` e depois:
;   ISCC /DAppVersion=0.4.0 installer\kitsune.iss
#ifndef AppVersion
  #error Informe a versão com /DAppVersion=x.y.z
#endif

[Setup]
AppId={{6E1F0C52-3B7D-4D0A-9C55-8A4B7F2E91D3}
AppName=Kitsune
AppVersion={#AppVersion}
AppPublisher=Marc0zDev
AppPublisherURL=https://github.com/Marc0zDev/Kitsune-App
; Pasta do usuário: o app grava a configuração e as skins ao lado dos executáveis.
DefaultDirName={localappdata}\Programs\Kitsune
PrivilegesRequired=lowest
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.22000
SetupIconFile=kitsune.ico
UninstallDisplayIcon={app}\kitsune.ico
OutputDir=..\dist
OutputBaseFilename=Kitsune-Setup-{#AppVersion}
SolidCompression=yes
WizardStyle=modern

[Languages]
Name: "ptbr"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "..\target\release\config-ui.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\release\wallpaper-daemon.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "kitsune.ico"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Kitsune"; Filename: "{app}\config-ui.exe"; IconFilename: "{app}\kitsune.ico"
Name: "{autodesktop}\Kitsune"; Filename: "{app}\config-ui.exe"; IconFilename: "{app}\kitsune.ico"; Tasks: desktopicon

[Run]
Filename: "{app}\config-ui.exe"; Description: "{cm:LaunchProgram,Kitsune}"; Flags: nowait postinstall skipifsilent
; A atualização feita pelo app fecha tudo e precisa devolver como estava.
Filename: "{app}\wallpaper-daemon.exe"; Flags: nowait; Check: DaemonWasRunning
Filename: "{app}\config-ui.exe"; Flags: nowait; Check: ShouldReopen

; A configuração e as skins ficam, para uma reinstalação encontrar tudo.
[UninstallDelete]
Type: files; Name: "{app}\daemon.log"
Type: files; Name: "{app}\lock-screen.png"

[Code]
var
  WasRunning: Boolean;

function DaemonWasRunning: Boolean;
begin
  Result := WasRunning;
end;

function ShouldReopen: Boolean;
begin
  Result := ExpandConstant('{param:REABRIR|0}') = '1';
end;

{ Pede ao daemon para sair, o que também devolve a barra de tarefas ao normal. }
function StopDaemon: Boolean;
var
  Tries: Integer;
begin
  PostMessage(FindWindowByClassName('Kitsune.Daemon'), 16 { WM_CLOSE }, 0, 0);
  for Tries := 1 to 50 do
  begin
    if not CheckForMutexes('Local\Kitsune.Daemon') then
      Break;
    Sleep(100);
  end;
  Result := not CheckForMutexes('Local\Kitsune.Daemon');
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  WasRunning := CheckForMutexes('Local\Kitsune.Daemon');
  if not StopDaemon then
    Result := 'Feche o Kitsune pelo ícone na bandeja e tente de novo.';
end;

function InitializeUninstall: Boolean;
begin
  Result := StopDaemon;
  if not Result then
    SuppressibleMsgBox('Feche o Kitsune pelo ícone na bandeja e tente de novo.', mbError, MB_OK, IDOK);
end;
