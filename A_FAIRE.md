# À faire (Windows)

Suite de la session du 14 décembre 2026 (après la 0.11.6).

## 1. Lecteur vidéo intégré

Sous Windows, Capto n'a pas de lecteur intégré pour revoir une vidéo
enregistrée. À ajouter.

## 2. Remettre les effets vidéo (clics, traînée, halo…)

Désactivés en 0.11.6 : `SUPERPOSITION_ACTIVE` dans `src/effets.rs`.

- Cause : pour laisser passer les clics (`with_mouse_passthrough`), winit
  donne à la fenêtre le style `WS_EX_LAYERED`. Dessinée en OpenGL, elle
  devient opaque et couvre l'écran de noir pendant tout l'enregistrement
  (depuis la 0.10.1).
- Piste : appeler `SetLayeredWindowAttributes` (clé de couleur noire,
  `LWA_COLORKEY`) après la création de la fenêtre, ou laisser passer les
  clics autrement.
- Tester sans risque : un essai qui se referme tout seul après
  2 ou 3 secondes, avec le Gestionnaire des tâches à portée.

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

## 4. Divers

- Le dossier temporaire `capto-mesure` (à côté du dépôt) peut être supprimé.
- Pour tester une version compilée localement (`target\release\capto.exe`),
  copier `ffmpeg.exe` à côté, sinon la vidéo ne démarre pas.
- Fermer d'abord le Capto déjà ouvert près de l'horloge : sinon, le nouvel
  exe transmet la demande à l'ancien et se ferme.
