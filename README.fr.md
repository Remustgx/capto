# Capto

🇬🇧 [English version](README.md) · 🐞 [Signaler un bug](https://github.com/Remustgx/capto/issues/new?template=bug_report.yml) · 💡 [Proposer une idée](https://github.com/Remustgx/capto/issues/new?template=idee.yml) · [Tous les tickets](https://github.com/Remustgx/capto/issues)

**Capture d'écran, annotations et vidéo, pour Ubuntu et Windows.**

Capto reste discrètement en haut de ton écran. Un clic (ou Impr. écran), tu
traces une zone, et la capture s'ouvre dans un éditeur pour y ajouter des
flèches, du texte, des bulles ou du flou. Il filme aussi l'écran en MP4, avec
les clics, les touches et ta webcam, et exporte en GIF.

Écrit en Rust ([egui](https://github.com/emilk/egui)), sans compte ni nuage :
tout reste sur ton ordinateur.

## ⬇ Télécharger

| Système | Installeur | Sans installation |
|---|---|---|
| 🪟 Windows 10 / 11 | [capto-windows-x86_64-setup.exe](https://github.com/Remustgx/capto/releases/latest/download/capto-windows-x86_64-setup.exe) | [.zip](https://github.com/Remustgx/capto/releases/latest/download/capto-windows-x86_64.zip) (ffmpeg à installer à part) |
| 🐧 Ubuntu 22.04 et plus récent (GNOME) | [capto_amd64.deb](https://github.com/Remustgx/capto/releases/latest/download/capto_amd64.deb) | [.tar.gz](https://github.com/Remustgx/capto/releases/latest/download/capto-linux-x86_64.tar.gz) |

Toutes les versions : [Releases](https://github.com/Remustgx/capto/releases).

- **Windows** : double-clic sur l'installeur. Aucun droit administrateur,
  ffmpeg est inclus. Se retire dans Paramètres → Applications.
- **Ubuntu** : double-clic sur le `.deb`, ou `sudo apt install ./capto_amd64.deb`
  (les dépendances s'installent avec). Se retire avec `sudo apt remove capto`.

**Mises à jour automatiques** : au démarrage, Capto regarde s'il existe une
nouvelle version et te la propose dans une bannière. Un clic : il la télécharge,
l'installe et redémarre (sous Ubuntu, ton mot de passe est demandé).

## Ce que fait Capto

### 📸 Capture
- **Widget** : une languette collée en haut de l'écran, qui se déplie au
  survol : Zone · Fenêtre · Écran · Vidéo · Retardateur · Ouvrir.
- **Zone** : l'écran se fige, tu traces un rectangle avec loupe et dimensions.
- **Fenêtre** (Ubuntu) ou **écran entier**, avec **retardateur** de 3, 5 ou 10 s.
- **Raccourcis clavier** : Impr. écran pour la zone, et un raccourci par action.
- Copie automatique dans le presse-papier, enregistrement en PNG, JPG ou WebP
  dans `Images/Captures`.

### ✏️ Éditeur
- Flèches (6 styles), rectangles, ellipses, bulles de dialogue, surligneur,
  crayon, texte multiligne, numéros d'étape, flou, recadrage.
- Les polices de ton ordinateur pour le texte.
- Effets : ombre portée, coins arrondis, bordure, papier déchiré.
- Filigrane automatique (texte, coin, taille, couleur).
- **Tout reste modifiable**, même après avoir fermé l'éditeur.

### 🎬 Vidéo
- Enregistrement MP4 d'une zone ou de tout l'écran, avec compte à rebours.
- Son du micro, **pause / reprise** sans trou dans la vidéo.
- **Effets à l'écran** : clics animés, halo du curseur, roulette, touches du
  clavier, traînée de comète, projecteur.
- **Bulle webcam** ronde et déplaçable.
- **Couper et exporter** : MP4 (H.264 / H.265), WebM ou GIF, en choisissant
  la qualité, la taille et les images/s.

### ⚙️ Le reste
- Historique de toutes tes captures et vidéos, avec glisser-déposer d'images.
- Démarrage avec le système, 6 couleurs d'accent.

### Sous Windows
Tout fonctionne : widget, captures, éditeur, vidéo MP4/GIF, découpe,
raccourcis, démarrage avec Windows. **Pas encore** : micro, pause, webcam,
effets à l'écran.

Pour utiliser Impr. écran avec Capto, désactive d'abord dans Windows :
Paramètres → Accessibilité → Clavier → « Utiliser Impr. écran pour ouvrir la
capture d'écran ».

### Sous Ubuntu
Capto vise une session **GNOME sous Wayland** (Ubuntu par défaut). La capture
passe par le portail de GNOME ; le widget passe par XWayland pour rester au
premier plan. Les effets à l'écran utilisent une petite extension GNOME que
Capto installe lui-même (se reconnecter une fois).

## 🔒 Vie privée et sécurité

- **Rien ne quitte ton ordinateur.** La seule connexion : la vérification des
  mises à jour sur GitHub, au démarrage.
- Seul ton compte peut donner des ordres à Capto (lancer une capture ou une vidéo).
- Réglages et fichiers internes lisibles par toi seul, jamais dans `/tmp`.
- **Clavier discret** par défaut : pendant une vidéo, seuls les raccourcis
  s'affichent, jamais le texte tapé.
- Pour afficher clavier et roulette, Capto demande le droit de lire les
  périphériques d'entrée. Ce droit vaut pour tout ton compte, et le bouton
  « Retirer l'autorisation » (Réglages → Vidéo) l'enlève.
- Les outils externes (ffmpeg, gsettings…) sont lancés sans shell.

---

## Pour les développeurs

### Compiler et lancer

```bash
# Rust, une seule fois (Ubuntu)
sudo apt install build-essential curl libgtk-3-dev pkg-config
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

cargo run --release                 # démarre en widget
cargo run --release -- --principale # démarre sur la grande fenêtre
cargo run --release -- --zone       # capture de zone (ou --ecran, --fenetre, --video)
cargo test --release
```

Outils pour la vidéo :
`sudo apt install wmctrl ffmpeg gstreamer1.0-tools gstreamer1.0-pipewire`

### Publier une version

1. Mettre la nouvelle version dans `Cargo.toml` (ex. `0.9.0`) et commiter.
2. `git tag v0.9.0 && git push origin v0.9.0`

GitHub Actions construit le `.deb`, l'installeur Windows et les paquets de mise
à jour, puis les joint à la Release ([release.yml](.github/workflows/release.yml)).
Le tag doit correspondre à la version de `Cargo.toml`. Pour construire le
`.deb` sur ton PC seulement : `./construire-deb.sh`.

### Structure

| Fichier | Rôle |
|---|---|
| `src/main.rs` | Options de lancement, instance unique, fenêtre |
| `src/app.rs` | Widget, grande fenêtre, galerie, enchaînement des captures |
| `src/app/ui_reglages.rs` | Fenêtre Réglages |
| `src/app/ui_maj.rs` | Bannière de mise à jour |
| `src/maj.rs` | Mises à jour depuis les Releases GitHub |
| `src/capture.rs` | Prise de capture (portail Wayland / xcap Windows) |
| `src/selection.rs` | Sélecteur de zone plein écran |
| `src/editeur.rs` | Éditeur d'annotation |
| `src/rendu.rs` | Dessin des annotations et effets dans l'image |
| `src/projet.rs` | Annotations gardées modifiables (fichiers `.capto/`) |
| `src/bibliotheque.rs` | Historique et vignettes |
| `src/video.rs` | Enregistrement MP4 |
| `src/montage.rs` | Couper et exporter les vidéos (MP4, WebM, GIF) |
| `src/effets.rs`, `src/effets/extension.js` | Effets à l'écran (extension GNOME) |
| `src/webcam.rs` | Bulle webcam |
| `src/reglages.rs` | Réglages mémorisés, filigrane |
| `src/raccourci.rs` | Raccourcis clavier (GNOME / Windows) |
| `src/ipc.rs` | Communication avec le Capto déjà lancé |
| `src/securite.rs` | Fichiers et dossiers privés |
| `src/sortie.rs`, `src/son.rs`, `src/bureau.rs`, `src/polices.rs`, `src/theme.rs`, `src/icones.rs` | Sauvegarde, sons, lanceur, polices, style, icônes |
| `packaging/` | Paquet `.deb` et installeur Windows (Inno Setup) |

## Licence

Capto est un logiciel libre, sous [licence MIT](LICENSE) : tu peux
l'utiliser, le modifier et le partager librement, à condition de garder
l'avis de copyright. Il est fourni sans garantie.

ffmpeg, inclus dans l'installeur Windows, a sa propre licence
(`LICENCE-ffmpeg.txt` dans le dossier d'installation).

## À venir

- OCR (copier le texte d'une capture) et lecture de QR codes
- Export PDF de plusieurs captures
