//! Garde les annotations modifiables après la fermeture de l'éditeur.
//!
//! À côté de chaque capture `capture_X.png` (l'image finale, celle qu'on
//! partage), on range dans le sous-dossier caché `.capto/` :
//!   - `capture_X.orig.png` : la capture sans annotations
//!   - `capture_X.json`     : les annotations et effets

use crate::rendu::{Effets, Forme};
use image::RgbaImage;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Calques {
    pub formes: Vec<Forme>,
    pub effets: Effets,
}

impl Calques {
    pub fn est_vide(&self) -> bool {
        self.formes.is_empty() && self.effets == Effets::default()
    }
}

fn chemins(png: &Path) -> Option<(PathBuf, PathBuf)> {
    let dossier = png.parent()?.join(".capto");
    let nom = png.file_stem()?.to_string_lossy().to_string();
    Some((
        dossier.join(format!("{nom}.orig.png")),
        dossier.join(format!("{nom}.json")),
    ))
}

/// La vignette de la galerie, gardée pour ne pas relire l'image à chaque lancement.
pub fn vignette(png: &Path) -> Option<PathBuf> {
    let nom = png.file_stem()?.to_string_lossy().to_string();
    Some(png.parent()?.join(".capto").join(format!("{nom}.vignette.png")))
}

/// Enregistre (ou efface, s'il n'y a plus rien à garder) le projet d'une capture.
pub fn enregistrer(png: &Path, base: &RgbaImage, calques: &Calques) -> Result<(), String> {
    let Some((orig, json)) = chemins(png) else {
        return Ok(());
    };
    if calques.est_vide() {
        let _ = std::fs::remove_file(orig);
        let _ = std::fs::remove_file(json);
        return Ok(());
    }
    if let Some(dossier) = orig.parent() {
        std::fs::create_dir_all(dossier).map_err(|e| e.to_string())?;
    }
    crate::sortie::sauvegarder_sur(base, &orig)?;
    let texte = serde_json::to_string(calques).map_err(|e| e.to_string())?;
    // Fichier temporaire puis renommage : jamais d'annotations à moitié écrites.
    let tmp = json.with_extension("json.tmp");
    std::fs::write(&tmp, texte)
        .and_then(|()| std::fs::rename(&tmp, &json))
        .map_err(|e| e.to_string())
}

/// Le projet de cette capture est-il écrit sur le disque ?
pub fn existe(png: &Path) -> bool {
    chemins(png).is_some_and(|(orig, json)| orig.is_file() && json.is_file())
}

/// Le projet d'une capture, s'il existe : (image sans annotations, calques).
pub fn charger(png: &Path) -> Option<(RgbaImage, Calques)> {
    let (orig, json) = chemins(png)?;
    let texte = std::fs::read_to_string(json).ok()?;
    let calques: Calques = serde_json::from_str(&texte).ok()?;
    let base = image::open(orig).ok()?.to_rgba8();
    Some((base, calques))
}

/// Capture mise à la corbeille : ses annotations la suivent (restaurée, elle
/// reste modifiable) ; la vignette, elle, se refait.
pub fn corbeille(png: &Path) {
    if let Some((orig, json)) = chemins(png) {
        for f in [orig, json].into_iter().filter(|f| f.is_file()) {
            let _ = trash::delete(f);
        }
    }
    if let Some(v) = vignette(png) {
        let _ = std::fs::remove_file(v);
    }
}
