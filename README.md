# Capto

Capture d'écran façon Screenpresso, en Rust + egui.
Cibles : Ubuntu (session Wayland) et Windows.

## Installer (paquet .deb)

```bash
./construire-deb.sh                     # compile et crée capto_<version>_amd64.deb
sudo apt install ./capto_*.deb          # installe (dépendances comprises)
```

Capto apparaît alors dans le menu des applications. Pour le retirer :
`sudo apt remove capto`.

## Version Windows (construite depuis Ubuntu)

```bash
./construire-windows.sh        # → Capto-<version>-installeur.exe
```

Le script installe au besoin les outils (mingw-w64, nsis), compile Capto pour
Windows, télécharge ffmpeg pour Windows (une fois) et crée l'installeur.
Sur le PC Windows : double-clic sur l'installeur (aucun droit administrateur).

Disponible sous Windows : widget, captures, éditeur, vidéo MP4/GIF, découpe,
raccourcis clavier globaux, démarrage avec Windows, son du déclencheur.
Pas encore : micro, pause, webcam, effets à l'écran (clics, clavier…).
Impr. écran : désactiver d'abord dans Windows « Paramètres → Accessibilité →
Clavier → Utiliser Impr. écran pour ouvrir la capture d'écran ».

## Lancer (développement)

```bash
cargo run --release                 # démarre en widget (languette en haut de l'écran)
cargo run --release -- --principale # démarre sur la grande fenêtre
cargo run --release -- --zone       # capture de zone (lance Capto si besoin)
```

## Fonctions

**Capture**
- **Widget** : languette orange collée en haut de l'écran, toujours présente,
  se déplie au survol : Zone · Fenêtre · Écran · Retardateur · Ouvrir.
  Déplaçable par la poignée. « Ouvrir » affiche la grande fenêtre à côté ;
  la fermer garde le widget. Pour quitter : Réglages → Quitter.
- **Lanceur Ubuntu** : au premier démarrage, Capto s'ajoute au menu des
  applications avec son logo (`~/.local/share/applications/capto.desktop`).
- **Zone** : l'écran se fige, tu traces un rectangle (loupe + dimensions).
  Entrée = tout l'écran, Échap ou clic droit = annuler.
- **Fenêtre** (Ubuntu) : l'outil de GNOME pour choisir une fenêtre.
- **Retardateur** : 3, 5 ou 10 s avant la capture, pour attraper un menu ouvert.
- **Raccourcis** : Réglages → Système → « Appliquer les raccourcis » (Impr. écran = zone par défaut).
  Pour rendre la touche à GNOME :
  `gsettings reset org.gnome.shell.keybindings show-screenshot-ui`

