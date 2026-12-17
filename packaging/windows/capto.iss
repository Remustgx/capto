; Installeur Windows de Capto (Inno Setup), construit par GitHub Actions :
;   iscc /DVersion=0.9.0 /DSrc=paquet packaging\windows\capto.iss
; Installé pour l'utilisateur, sans droits administrateur :
; %LOCALAPPDATA%\Programs\Capto. Le dossier reste modifiable par
; l'utilisateur, ce qui permet la mise à jour depuis Capto.

#ifndef Version
  #define Version "0.0.0"
#endif
#ifndef Src
  #define Src "paquet"
#endif

[Setup]
; Fixe : Windows reconnaît le même programme d'une version à l'autre
; (mise à jour sur place, une seule entrée de désinstallation).
AppId={{B5B0355A-0849-4CB4-B629-B39D294630CE}
AppName=Capto
AppVersion={#Version}
AppVerName=Capto {#Version}
AppPublisher=Capto
AppPublisherURL=https://github.com/Remustgx/capto
AppSupportURL=https://github.com/Remustgx/capto/issues
DefaultDirName={localappdata}\Programs\Capto
DefaultGroupName=Capto
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=.
OutputBaseFilename=capto-{#Version}-windows-x86_64-setup
SetupIconFile={#Src}\capto.ico
UninstallDisplayIcon={app}\capto.ico
UninstallDisplayName=Capto
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
; Un Capto ouvert est fermé avant de remplacer les fichiers.
CloseApplications=yes

[Languages]
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#Src}\capto.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Src}\capto.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Src}\ffmpeg.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Src}\ffprobe.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Src}\ffplay.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Src}\LICENCE-ffmpeg.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; DestName: "LICENCE.txt"; Flags: ignoreversion

[Icons]
Name: "{group}\Capto"; Filename: "{app}\capto.exe"; Parameters: "--principale"; IconFilename: "{app}\capto.ico"
Name: "{group}\{cm:UninstallProgram,Capto}"; Filename: "{uninstallexe}"
Name: "{userdesktop}\Capto"; Filename: "{app}\capto.exe"; Parameters: "--principale"; IconFilename: "{app}\capto.ico"; Tasks: desktopicon

[Registry]
; « Démarrer avec Windows » est réglé par Capto lui-même : retiré à la désinstallation.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "Capto"; Flags: dontcreatekey uninsdeletevalue

[Run]
Filename: "{app}\capto.exe"; Parameters: "--principale"; Description: "{cm:LaunchProgram,Capto}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
; Laissé par la mise à jour depuis Capto (l'ancien programme renommé pendant qu'il tournait).
Type: files; Name: "{app}\capto.ancien.exe"
; Les captures et vidéos de l'utilisateur ne sont jamais supprimées.
