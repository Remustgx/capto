# À faire (Windows)

Suite de la session du 14 décembre 2026 (après la 0.11.6).

## 1. Lecteur vidéo intégré

Sous Windows, Capto n'a pas de lecteur intégré pour revoir une vidéo
enregistrée. À ajouter.

**Fait le 15 décembre** (`src/lecteur.rs`) : « Lire » joue la vidéo dans
l'onglet Vidéos. Lecture / pause (bouton, Espace, clic sur l'image), barre
de progression (clic ou glisser), son, plein écran (bouton ou double-clic,
Échap). ffmpeg décode les images, `ffplay -nodisp` joue le son. Validé à
l'œil (fluide) ; à surveiller : décalage image/son sur une longue vidéo.
Corrigé : l'horloge part à la première image (ffmpeg met ~0,4 s), la durée
et la taille se lisent dans un fil, minuterie Windows à 1 ms pendant la
lecture (sinon saccades). Durée et taille viennent de `ffmpeg -i` : plus
besoin de ffprobe (la version de test n'en avait pas : lecteur externe et
montage impossible). Penser à mettre `ffplay.exe` à côté de
`target\release\capto.exe` pour tester le son.

**Bulle webcam** : fenêtre native layered (comme les effets) ; en fenêtre
egui, un carré noir l'entourait. Validée à l'œil (ronde, déplaçable).
**Clic droit** (effets) : couleur complémentaire de celle des effets.

## 2. Remettre les effets vidéo (clics, traînée, halo…)

**Fait le 15 décembre** : les effets sont dessinés dans `src/calque.rs`,
une fenêtre Win32 mise à jour par `UpdateLayeredWindow` (image dessinée
sur le CPU), à la place de la fenêtre egui. Vérifié par capture DXGI :
écran visible, projecteur et halo corrects. Reste à vérifier à la main :
les clics traversent bien, les anneaux de clic, la bulle des touches, la
fluidité (le projecteur redessine tout l'écran à chaque image).

Historique :

- Cause : pour laisser passer les clics (`with_mouse_passthrough`), winit
  donne à la fenêtre le style `WS_EX_LAYERED`. Dessinée en OpenGL, elle
  devient opaque et couvre l'écran de noir pendant tout l'enregistrement
  (depuis la 0.10.1).
- Piste : appeler `SetLayeredWindowAttributes` (clé de couleur noire,
  `LWA_COLORKEY`) après la création de la fenêtre, ou laisser passer les
  clics autrement.
- Tester sans risque : un essai qui se referme tout seul après
  2 ou 3 secondes, avec le Gestionnaire des tâches à portée.
- Essais du 15 décembre (vérifiés par capture DXGI `ddagrab`, la capture
  GDI ment pour cette fenêtre) : `SetLayeredWindowAttributes` en
  `LWA_ALPHA` 255, puis + `DwmExtendFrameIntoClientArea(-1)`, puis
  `LWA_COLORKEY` noir, puis blanc. Les quatre donnent la même image :
  l'écran devient **blanc** opaque, le halo est bien dessiné par-dessus.
  L'appel est bien appliqué (vérifié avec `GetLayeredWindowAttributes`).
  Conclusion : en OpenGL (WGL), une fenêtre layered n'est pas composée avec
  l'alpha par pixel. Piste restante : ne plus passer par une fenêtre egui
  pour les effets (ex. `UpdateLayeredWindow` avec une image ARGB dessinée
  sur le CPU), ou dessiner les effets dans la vidéo plutôt qu'à l'écran.

## 3. Lenteur à l'ouverture de la sélection de zone

Il faut environ 1,5 s avant que les trois écrans s'affichent. Mesures :

| Étape | Durée |
|---|---|
| Capture des écrans | ~65 ms |
| Première fenêtre de sélection dessinée | ~0,9 s |
| Deux autres fenêtres | +0,4 à 0,6 s |

C'est la création des fenêtres OpenGL par Windows qui est lente,
environ 300 à 400 ms chacune.

- Essai écarté : créer les fenêtres une fois, cachées, puis les réutiliser.
  Une fois cachées puis réutilisées, elles ne se redessinaient plus : la
  sélection restait bloquée sur un écran noir.
- Piste : montrer chaque écran dès qu'il est prêt, au lieu d'attendre une
  image de plus.

**Abandonné le 15 décembre : garder les fenêtres ouvertes entre deux
captures.** Plus rapide (1er écran ~0,47 s au lieu de ~1,55 s), mais sur
ce poste les **vrais écrans devenaient noirs** (Ctrl+Alt+Suppr pour en
sortir) dès que les trois fenêtres OpenGL plein écran restaient ouvertes :
masquées par DWM (« cloak »), transparentes (layered alpha 0), et même
cachées (SW_HIDE). Piège : les captures d'écran (ddagrab, GDI) montraient
un bureau normal, seul l'œil de l'utilisateur voyait le noir. Ne pas
reprendre cette piste sans tester à l'œil.
Retour au fonctionnement 0.11.6 : fenêtres créées à chaque sélection.
Mesures utiles : le placement n'y est pour rien (bien placées dès la
création, même durée) ; c'est la création des fenêtres OpenGL qui coûte.
Fenêtres de sélection repérées par la place de leur écran (gardé).

**Essayé et retiré le 15 décembre : créer les fenêtres pendant la capture**
(idée de Greenshot). Mesuré depuis Impr. écran : 1er écran 1,60 s au lieu
de 1,40 s, les trois 1,66 s au lieu de 1,89 s. Trop peu : la création des
3 fenêtres OpenGL coûte ~1,1 s à elle seule (l'une après l'autre), et elle
ralentissait la capture. Piège : une fenêtre créée cachée ne se dessine
jamais (Windows ne lui envoie pas WM_PAINT) ; il fallait la montrer
d'abord (ShowWindow SW_SHOWNA).

**Fait le 15 décembre : sélecteur en fenêtres natives** (`src/selecteur.rs`,
idée de mark-shot et snow-shot). Une fenêtre Win32 layered par écran,
dessinée sur le CPU (comme `calque.rs`), créée une fois puis cachée et
réutilisée ; l'image est posée avant l'affichage (pas d'éclair). Échap,
Entrée et Espace passent par RegisterHotKey (Windows peut refuser le
clavier). ~0,9 s depuis Impr. écran au lieu de ~1,9 s ; validé à l'œil :
pas d'écran noir, zone (même à cheval sur deux écrans), Entrée, Échap.
Reste : l'attente d'effacement de nos fenêtres (120–350 ms) avant la
capture. Le sélecteur egui (`selection.rs`) ne sert plus que sous Linux.
À tester à la main : une zone vidéo (rognée à l'écran qui en a le plus).

## 4. Divers

- Le dossier temporaire `capto-mesure` (à côté du dépôt) peut être supprimé.
- Pour tester une version compilée localement (`target\release\capto.exe`),
  copier `ffmpeg.exe` à côté, sinon la vidéo ne démarre pas.
- Fermer d'abord le Capto déjà ouvert près de l'horloge : sinon, le nouvel
  exe transmet la demande à l'ancien et se ferme.
