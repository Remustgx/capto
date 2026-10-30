#!/usr/bin/env bash
# Construit le paquet Capto pour Ubuntu : ./construire-deb.sh
# Résultat : capto_<version>_<arch>.deb (double-clic pour l'installer,
# ou : sudo apt install ./capto_*.deb)
set -euo pipefail
cd "$(dirname "$0")"

VERSION=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
ARCH=$(dpkg --print-architecture)
PAQUET="capto_${VERSION}_${ARCH}"
RACINE="target/deb/${PAQUET}"

echo "▶ Compilation de Capto ${VERSION}…"
cargo build --release

echo "▶ Préparation du paquet…"
rm -rf "$RACINE"
mkdir -p "$RACINE/DEBIAN" \
         "$RACINE/usr/bin" \
         "$RACINE/usr/share/applications" \
         "$RACINE/usr/share/icons/hicolor/256x256/apps" \
         "$RACINE/usr/share/doc/capto"

install -m 755 target/release/capto "$RACINE/usr/bin/capto"
strip "$RACINE/usr/bin/capto" 2>/dev/null || true
target/release/capto --logo "$RACINE/usr/share/icons/hicolor/256x256/apps/capto.png"
install -m 644 README.md "$RACINE/usr/share/doc/capto/README.md"

cat > "$RACINE/usr/share/applications/capto.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Capto
Comment=Capture d'écran, annotations et vidéo
Exec=capto --principale
Icon=capto
Terminal=false
Categories=Graphics;Utility;
Keywords=capture;screenshot;écran;vidéo;gif;
StartupWMClass=capto
StartupNotify=false
DESKTOP

TAILLE=$(du -sk "$RACINE/usr" | cut -f1)
cat > "$RACINE/DEBIAN/control" <<CONTROL
Package: capto
Version: ${VERSION}
Section: graphics
Priority: optional
Architecture: ${ARCH}
Installed-Size: ${TAILLE}
Depends: wmctrl, ffmpeg, gstreamer1.0-tools, gstreamer1.0-pipewire, xdg-desktop-portal-gnome | xdg-desktop-portal, libgtk-3-0 | libgtk-3-0t64, acl
Recommends: gnome-session-canberra, pulseaudio-utils
Maintainer: Rémi <remustgx@gmail.com>
Description: Capture d'écran façon Screenpresso
 Widget toujours à l'écran, capture de zone, fenêtre ou écran, éditeur
 d'annotations (flèches, bulles, surligneur, flou…), enregistrement vidéo
 MP4 avec effets (clics, clavier, roulette, projecteur, webcam), export GIF.
CONTROL

# Mise à jour des menus et des icônes après installation / désinstallation.
for script in postinst postrm; do
cat > "$RACINE/DEBIAN/$script" <<'SCRIPT'
#!/bin/sh
set -e
command -v update-desktop-database >/dev/null && update-desktop-database -q /usr/share/applications || true
command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -q -t /usr/share/icons/hicolor || true
exit 0
SCRIPT
chmod 755 "$RACINE/DEBIAN/$script"
done

echo "▶ Construction du .deb…"
dpkg-deb --build --root-owner-group "$RACINE" "${PAQUET}.deb" >/dev/null
echo "✔ ${PAQUET}.deb est prêt."
echo "  Installer : sudo apt install ./${PAQUET}.deb"
