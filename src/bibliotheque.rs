//! Historique persistant : relit le dossier des captures au démarrage et
//! prépare les vignettes en arrière-plan.

use crate::sortie;
use eframe::egui;
use image::RgbaImage;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::time::SystemTime;

const LARGEUR_VIGNETTE: u32 = 360;
const MAX_ENTREES: usize = 200;

pub struct Fichier {
    pub chemin: PathBuf,
    pub date: SystemTime,
}

pub struct Vignette {
    pub chemin: PathBuf,
    pub image: RgbaImage,
    pub taille: [u32; 2],
}

/// Les captures du dossier, de la plus ancienne à la plus récente.
pub fn lister() -> Vec<Fichier> {
    let Ok(lecture) = std::fs::read_dir(sortie::dossier_captures()) else {
        return Vec::new();
    };
    let mut fichiers: Vec<Fichier> = lecture
        .flatten()
        .filter_map(|e| {
            let chemin = e.path();
            let ext = chemin.extension()?.to_str()?.to_ascii_lowercase();
            if !sortie::EXTENSIONS.contains(&ext.as_str()) {
                return None;
            }
            let date = e.metadata().ok()?.modified().ok()?;
            Some(Fichier { chemin, date })
        })
        .collect();
    fichiers.sort_by_key(|f| f.date);
    let debut = fichiers.len().saturating_sub(MAX_ENTREES);
    fichiers.split_off(debut)
}

/// « 28/10 · 20:05 »
pub fn nom(date: SystemTime) -> String {
    chrono::DateTime::<chrono::Local>::from(date)
        .format("%d/%m · %H:%M")
        .to_string()
}

pub fn reduire(image: &RgbaImage) -> RgbaImage {
    let (w, h) = image.dimensions();
    if w <= LARGEUR_VIGNETTE {
        return image.clone();
    }
    let nh = ((h as u64 * LARGEUR_VIGNETTE as u64) / w as u64).max(1) as u32;
    image::imageops::thumbnail(image, LARGEUR_VIGNETTE, nh)
}

/// Décode les fichiers un par un (les plus récents d'abord) et envoie les vignettes.
pub fn generer(chemins: Vec<PathBuf>, ctx: egui::Context) -> Receiver<Vignette> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for chemin in chemins.into_iter().rev() {
            let Ok(image) = image::open(&chemin) else {
                continue;
            };
            let image = image.to_rgba8();
            let taille = [image.width(), image.height()];
            let vignette = Vignette {
                image: reduire(&image),
                chemin,
                taille,
            };
            if tx.send(vignette).is_err() {
                break;
            }
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        }
    });
    rx
}
