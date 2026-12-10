#!/usr/bin/env bash
# Construit le paquet Ubuntu de Capto.
#   packaging/linux/build-deb.sh <programme> <version>
# Écrit capto_<version>_amd64.deb dans le dossier courant.
# Installe : /usr/bin/capto, l'entrée du menu et l'icône.
set -euo pipefail
BIN="$1"; VER="$2"; ARCH=amd64
[ -x "$BIN" ] && [ -n "$VER" ] || { echo "usage : $0 <programme> <version>" >&2; exit 1; }
ICI="$(cd "$(dirname "$0")" && pwd)"
RACINE_PROJET="$(cd "$ICI/../.." && pwd)"
PAQUET="capto_${VER}_${ARCH}"
R="$(mktemp -d)/$PAQUET"

mkdir -p "$R/DEBIAN" "$R/usr/bin" "$R/usr/share/applications" \
         "$R/usr/share/icons/hicolor/256x256/apps" "$R/usr/share/doc/capto"
install -m 755 "$BIN" "$R/usr/bin/capto"
strip "$R/usr/bin/capto" 2>/dev/null || true
"$BIN" --logo "$R/usr/share/icons/hicolor/256x256/apps/capto.png"
install -m 644 "$RACINE_PROJET/README.md" "$R/usr/share/doc/capto/README.md"
install -m 644 "$RACINE_PROJET/LICENSE" "$R/usr/share/doc/capto/copyright"
install -m 644 "$ICI/capto.desktop" "$R/usr/share/applications/capto.desktop"
# Aucun fichier modifiable par le groupe (l'umask de construction peut être 002).
chmod -R u=rwX,go=rX "$R"

TAILLE=$(du -sk "$R/usr" | cut -f1)
cat > "$R/DEBIAN/control" <<CONTROL
Package: capto
Version: ${VER}
Section: graphics
Priority: optional
Architecture: ${ARCH}
Installed-Size: ${TAILLE}
Depends: wmctrl, ffmpeg, gstreamer1.0-tools, gstreamer1.0-pipewire, xdg-desktop-portal-gnome | xdg-desktop-portal, libgtk-3-0 | libgtk-3-0t64, acl, curl, pkexec | policykit-1
Recommends: gnome-session-canberra, pulseaudio-utils, python3-gi, gir1.2-gtk-3.0
Maintainer: Capto <https://github.com/Remustgx/capto>
Homepage: https://github.com/Remustgx/capto
Description: Capture d'écran façon Screenpresso
 Widget toujours à l'écran, capture de zone, fenêtre ou écran, éditeur
 d'annotations (flèches, bulles, surligneur, flou…), enregistrement vidéo
 MP4 avec effets (clics, clavier, roulette, projecteur, webcam), export GIF.
 Se met à jour tout seul depuis GitHub.
CONTROL

# Menus et icônes rafraîchis après installation / désinstallation.
cat > "$R/DEBIAN/postinst" <<'SCRIPT'
#!/bin/sh
set -e
command -v update-desktop-database >/dev/null && update-desktop-database -q /usr/share/applications || true
command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true
exit 0
SCRIPT
cp "$R/DEBIAN/postinst" "$R/DEBIAN/postrm"
chmod 755 "$R/DEBIAN/postinst" "$R/DEBIAN/postrm"

fakeroot dpkg-deb --build --root-owner-group "$R" "$PAQUET.deb" >/dev/null 2>&1 \
  || dpkg-deb --build --root-owner-group "$R" "$PAQUET.deb" >/dev/null
echo "$PAQUET.deb"
