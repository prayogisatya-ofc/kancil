; Pemasang Windows. Untuk satu akun, jadi tidak butuh izin admin.
; Dipanggil dari scripts/package.sh dengan -DVERSI, -DISI, dan -DKELUAR.
Unicode true
ManifestDPIAware true
RequestExecutionLevel user
SetCompressor /SOLID lzma
!include "MUI2.nsh"
!include "x64.nsh"
!include "FileFunc.nsh"

Name "Kancil"
OutFile "${KELUAR}"
InstallDir "$LOCALAPPDATA\Programs\Kancil"
InstallDirRegKey HKCU "Software\Kancil" "Folder"
!define LEPAS "Software\Microsoft\Windows\CurrentVersion\Uninstall\Kancil"

VIProductVersion "${VERSI}.0"
VIAddVersionKey /LANG=1057 "ProductName" "Kancil"
VIAddVersionKey /LANG=1057 "FileDescription" "Pemasang Kancil"
VIAddVersionKey /LANG=1057 "ProductVersion" "${VERSI}"
VIAddVersionKey /LANG=1057 "FileVersion" "${VERSI}"
VIAddVersionKey /LANG=1057 "LegalCopyright" "Kontributor Kancil, lisensi MIT"

!define MUI_ICON "..\assets\icons\kancil.ico"
!define MUI_UNICON "..\assets\icons\kancil.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\kancil.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Buka Kancil sekarang"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "Indonesian"

Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_ICONSTOP "Kancil butuh Windows 64-bit." /SD IDOK
    Abort
  ${EndIf}
FunctionEnd

Section "Kancil" utama
  SectionIn RO
  SetOutPath "$INSTDIR"
  ClearErrors
  File "${ISI}\kancil.exe"
  ${If} ${Errors}
    MessageBox MB_ICONSTOP "Kancil masih terbuka. Tutup dulu, lalu jalankan pemasang ini lagi." /SD IDOK
    Abort
  ${EndIf}
  File "${ISI}\LICENSE"
  File "${ISI}\THIRD_PARTY_LICENSES.txt"
  File "${ISI}\user-guide.md"
  WriteUninstaller "$INSTDIR\lepas.exe"
  CreateShortcut "$SMPROGRAMS\Kancil.lnk" "$INSTDIR\kancil.exe"
  WriteRegStr HKCU "Software\Kancil" "Folder" "$INSTDIR"
  WriteRegStr HKCU "${LEPAS}" "DisplayName" "Kancil"
  WriteRegStr HKCU "${LEPAS}" "DisplayVersion" "${VERSI}"
  WriteRegStr HKCU "${LEPAS}" "DisplayIcon" "$INSTDIR\kancil.exe"
  WriteRegStr HKCU "${LEPAS}" "Publisher" "Kontributor Kancil"
  WriteRegStr HKCU "${LEPAS}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${LEPAS}" "UninstallString" '"$INSTDIR\lepas.exe"'
  WriteRegStr HKCU "${LEPAS}" "QuietUninstallString" '"$INSTDIR\lepas.exe" /S'
  WriteRegDWORD HKCU "${LEPAS}" "NoModify" 1
  WriteRegDWORD HKCU "${LEPAS}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${LEPAS}" "EstimatedSize" "$0"
SectionEnd

Section /o "Ikon di Desktop" desktop
  CreateShortcut "$DESKTOP\Kancil.lnk" "$INSTDIR\kancil.exe"
SectionEnd

; Hanya berkas milik Kancil yang dihapus. Collection dan pengaturan tetap ada.
Section "Uninstall"
  Delete "$INSTDIR\kancil.exe"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\THIRD_PARTY_LICENSES.txt"
  Delete "$INSTDIR\user-guide.md"
  Delete "$INSTDIR\lepas.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Kancil.lnk"
  Delete "$DESKTOP\Kancil.lnk"
  DeleteRegKey HKCU "${LEPAS}"
  DeleteRegKey HKCU "Software\Kancil"
SectionEnd
