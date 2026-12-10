#!/usr/bin/env bash
# Construit l'AppImage de Capto : un seul fichier qui marche sur la plupart
# des Linux (glibc 2.35+). ffmpeg, GStreamer et GTK viennent du système.
#   packaging/linux/build-appimage.sh <programme> <version> <appimagetool>
# Écrit capto-<version>-x86_64.AppImage dans le dossier courant.
set -euo pipefail
BIN="$1"; VER="$2"; OUTIL="$3"
[ -x "$BIN" ] && [ -n "$VER" ] && [ -x "$OUTIL" ] || { echo "usage : $0 <programme> <version> <appimagetool>" >&2; exit 1; }
ICI="$(cd "$(dirname "$0")" && pwd)"
D="$(mktemp -d)/Capto.AppDir"
mkdir -p "$D/usr/bin"
install -m 755 "$BIN" "$D/usr/bin/capto"; strip "$D/usr/bin/capto" 2>/dev/null || true
"$BIN" --logo "$D/capto.png"
cp "$ICI/capto.desktop" "$D/capto.desktop"
cat > "$D/AppRun" <<'RUN'
#!/bin/sh
exec "$(dirname "$(readlink -f "$0")")/usr/bin/capto" "$@"
RUN
chmod 755 "$D/AppRun"
SORTIE="capto-${VER}-x86_64.AppImage"
ARCH=x86_64 "$OUTIL" --appimage-extract-and-run -n "$D" "$SORTIE" >/dev/null 2>&1 \
  || ARCH=x86_64 "$OUTIL" -n "$D" "$SORTIE"
chmod 755 "$SORTIE"
echo "$SORTIE"
