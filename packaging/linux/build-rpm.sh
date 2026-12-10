#!/usr/bin/env bash
# Construit le paquet RPM de Capto (Fedora, openSUSE…).
#   packaging/linux/build-rpm.sh <programme> <version>
# Écrit capto-<version>-linux-x86_64.rpm dans le dossier courant.
# Mêmes fichiers que le .deb : /usr/bin/capto, l'entrée du menu et l'icône.
set -euo pipefail
BIN="$1"; VER="$2"
[ -x "$BIN" ] && [ -n "$VER" ] || { echo "usage : $0 <programme> <version>" >&2; exit 1; }
ICI="$(cd "$(dirname "$0")" && pwd)"
RACINE_PROJET="$(cd "$ICI/../.." && pwd)"
T="$(mktemp -d)"
S="$T/sources"; mkdir -p "$S"
install -m 755 "$BIN" "$S/capto"; strip "$S/capto" 2>/dev/null || true
"$BIN" --logo "$S/capto.png"
cp "$ICI/capto.desktop" "$RACINE_PROJET/README.md" "$RACINE_PROJET/LICENSE" "$S/"

# Dépendances par fichier : mêmes chemins sur Fedora et openSUSE, quel que
# soit le nom du paquet qui les fournit. GTK est trouvé tout seul dans le programme.
cat > "$T/capto.spec" <<SPEC
Name:           capto
Version:        ${VER}
Release:        1
Summary:        Capture d'écran, annotations et vidéo
License:        MIT
URL:            https://github.com/Remustgx/capto
Requires:       /usr/bin/ffmpeg /usr/bin/wmctrl /usr/bin/gst-launch-1.0 /usr/bin/curl /usr/bin/setfacl /usr/bin/pkexec
Recommends:     pipewire-gstreamer xdg-desktop-portal python3-gobject gtk3
%global debug_package %{nil}
%global __strip /bin/true

%description
Capture de zone, fenêtre ou écran, éditeur d'annotations (flèches, bulles,
surligneur, flou…), enregistrement vidéo MP4 avec effets, export GIF.
Se met à jour tout seul depuis GitHub.

%install
install -Dm755 %{_sourcedir}/capto %{buildroot}/usr/bin/capto
install -Dm644 %{_sourcedir}/capto.desktop %{buildroot}/usr/share/applications/capto.desktop
install -Dm644 %{_sourcedir}/capto.png %{buildroot}/usr/share/icons/hicolor/256x256/apps/capto.png
install -Dm644 %{_sourcedir}/README.md %{buildroot}/usr/share/doc/capto/README.md
install -Dm644 %{_sourcedir}/LICENSE %{buildroot}/usr/share/licenses/capto/LICENSE

%files
/usr/bin/capto
/usr/share/applications/capto.desktop
/usr/share/icons/hicolor/256x256/apps/capto.png
/usr/share/doc/capto/README.md
/usr/share/licenses/capto/LICENSE

%post
command -v update-desktop-database >/dev/null && update-desktop-database -q /usr/share/applications || true
command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true

%postun
command -v update-desktop-database >/dev/null && update-desktop-database -q /usr/share/applications || true
SPEC

rpmbuild -bb --quiet --target x86_64 \
  --define "_topdir $T/rpm" --define "_sourcedir $S" "$T/capto.spec" >/dev/null
mv "$T"/rpm/RPMS/x86_64/capto-*.rpm "capto-${VER}-linux-x86_64.rpm"
echo "capto-${VER}-linux-x86_64.rpm"
