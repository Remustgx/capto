//! Polices proposées pour le texte et les bulles.
//!
//! On utilise les polices déjà installées sur l'ordinateur (trouvées avec
//! `fc-match` sous Linux, dans `C:\Windows\Fonts` sous Windows). Chacune est
//! déclarée à egui (pour l'aperçu) et gardée pour `rendu.rs` (image finale).

use ab_glyph::FontArc;
use eframe::egui;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

/// (clé, nom affiché, famille cherchée sous Linux, fichier sous Windows)
/// shortcut: noms traduits au chargement, un changement de langue s'applique au prochain lancement.
fn candidates() -> [(&'static str, &'static str, &'static str, &'static str); 9] {
    [
        ("ubuntu", if cfg!(windows) { "Segoe UI" } else { "Ubuntu" }, "Ubuntu", "segoeui.ttf"),
        (
            "gras",
            t!("Gras", "Bold"),
            "DejaVu Sans:bold",
            "arialbd.ttf",
        ),
        ("serif", "Serif", "DejaVu Serif", "georgia.ttf"),
        (
            "serif-gras",
            t!("Serif gras", "Serif bold"),
            "DejaVu Serif:bold",
            "georgiab.ttf",
        ),
        ("times", "Times", "Liberation Serif", "times.ttf"),
        (
            "machine",
            t!("Machine à écrire", "Typewriter"),
            "DejaVu Sans Mono",
            "consola.ttf",
        ),
        (
            "bd",
            t!("Bande dessinée", "Comic"),
            "Comic Neue",
            "comic.ttf",
        ),
        ("affiche", t!("Affiche", "Poster"), "Anton", "impact.ttf"),
        ("plume", t!("Plume", "Script"), "Z003", "segoesc.ttf"),
    ]
}

struct Interne {
    /// (clé, nom affiché), dans l'ordre du menu. La clé "" = police standard.
    liste: Vec<(String, String)>,
    donnees: BTreeMap<String, Vec<u8>>,
    fontes: BTreeMap<String, FontArc>,
    standard: Option<FontArc>,
}

/// Les polices disponibles (copie bon marché : tout est partagé).
#[derive(Clone)]
pub struct Polices(Arc<Interne>);

impl Polices {
    pub fn charger() -> Self {
        let standard = egui::FontDefinitions::default()
            .font_data
            .get("Ubuntu-Light")
            .and_then(|d| FontArc::try_from_vec(d.font.to_vec()).ok());

        let mut liste = vec![(String::new(), t!("Standard", "Default").to_string())];
        let mut donnees = BTreeMap::new();
        let mut fontes = BTreeMap::new();
        let mut fichiers_vus = Vec::new();

        for (cle, nom, famille, fichier_windows) in candidates() {
            let Some(chemin) = trouver(famille, fichier_windows) else {
                continue;
            };
            if fichiers_vus.contains(&chemin) {
                continue;
            }
            let Ok(octets) = std::fs::read(&chemin) else {
                continue;
            };
            let Ok(fonte) = FontArc::try_from_vec(octets.clone()) else {
                continue;
            };
            fichiers_vus.push(chemin);
            liste.push((cle.to_string(), nom.to_string()));
            donnees.insert(cle.to_string(), octets);
            fontes.insert(cle.to_string(), fonte);
        }

        Polices(Arc::new(Interne {
            liste,
            donnees,
            fontes,
            standard,
        }))
    }

    /// Déclare les polices à egui (à faire une fois, au démarrage).
    pub fn installer(&self, ctx: &egui::Context) {
        let mut definitions = egui::FontDefinitions::default();
        for (cle, octets) in &self.0.donnees {
            definitions.font_data.insert(
                cle.clone(),
                egui::FontData::from_owned(octets.clone()).into(),
            );
            definitions.families.insert(
                egui::FontFamily::Name(cle.as_str().into()),
                vec![
                    cle.clone(),
                    "Ubuntu-Light".to_string(),
                    "NotoEmoji-Regular".to_string(),
                    "emoji-icon-font".to_string(),
                ],
            );
        }
        ctx.set_fonts(definitions);
    }

    pub fn liste(&self) -> &[(String, String)] {
        &self.0.liste
    }

    pub fn nom(&self, cle: &str) -> &str {
        self.0
            .liste
            .iter()
            .find(|(c, _)| c == cle)
            .map_or(t!("Standard", "Default"), |(_, n)| n.as_str())
    }

    /// La fonte pour l'image finale (la standard si la clé est inconnue).
    pub fn fonte(&self, cle: &str) -> Option<&FontArc> {
        self.0.fontes.get(cle).or(self.0.standard.as_ref())
    }

    /// La famille egui pour l'aperçu (la standard si la clé est inconnue,
    /// pour ne jamais demander à egui une famille qu'il ne connaît pas).
    pub fn famille(&self, cle: &str) -> egui::FontFamily {
        if self.0.fontes.contains_key(cle) {
            egui::FontFamily::Name(cle.into())
        } else {
            egui::FontFamily::Proportional
        }
    }

    pub fn id(&self, taille: f32, cle: &str) -> egui::FontId {
        egui::FontId::new(taille, self.famille(cle))
    }
}

#[cfg(target_os = "linux")]
fn trouver(famille: &str, _fichier_windows: &str) -> Option<PathBuf> {
    let sortie = std::process::Command::new("fc-match")
        .args(["-f", "%{file}|%{family}", famille])
        .output()
        .ok()?;
    let texte = String::from_utf8_lossy(&sortie.stdout);
    let (fichier, familles) = texte.split_once('|')?;
    // fc-match renvoie toujours « quelque chose » : on vérifie que c'est la bonne.
    let voulue = famille.split(':').next()?.to_lowercase();
    if !familles.to_lowercase().contains(&voulue) {
        return None;
    }
    let chemin = PathBuf::from(fichier);
    chemin.exists().then_some(chemin)
}

#[cfg(not(target_os = "linux"))]
fn trouver(_famille: &str, fichier_windows: &str) -> Option<PathBuf> {
    let dossier = std::env::var_os("WINDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("C:\\Windows"));
    let chemin = dossier.join("Fonts").join(fichier_windows);
    chemin.exists().then_some(chemin)
}
