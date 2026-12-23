# Capto

[English version](README.md) · [Signaler un bug](https://github.com/Remustgx/capto/issues/new?template=bug_report.yml) · [Proposer une idée](https://github.com/Remustgx/capto/issues/new?template=idee.yml)

Un outil de capture d'écran et d'enregistrement vidéo pour Ubuntu et Windows,
écrit en Rust.

Je voulais un Screenpresso sous Linux, alors je l'ai fait. Capto attend dans la
barre du système (en haut à droite sous Ubuntu, près de l'horloge sous Windows).
On clique, on choisit Zone, on trace un rectangle, et la capture s'ouvre dans un éditeur pour ajouter des flèches, du texte, du
flou, etc. Capto filme aussi l'écran en MP4 et exporte en GIF.

![Capto : galerie, éditeur, découpe d'une vidéo, réglages](docs/tour.gif)

<details>
<summary>Chaque partie en grand</summary>

**Éditeur** : flèche, rectangle, numéros d'étape, flou, texte
![Éditeur](docs/editeur.gif)

**Galerie** : captures et vidéos
![Galerie](docs/galerie.gif)

**Couper une vidéo et l'exporter en GIF**
![Couper et exporter](docs/montage.gif)

**Réglages** : effets posés sur chaque capture, couleur d'accent
![Réglages](docs/reglages.gif)
</details>

## Télécharger

| | Installeur | Portable |
|---|---|---|
| Windows 10 / 11 | [capto-windows-x86_64-setup.exe](https://github.com/Remustgx/capto/releases/latest/download/capto-windows-x86_64-setup.exe) | [zip](https://github.com/Remustgx/capto/releases/latest/download/capto-windows-x86_64.zip) (ffmpeg à installer à part) |
| Ubuntu 22.04+, Debian 12+ | [capto_amd64.deb](https://github.com/Remustgx/capto/releases/latest/download/capto_amd64.deb) | [tar.gz](https://github.com/Remustgx/capto/releases/latest/download/capto-linux-x86_64.tar.gz) |
| Fedora, openSUSE | [capto-linux-x86_64.rpm](https://github.com/Remustgx/capto/releases/latest/download/capto-linux-x86_64.rpm) | |
| Tout Linux | | [capto-x86_64.AppImage](https://github.com/Remustgx/capto/releases/latest/download/capto-x86_64.AppImage) |

L'installeur Windows ne demande pas de droits administrateur et inclut ffmpeg.
Sous Ubuntu et Debian, `sudo apt install ./capto_amd64.deb` installe aussi ce qu'il faut.
Sous Fedora, `sudo dnf install ./capto-linux-x86_64.rpm`. L'AppImage se lance telle
quelle (`chmod +x`, puis double-clic) mais prend ffmpeg et GStreamer du système.
Capto est fait pour GNOME : sur les autres bureaux, captures et vidéos marchent,
mais pas les raccourcis clavier ni les effets de clics dans les vidéos.

Au démarrage, Capto regarde sur GitHub s'il y a une nouvelle version et affiche
une bannière si c'est le cas. On clique sur Installer, il se met à jour et
redémarre. Les anciennes versions sont sur la [page des versions](https://github.com/Remustgx/capto/releases).

## Ce qu'il fait

**Captures.** Zone (l'écran se fige, on trace avec une loupe), fenêtre, écran
entier, retardateur de 3, 5 ou 10 s. Impr. écran marche une fois les raccourcis
appliqués dans les réglages. Chaque capture est copiée dans le presse-papier et
enregistrée dans `Images/Captures`, en PNG, JPG ou WebP.

**Éditeur.** Flèches, formes, bulles, surligneur, crayon, texte, numéros
d'étape, flou et recadrage. Ombre, coins arrondis, bordure ou bord déchiré. Un
filigrane si on veut. Les annotations restent modifiables après la fermeture de
l'éditeur : on peut corriger une faute le lendemain.

**Vidéo.** Une zone ou tout l'écran en MP4, avec le micro, la pause et un
compte à rebours. Pendant l'enregistrement, Capto peut montrer les clics, les
touches, le défilement et une bulle webcam. Ensuite on coupe, on recadre, on
change la vitesse, on extrait une image ou on fusionne plusieurs vidéos, et on
exporte en MP4, WebM ou GIF.

**Sous Windows**, tout y est sauf le micro, la pause, la webcam et les effets à
l'écran (ils passent par GNOME pour l'instant). Si Impr. écran ouvre l'outil de
Windows à la place, désactiver Paramètres → Accessibilité → Clavier → « Utiliser
Impr. écran pour ouvrir la capture d'écran ».

**Sous Ubuntu**, c'est fait pour la session GNOME sur Wayland (celle par
défaut). Les effets de clics et de touches viennent d'une petite extension GNOME
que Capto installe ; il faut se déconnecter et se reconnecter une fois.

## Vie privée

Tes captures et tes vidéos restent sur l'ordinateur. Capto se connecte pour deux
choses : la vérification des mises à jour et les rapports de plantage. Après un
plantage, le lancement suivant envoie tout seul un rapport (version de Capto,
système, message d'erreur) au développeur par un formulaire Google. Pour l'éviter,
décoche « Envoyer automatiquement les rapports de plantage » dans Réglages →
Système ; Capto demande alors à chaque fois.

Pour montrer les touches pendant un enregistrement, Capto doit avoir le droit de
lire les périphériques d'entrée, et sous Linux ce droit vaut pour tous les
programmes lancés par ton compte. On peut le retirer dans Réglages → Vidéo. Par
défaut, seuls les raccourcis s'affichent, jamais le texte tapé.

## Compiler

```bash
sudo apt install build-essential libgtk-3-dev pkg-config \
  wmctrl ffmpeg gstreamer1.0-tools gstreamer1.0-pipewire
cargo run --release                 # widget
cargo run --release -- --principale # grande fenêtre
cargo test --release
```

Pour publier une version : la mettre dans `Cargo.toml`, puis
`git tag v0.9.1 && git push origin v0.9.1`. GitHub Actions construit les
installeurs et publie la version. Le tag doit correspondre à `Cargo.toml`.

## Prévu

- OCR pour copier le texte d'une capture, lecture de QR codes
- Export PDF de plusieurs captures

## Licence

[MIT](LICENSE). ffmpeg, inclus dans l'installeur Windows, a sa propre licence.