**Vidéo**
- Bouton **Vidéo** (widget ou grande fenêtre) : tu traces la zone à filmer
  (ou Entrée pour tout l'écran), puis **Arrêter** dans le widget, qui devient
  une barre rouge avec le chrono.
- La 1re fois, GNOME demande quel écran partager ; Capto retient ton choix.
- MP4 (H.264) dans `~/Vidéos/Capto`, son du micro en option (Réglages).
- Onglet **Vidéos** : lire, **exporter en GIF** (12 images/s, 960 px max), corbeille.
- **Couper / Exporter** : bande de vignettes avec deux poignées (début / fin),
  aperçu de la partie gardée, puis **Exporter** avec les options :
  - Format : MP4 (H.264), MP4 (H.265, plus léger), WebM (VP9), GIF
  - Qualité : haute, normale, légère · Taille : originale, 1080p, 720p, 480p
  - Images/s : originales, 60, 30, 24, 15 · Son : garder ou retirer
  Nouveau fichier `…_coupee` ou `…_export` ; l'original est gardé.
- Réglages : qualité et images/s de l'enregistrement, son du micro.
- **Effets pendant l'enregistrement** (Réglages → Vidéo) :
  clics animés (gauche : éclat orange, droit : double onde bleue, milieu : vert),
  halo autour du curseur, flèches de roulette, touches du clavier en bas au centre.
  Passe par une petite extension GNOME installée par Capto (se reconnecter une fois).
  Clavier et roulette : bouton « Autoriser » (mot de passe, sans déconnexion).
  Roulette : molette, défilement à deux doigts sur le pavé tactile, TrackPoint.
  Bouton « Tester les effets (8 s) » pour les voir sans enregistrer.
  Aussi : **traînée de comète**, **projecteur** (tout s'assombrit sauf autour
  du curseur), **couleur** et **taille** des animations.
- **Compte à rebours 3-2-1** avant de filmer (le décompte n'est pas dans la vidéo).
- **Bulle webcam** (Réglages → Vidéo) : bulle ronde toujours au premier plan,
  posée en bas à gauche de la zone filmée, déplaçable à la souris. Taille,
  caméra et miroir réglables, bouton « Aperçu de la webcam ».
- **Filigrane sur les vidéos** (Réglages → Effets → « Signer aussi les vidéos »).
- **Pause / Reprendre** dans la barre rouge : la vidéo reprend sans trou, le son
  du micro est coupé en même temps que l'image.
- Paquets nécessaires (une seule fois) :
  `sudo apt install wmctrl ffmpeg gstreamer1.0-tools gstreamer1.0-pipewire`

**Éditeur** (s'ouvre après chaque capture)
- Outils : Sélection (V), Flèche (A), Forme (R), Bulle (U), Surligneur (H),
  Crayon (P), Texte (T), Numéro d'étape (N), Flou (B), Recadrer (X)
- Surligneur : à main levée (comme un feutre) ou en zone rectangulaire
- Flèches : pleine, double, pointe ouverte, pointillée, épaisse, simple trait
- Formes : rectangle, coins arrondis, ellipse — en contour ou « Rempli »
- Bulle de dialogue : texte dedans, queue déplaçable par sa poignée
- Polices : celles installées sur l'ordinateur (Ubuntu, DejaVu, Liberation…)
- Texte sur plusieurs lignes : Entrée = nouvelle ligne,
  Ctrl+Entrée ou ✔ = valider, Échap ou ✕ = annuler
- Barre de propriétés : couleurs, 4 tailles de trait / de texte, style de l'outil
- Toutes les annotations restent modifiables : clic pour sélectionner,
  glisser pour déplacer, poignées pour redimensionner, double-clic sur un texte
  ou une bulle pour le réécrire, Suppr pour effacer. Elles le restent même après
  fermeture (projet gardé dans `Captures/.capto/`).
- Effets : ombre portée, coins arrondis, bordure, papier déchiré
- Redimensionner : de 10 à 200 % (les annotations suivent)
- Ctrl+Z annuler · Ctrl+C copier · Ctrl+S enregistrer · icône dossier = Enregistrer sous…

**Réglages** (gardés automatiquement dans `~/.config/capto/reglages.json`)
- **Capture** : copier / enregistrer / ouvrir l'éditeur, format PNG, JPG ou WebP,
  son « clic-clac » et flash blanc (bouton Essayer)
- **Effets** : ombre, coins arrondis, bordure ou papier déchiré posés d'office
  sur chaque capture ; filigrane (texte, coin, taille, couleur). Tout reste
  modifiable dans l'éditeur.
- **Vidéo** : micro, qualité, images/s, effets à l'écran, Tester les effets
- **Apparence** : couleur d'accent (orange, bleu, vert, violet, rose, turquoise)
- **Système** : lancer Capto avec Ubuntu, **raccourcis clavier** (un par action :
  zone, écran, fenêtre, vidéo ; liste toute prête ou touche au format GNOME,
  puis « Appliquer »), dossier, Quitter

**Historique**
- Galerie de vignettes, relue depuis `~/Images/Captures` au démarrage
- Double-clic pour éditer, corbeille pour supprimer
- Glisse une image depuis le gestionnaire de fichiers pour l'annoter
  (une copie est faite, l'original n'est pas touché)

> Sous Ubuntu, Capto tourne via XWayland : Wayland interdit le « toujours
> au premier plan ». La capture passe quand même par le portail GNOME.

## Sécurité

- **Commandes privées** : les ordres envoyés à Capto (zone, vidéo…) passent par
  une prise dans `$XDG_RUNTIME_DIR`, accessible à toi seul. Aucun autre compte
  ni programme d'un autre utilisateur ne peut lancer un enregistrement.
- **Clavier discret** (par défaut) : pendant une vidéo, seuls les raccourcis
  (Ctrl+C…) et les touches spéciales s'affichent, jamais le texte tapé.
  Un mot de passe n'apparaît donc pas dans la vidéo.
- **Autorisation clavier/souris** : bouton « Retirer l'autorisation » dans
  Réglages → Vidéo (supprime la règle udev et les droits accordés).
- **Fichiers privés** : réglages et jeton de partage d'écran en droits 600,
  dossiers `~/.config/capto` et `~/.cache/capto` en 700. Jamais de fichier
  dans `/tmp`.
- **Écran mémorisé** : bouton « Oublier l'écran mémorisé » (GNOME redemandera).
- Aucune connexion réseau, aucun shell : les outils externes (ffmpeg,
  gsettings…) sont lancés avec des arguments séparés, jamais une ligne de
  commande à interpréter.

## Installer Rust (une seule fois, Ubuntu)

```bash
sudo apt install build-essential curl
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

## Structure

| Fichier | Rôle |
|---|---|
| `src/main.rs` | Options de lancement, instance unique, fenêtre |
| `src/app.rs` | Widget, grande fenêtre, galerie, enchaînement des captures |
| `src/theme.rs` | Couleurs, style, boutons |
| `src/icones.rs` | Icônes vectorielles dessinées à la main |
| `src/capture.rs` | Prise de capture (portail Wayland / xcap Windows) |
| `src/selection.rs` | Sélecteur de zone plein écran |
| `src/editeur.rs` | Éditeur d'annotation |
| `src/rendu.rs` | Dessin des annotations et effets dans l'image |
| `src/bibliotheque.rs` | Historique persistant et vignettes |
| `src/projet.rs` | Annotations gardées modifiables (fichiers `.capto/`) |
| `src/ipc.rs` | Communication avec l'instance déjà lancée |
| `src/raccourci.rs` | Raccourcis clavier (GNOME) |
| `src/sortie.rs` | Sauvegarde PNG / JPG / WebP, ouverture du dossier |
| `src/webcam.rs` | Bulle webcam |
| `src/reglages.rs` | Réglages mémorisés, filigrane, son du déclencheur |
| `src/bureau.rs` | Lanceur Ubuntu et icône |
| `src/polices.rs` | Polices du système pour le texte |
| `src/video.rs` | Enregistrement MP4 et export GIF |
| `src/montage.rs` | Éditeur vidéo : couper début et fin |
| `src/effets.rs` | Effets à l'écran pendant l'enregistrement |
| `src/effets/extension.js` | Extension GNOME qui dessine les effets |

## À venir

- OCR (copier le texte d'une capture) et lecture de QR codes
- Export PDF de plusieurs captures
- Paquets `.deb` et installeur Windows
