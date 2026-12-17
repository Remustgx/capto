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
    chemins_dans(png, ".capto")
}

/// Ancien emplacement (versions « ClicClac »), relu si besoin.
fn anciens_chemins(png: &Path) -> Option<(PathBuf, PathBuf)> {
    chemins_dans(png, ".clicclac")
}

fn chemins_dans(png: &Path, sous_dossier: &str) -> Option<(PathBuf, PathBuf)> {
    let dossier = png.parent()?.join(sous_dossier);
    let nom = png.file_stem()?.to_string_lossy().to_string();
    Some((
        dossier.join(format!("{nom}.orig.png")),
        dossier.join(format!("{nom}.json")),
    ))
}

/// Enregistre (ou efface, s'il n'y a plus rien à garder) le projet d'une capture.
pub fn enregistrer(png: &Path, base: &RgbaImage, calques: &Calques) -> Result<(), String> {
    let Some((orig, json)) = chemins(png) else {
        return Ok(());
    };
    if calques.est_vide() {
        supprimer(png);
        return Ok(());
    }
    if let Some(dossier) = orig.parent() {
        std::fs::create_dir_all(dossier).map_err(|e| e.to_string())?;
    }
    base.save(&orig).map_err(|e| e.to_string())?;
    let texte = serde_json::to_string(calques).map_err(|e| e.to_string())?;
    std::fs::write(&json, texte).map_err(|e| e.to_string())
}

/// Le projet de cette capture est-il écrit sur le disque ?
pub fn existe(png: &Path) -> bool {
    chemins(png).is_some_and(|(orig, json)| orig.is_file() && json.is_file())
}

/// Le projet d'une capture, s'il existe : (image sans annotations, calques).
pub fn charger(png: &Path) -> Option<(RgbaImage, Calques)> {
    charger_depuis(chemins(png)?).or_else(|| charger_depuis(anciens_chemins(png)?))
}

fn charger_depuis((orig, json): (PathBuf, PathBuf)) -> Option<(RgbaImage, Calques)> {
    let texte = std::fs::read_to_string(json).ok()?;
    let calques: Calques = serde_json::from_str(&texte).ok()?;
    let base = image::open(orig).ok()?.to_rgba8();
    Some((base, calques))
}

pub fn supprimer(png: &Path) {
    for (orig, json) in [chemins(png), anciens_chemins(png)].into_iter().flatten() {
        let _ = std::fs::remove_file(orig);
        let _ = std::fs::remove_file(json);
    }
}
