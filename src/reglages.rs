//! Réglages de Capto, gardés d'une session à l'autre dans
//! `~/.config/capto/reglages.json`. Tout est optionnel dans le fichier :
//! un réglage absent (ancienne version) prend sa valeur par défaut.

use crate::effets::OptionsEffets;
use crate::montage::{OptionsExport, Qualite};
use crate::polices::Polices;
use crate::rendu::{self, Effets, Forme};
use crate::sortie::FormatImage;
use crate::theme::{self, Accent};
use eframe::egui::{pos2, Color32};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Coin {
    HautGauche,
    HautDroite,
    BasGauche,
    #[default]
    BasDroite,
}

impl Coin {
    pub const TOUS: [Coin; 4] = [
        Coin::HautGauche,
        Coin::HautDroite,
        Coin::BasGauche,
        Coin::BasDroite,
    ];

    pub fn nom(self) -> &'static str {
        match self {
            Coin::HautGauche => t!("En haut à gauche", "Top left"),
            Coin::HautDroite => t!("En haut à droite", "Top right"),
            Coin::BasGauche => t!("En bas à gauche", "Bottom left"),
            Coin::BasDroite => t!("En bas à droite", "Bottom right"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum TailleFiligrane {
    Petite,
    #[default]
    Moyenne,
    Grande,
}

impl TailleFiligrane {
    pub const TOUTES: [TailleFiligrane; 3] = [
        TailleFiligrane::Petite,
        TailleFiligrane::Moyenne,
        TailleFiligrane::Grande,
    ];

    pub fn nom(self) -> &'static str {
        match self {
            TailleFiligrane::Petite => t!("Petite", "Small"),
            TailleFiligrane::Moyenne => t!("Moyenne", "Medium"),
            TailleFiligrane::Grande => t!("Grande", "Large"),
        }
    }

    /// Fraction du petit côté de l'image.
    fn fraction(self) -> f32 {
        match self {
            TailleFiligrane::Petite => 0.025,
            TailleFiligrane::Moyenne => 0.035,
            TailleFiligrane::Grande => 0.05,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum CouleurFiligrane {
    #[default]
    Blanc,
    Noir,
    Accent,
}

impl CouleurFiligrane {
    pub const TOUTES: [CouleurFiligrane; 3] = [
        CouleurFiligrane::Blanc,
        CouleurFiligrane::Noir,
        CouleurFiligrane::Accent,
    ];

    pub fn nom(self) -> &'static str {
        match self {
            CouleurFiligrane::Blanc => t!("Blanc", "White"),
            CouleurFiligrane::Noir => t!("Noir", "Black"),
            CouleurFiligrane::Accent => t!("Couleur d'accent", "Accent color"),
        }
    }

    fn couleur(self) -> Color32 {
        // Un peu transparent : un filigrane ne doit pas crier.
        let c = match self {
            CouleurFiligrane::Blanc => Color32::WHITE,
            CouleurFiligrane::Noir => Color32::BLACK,
            CouleurFiligrane::Accent => theme::accent(),
        };
        Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 190)
    }
}

/// Texte posé dans un coin de chaque capture (modifiable dans l'éditeur).
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Filigrane {
    pub actif: bool,
    pub texte: String,
    pub coin: Coin,
    pub taille: TailleFiligrane,
    pub couleur: CouleurFiligrane,
    /// Aussi incrusté dans les vidéos enregistrées.
    pub videos: bool,
}

impl Default for Filigrane {
    fn default() -> Self {
        Self {
            actif: false,
            texte: "© Capto".to_string(),
            coin: Coin::default(),
            taille: TailleFiligrane::default(),
            couleur: CouleurFiligrane::default(),
            videos: false,
        }
    }
}

impl Filigrane {
    /// Pour une vidéo de `largeur` × `hauteur` : l'image du texte (fond
    /// transparent) et la position pour le filtre « overlay » de ffmpeg.
    pub fn pour_video(
        &self,
        largeur: u32,
        hauteur: u32,
        polices: &Polices,
    ) -> Option<(image::RgbaImage, String)> {
        let texte = self.texte.trim();
        if !self.videos || texte.is_empty() {
            return None;
        }
        let taille = (largeur.min(hauteur) as f32 * self.taille.fraction()).clamp(12.0, 64.0);
        let image = rendu::image_texte(texte, taille, self.couleur.couleur(), polices.fonte("")?);
        let m = (taille * 0.8).max(10.0).round() as u32;
        let position = match self.coin {
            Coin::HautGauche => format!("{m}:{m}"),
            Coin::HautDroite => format!("W-w-{m}:{m}"),
            Coin::BasGauche => format!("{m}:H-h-{m}"),
            Coin::BasDroite => format!("W-w-{m}:H-h-{m}"),
        };
        Some((image, position))
    }

    /// La forme Texte à ajouter sur une image de `largeur` × `hauteur`.
    pub fn forme(&self, largeur: u32, hauteur: u32, polices: &Polices) -> Option<Forme> {
        let texte = self.texte.trim();
        if !self.actif || texte.is_empty() {
            return None;
        }
        let petit_cote = largeur.min(hauteur) as f32;
        let taille = (petit_cote * self.taille.fraction()).clamp(12.0, 64.0);
        let mesure = polices
            .fonte("")
            .map(|f| rendu::taille_texte(texte, taille, f))
            .unwrap_or_else(|| {
                eframe::egui::vec2(texte.chars().count() as f32 * taille * 0.55, taille * 1.2)
            });
        let marge = (taille * 0.8).max(10.0);
        let (l, h) = (largeur as f32, hauteur as f32);
        let x = match self.coin {
            Coin::HautGauche | Coin::BasGauche => marge,
            Coin::HautDroite | Coin::BasDroite => l - marge - mesure.x,
        };
        let y = match self.coin {
            Coin::HautGauche | Coin::HautDroite => marge,
            Coin::BasGauche | Coin::BasDroite => h - marge - mesure.y,
        };
        Some(Forme::Texte {
            pos: pos2(x.max(0.0), y.max(0.0)),
            texte: texte.to_string(),
            couleur: self.couleur.couleur(),
            taille,
            police: String::new(),
        })
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Reglages {
    // Capture
    pub copie_auto: bool,
    pub sauvegarde_auto: bool,
    pub editeur_auto: bool,
    pub delai: u32,
    pub format_image: FormatImage,
    pub son: bool,
    pub flash: bool,
    /// Effets posés d'office sur chaque nouvelle capture.
    pub effets_auto: Effets,
    pub filigrane: Filigrane,
    // Vidéo
    pub micro: bool,
    pub qualite: Qualite,
    pub ips: u32,
    pub export: OptionsExport,
    pub effets_video: OptionsEffets,
    // Apparence / système
    pub accent: Accent,
    pub langue: crate::langue::Langue,
    pub demarrage: bool,
    /// Widget affiché en haut de l'écran (sinon : raccourcis et menu seulement).
    pub widget: bool,
    pub webcam: Webcam,
    pub raccourcis: Raccourcis,
    /// Accueil de la première ouverture déjà vu. Absent d'un fichier existant :
    /// vrai, pour ne pas le montrer à qui utilise déjà Capto.
    #[serde(default = "vrai")]
    pub accueil_vu: bool,
    /// Lancement au démarrage déjà activé d'office une fois (0.12.1) ;
    /// ensuite, le choix de l'utilisateur fait foi.
    #[serde(default)]
    pub demarrage_impose: bool,
    /// Widget déjà affiché d'office une fois (0.12.4) ; ensuite, le choix
    /// de l'utilisateur fait foi.
    #[serde(default)]
    pub widget_impose: bool,
    /// Rapports de plantage envoyés tout seuls (sinon : bannière).
    #[serde(default = "vrai")]
    pub envoi_plantages: bool,
}

fn vrai() -> bool {
    true
}

impl Default for Reglages {
    fn default() -> Self {
        Self {
            copie_auto: true,
            sauvegarde_auto: true,
            editeur_auto: true,
            delai: 0,
            format_image: FormatImage::Png,
            son: true,
            flash: true,
            effets_auto: Effets::default(),
            filigrane: Filigrane::default(),
            micro: false,
            qualite: Qualite::Normale,
            ips: 30,
            export: OptionsExport::default(),
            effets_video: OptionsEffets::default(),
            accent: Accent::Orange,
            langue: crate::langue::Langue::Systeme,
            demarrage: true,
            widget: true,
            webcam: Webcam::default(),
            raccourcis: Raccourcis::default(),
            accueil_vu: false,
            demarrage_impose: false,
            widget_impose: false,
            envoi_plantages: true,
        }
    }
}

fn fichier() -> Option<PathBuf> {
    Some(crate::securite::dossier_config()?.join("reglages.json"))
}

impl Reglages {
    pub fn charger() -> Self {
        fichier()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .map(|t| Self::lire(&t))
            .unwrap_or_default()
    }

    /// Une valeur inconnue (version plus récente, fichier modifié à la main)
    /// ne fait perdre que son propre réglage, pas tous les autres.
    fn lire(texte: &str) -> Self {
        if let Ok(r) = serde_json::from_str(texte) {
            return r;
        }
        let Ok(serde_json::Value::Object(lus)) = serde_json::from_str(texte) else {
            return Self::default();
        };
        let mut gardes = serde_json::Map::new();
        for (cle, valeur) in lus {
            gardes.insert(cle.clone(), valeur);
            if serde_json::from_value::<Self>(gardes.clone().into()).is_err() {
                gardes.remove(&cle);
            }
        }
        serde_json::from_value(gardes.into()).unwrap_or_default()
    }

    /// Écrit le fichier dans un fil à part (l'interface ne bloque jamais).
    pub fn enregistrer(&self) {
        let Some(f) = fichier() else { return };
        let Ok(texte) = serde_json::to_string_pretty(self) else {
            return;
        };
        enregistrer_texte(f, texte);
    }
}

/// Dernier texte à écrire, et verrou qui empêche deux écritures en même temps
/// (elles partagent le même fichier temporaire).
static DERNIER: Mutex<Option<String>> = Mutex::new(None);
static ECRITURE: Mutex<()> = Mutex::new(());

/// Écrit en arrière-plan ; appelée à chaque image pendant un réglage, seule
/// la version la plus récente est écrite, jamais deux à la fois.
fn enregistrer_texte(f: PathBuf, texte: String) -> std::thread::JoinHandle<()> {
    *DERNIER.lock().unwrap_or_else(PoisonError::into_inner) = Some(texte);
    std::thread::spawn(move || {
        let _verrou = ECRITURE.lock().unwrap_or_else(PoisonError::into_inner);
        let texte = DERNIER.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(texte) = texte {
            // Fichier lisible par l'utilisateur seul (droits 600).
            let _ = crate::securite::ecrire_prive(&f, texte.as_bytes());
        }
    })
}

/// Bulle webcam pendant les enregistrements.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Webcam {
    pub actif: bool,
    /// Ex. « /dev/video0 ».
    pub appareil: String,
    /// Diamètre de la bulle, en pixels.
    pub taille: u32,
    pub miroir: bool,
}

impl Default for Webcam {
    fn default() -> Self {
        Self {
            actif: false,
            appareil: "/dev/video0".to_string(),
            taille: 220,
            miroir: true,
        }
    }
}

/// Raccourcis clavier (syntaxe GNOME, ex. « <Shift>Print ») ; vide = aucun.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Raccourcis {
    pub zone: String,
    pub fenetre: String,
    pub video: String,
}

impl Default for Raccourcis {
    fn default() -> Self {
        Self {
            zone: "Print".to_string(),
            fenetre: "<Alt>Print".to_string(),
            video: "<Ctrl>Print".to_string(),
        }
    }
}

/// Raccourcis proposés dans la liste.
pub const RACCOURCIS_PROPOSES: [&str; 13] = [
    "",
    "Print",
    "<Shift>Print",
    "<Ctrl>Print",
    "<Alt>Print",
    "<Ctrl><Shift>Print",
    "<Super><Shift>s",
    "<Super><Shift>w",
    "<Super><Shift>e",
    "<Super><Shift>r",
    "<Ctrl><Alt>1",
    "<Ctrl><Alt>2",
    "<Ctrl><Alt>3",
];

/// « <Ctrl><Shift>r » → « Ctrl+Maj+R » (pour l'affichage).
pub fn nom_raccourci(r: &str) -> String {
    if r.trim().is_empty() {
        return t!("Aucun", "None").to_string();
    }
    let mut parties = Vec::new();
    let mut reste = r.trim();
    while let Some(debut) = reste.strip_prefix('<') {
        let Some(fin) = debut.find('>') else { break };
        parties.push(match debut[..fin].to_ascii_lowercase().as_str() {
            "ctrl" | "control" | "primary" => "Ctrl".to_string(),
            "shift" => t!("Maj", "Shift").to_string(),
            "alt" => "Alt".to_string(),
            "super" => "Super".to_string(),
            autre => autre.to_string(),
        });
        reste = &debut[fin + 1..];
    }
    parties.push(match reste {
        "Print" => t!("Impr. écran", "Print Screen").to_string(),
        t if t.chars().count() == 1 => t.to_uppercase(),
        t => t.to_string(),
    });
    parties.join("+")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ecritures_simultanees_gardent_la_derniere() {
        let dossier = std::env::temp_dir().join(format!("capto_test_{}", std::process::id()));
        let f = dossier.join("reglages.json");
        let fils: Vec<_> = (0..50)
            .map(|i| enregistrer_texte(f.clone(), format!("{{\"n\":{i}}}")))
            .collect();
        for fil in fils {
            fil.join().unwrap();
        }
        let lu = std::fs::read_to_string(&f).unwrap();
        let _ = std::fs::remove_dir_all(&dossier);
        assert_eq!(lu, "{\"n\":49}");
    }

    #[test]
    fn accueil_seulement_pour_une_nouvelle_installation() {
        assert!(!Reglages::default().accueil_vu);
        let ancien: Reglages = serde_json::from_str("{\"son\":false}").unwrap();
        assert!(ancien.accueil_vu);
    }

    #[test]
    fn valeur_inconnue_ne_perd_pas_les_autres_reglages() {
        let r = Reglages::lire(r#"{"son":false,"format_image":"Avif","ips":60,"accueil_vu":true}"#);
        assert_eq!((r.son, r.ips, r.accueil_vu, r.format_image), (false, 60, true, FormatImage::Png));
        assert!(Reglages::lire("{ abîmé") == Reglages::default());
    }

    #[test]
    fn demarrage_impose_une_seule_fois() {
        assert!(!Reglages::default().demarrage_impose);
        let ancien: Reglages = serde_json::from_str("{\"demarrage\":false}").unwrap();
        assert!(!ancien.demarrage_impose);
        assert!(!ancien.widget_impose);
        assert!(ancien.envoi_plantages);
    }
}
