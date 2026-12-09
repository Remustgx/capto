#!/usr/bin/env bash
# Construit la version Windows de Capto depuis Ubuntu : ./construire-windows.sh
# Résultat : Capto-<version>-installeur.exe (à copier sur le PC Windows).
set -euo pipefail
cd "$(dirname "$0")"

VERSION=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
CIBLE=x86_64-pc-windows-gnu
PAQUET=target/windows/paquet
FFMPEG_ZIP=target/windows/ffmpeg-essentials.zip

echo "▶ Outils nécessaires (une seule fois)…"
manque=()
command -v x86_64-w64-mingw32-gcc >/dev/null || manque+=(mingw-w64)
command -v makensis >/dev/null || manque+=(nsis)
command -v unzip >/dev/null || manque+=(unzip)
command -v curl >/dev/null || manque+=(curl)
if [ ${#manque[@]} -gt 0 ]; then
    sudo apt install -y "${manque[@]}"
fi
rustup target add "$CIBLE" >/dev/null

echo "▶ Compilation de Capto ${VERSION} pour Windows…"
cargo build --release --target "$CIBLE"

echo "▶ Préparation du paquet…"
rm -rf "$PAQUET"
mkdir -p "$PAQUET"
cp "target/$CIBLE/release/capto.exe" "$PAQUET/"

# Icône : le logo de Capto (version Ubuntu) converti en .ico par ffmpeg.
[ -x target/release/capto ] || cargo build --release
target/release/capto --logo target/windows/logo.png
ffmpeg -v error -y -i target/windows/logo.png -vf scale=256:256 "$PAQUET/capto.ico"

# ffmpeg pour Windows (build « essentials » de gyan.dev), téléchargé une fois.
if [ ! -f "$FFMPEG_ZIP" ]; then
    echo "▶ Téléchargement de ffmpeg pour Windows (≈ 100 Mo, une seule fois)…"
    curl -L --fail -o "$FFMPEG_ZIP" \
        https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip
fi
rm -rf target/windows/ffmpeg && mkdir -p target/windows/ffmpeg
unzip -q -o "$FFMPEG_ZIP" -d target/windows/ffmpeg
for outil in ffmpeg ffprobe ffplay; do
    find target/windows/ffmpeg -name "$outil.exe" -exec cp {} "$PAQUET/" \;
done
find target/windows/ffmpeg -iname "LICENSE*" -exec cp {} "$PAQUET/LICENCE-ffmpeg.txt" \; -quit

echo "▶ Construction de l'installeur…"
makensis -V2 -DVERSION="$VERSION" -DSOURCE="../$PAQUET" windows/capto.nsi
echo "✔ Capto-${VERSION}-installeur.exe est prêt."
echo "  Copie-le sur le PC Windows et double-clique dessus."
