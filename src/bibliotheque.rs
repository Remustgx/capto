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
            let Some(vignette) = vignette_de(chemin) else {
                continue;
            };
            if tx.send(vignette).is_err() {
                break;
            }
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        }
    });
    rx
}

/// La vignette d'une capture : celle gardée dans `.capto/` si elle est plus
/// récente que l'image, sinon décodée puis gardée pour le prochain lancement.
fn vignette_de(chemin: PathBuf) -> Option<Vignette> {
    let cache = crate::projet::vignette(&chemin);
    let date = |p: &std::path::Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    let a_jour = cache.as_deref().and_then(date) >= date(&chemin) && date(&chemin).is_some();
    if a_jour {
        // La taille réelle se lit dans l'en-tête, sans décoder l'image.
        if let (Some(c), Ok((w, h))) = (&cache, image::image_dimensions(&chemin)) {
            if let Ok(v) = image::open(c) {
                return Some(Vignette { image: v.to_rgba8(), chemin, taille: [w, h] });
            }
        }
    }
    let image = image::open(&chemin).ok()?.to_rgba8();
    let taille = [image.width(), image.height()];
    let petite = reduire(&image);
    if let Some(c) = cache {
        if c.parent().is_some_and(|d| std::fs::create_dir_all(d).is_ok()) {
            let _ = petite.save(&c);
        }
    }
    Some(Vignette { image: petite, chemin, taille })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vignette_gardee_puis_relue_puis_refaite() {
        let d = std::env::temp_dir().join(format!("capto_vignette_{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let png = d.join("capture.png");
        image::RgbaImage::from_pixel(800, 400, image::Rgba([255, 0, 0, 255])).save(&png).unwrap();
        let v = vignette_de(png.clone()).unwrap();
        assert_eq!((v.taille, v.image.width()), ([800, 400], LARGEUR_VIGNETTE));
        let cache = crate::projet::vignette(&png).unwrap();
        assert!(cache.is_file());
        // Relue du cache : même taille réelle annoncée.
        assert_eq!(vignette_de(png.clone()).unwrap().taille, [800, 400]);
        // Capture réécrite plus tard (retouche) : la vignette est refaite.
        std::thread::sleep(std::time::Duration::from_millis(20));
        image::RgbaImage::from_pixel(1000, 400, image::Rgba([0, 0, 255, 255])).save(&png).unwrap();
        assert_eq!(vignette_de(png).unwrap().taille, [1000, 400]);
        let _ = std::fs::remove_dir_all(&d);
    }
}
