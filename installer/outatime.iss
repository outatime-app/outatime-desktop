; Outatime installer (Inno Setup 6).
; Build:  iscc /DAppVersion=0.2.0 installer\outatime.iss   (after: cargo build --release)
; Output: installer\Output\Outatime-Setup-<version>.exe

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif

[Setup]
AppId={{CC92B996-6702-4A85-8B50-32894172E5C4}
AppName=Outatime
AppVersion={#AppVersion}
AppPublisher=Outatime
DefaultDirName={autopf}\Outatime
DefaultGroupName=Outatime
DisableProgramGroupPage=yes
; Per-user install: no admin prompt, so in-app updates run silently.
PrivilegesRequired=lowest
OutputDir=Output
OutputBaseFilename=Outatime-Setup-{#AppVersion}
SetupIconFile=..\assets\icon\outatime.ico
UninstallDisplayIcon={app}\outatime-desktop.exe
UninstallDisplayName=Outatime
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
; Drawn by tools\make-installer-images.py, at 100, 150 and 200 %.
WizardImageFile=wizard-side-100.bmp,wizard-side-150.bmp,wizard-side-200.bmp
WizardSmallImageFile=wizard-corner-100.bmp,wizard-corner-150.bmp,wizard-corner-200.bmp
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; Closes a running Outatime before replacing it, and starts it again after a silent update.
CloseApplications=yes
RestartApplications=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "italian"; MessagesFile: "compiler:Languages\Italian.isl"
Name: "spanish"; MessagesFile: "compiler:Languages\Spanish.isl"
Name: "french"; MessagesFile: "compiler:Languages\French.isl"
Name: "german"; MessagesFile: "compiler:Languages\German.isl"

[CustomMessages]
english.DesktopIcon=Create a desktop shortcut
english.AutoStart=Start Outatime with Windows
english.OpenApp=Open Outatime
english.RemoveData=Also remove your settings, signed-in accounts and logs?
italian.DesktopIcon=Crea un collegamento sul desktop
italian.AutoStart=Avvia Outatime con Windows
italian.OpenApp=Apri Outatime
italian.RemoveData=Rimuovere anche impostazioni, account collegati e log?
spanish.DesktopIcon=Crear un acceso directo en el escritorio
spanish.AutoStart=Iniciar Outatime con Windows
spanish.OpenApp=Abrir Outatime
spanish.RemoveData=¿Quitar también los ajustes, las cuentas conectadas y los registros?
french.DesktopIcon=Créer un raccourci sur le Bureau
french.AutoStart=Démarrer Outatime avec Windows
french.OpenApp=Ouvrir Outatime
french.RemoveData=Supprimer aussi les paramètres, les comptes connectés et les journaux ?
german.DesktopIcon=Verknüpfung auf dem Desktop erstellen
german.AutoStart=Outatime mit Windows starten
german.OpenApp=Outatime öffnen
german.RemoveData=Auch Einstellungen, angemeldete Konten und Protokolle entfernen?

[Files]
Source: "..\target\release\outatime-desktop.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Outatime"; Filename: "{app}\outatime-desktop.exe"
Name: "{autodesktop}\Outatime"; Filename: "{app}\outatime-desktop.exe"; Tasks: desktopicon

[Tasks]
Name: "desktopicon"; Description: "{cm:DesktopIcon}"; Flags: unchecked
Name: "autostart"; Description: "{cm:AutoStart}"

[Registry]
; The app keeps this entry in step with its own "Start with Windows" setting; the uninstaller removes it.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "Outatime"; ValueData: """{app}\outatime-desktop.exe"" --minimized"; Flags: uninsdeletevalue; Tasks: autostart

[Run]
; Normal install: offer to open the app. Silent update (started by the app): open Settings with an "updated" note.
Filename: "{app}\outatime-desktop.exe"; Description: "{cm:OpenApp}"; Flags: nowait postinstall skipifsilent
Filename: "{app}\outatime-desktop.exe"; Parameters: "--updated"; Flags: nowait; Check: WizardSilent

[Code]
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  ResultCode: Integer;
begin
  if CurUninstallStep = usUninstall then
  begin
    if MsgBox(CustomMessage('RemoveData'), mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
      Exec(ExpandConstant('{app}\outatime-desktop.exe'), '--cleanup', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  end;
end;