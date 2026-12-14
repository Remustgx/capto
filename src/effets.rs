//! Effets à l'écran pendant les enregistrements vidéo : clics animés, halo
//! autour du curseur, roulette et touches du clavier.
//!
//! Sous Wayland, une application ne peut ni voir le curseur ni lire le
//! clavier des autres fenêtres. On s'appuie donc sur :
//!   - une petite extension GNOME (« Capto – effets »), qui connaît le curseur,
//!     détecte les clics et dessine toutes les animations à l'écran ;
//!   - la lecture directe des périphériques (/dev/input, groupe `input`) pour
//!     le clavier et la roulette, envoyés à l'extension par D-Bus.

use crate::theme::Accent;
use std::time::{Duration, Instant};

/// Version de l'extension livrée avec ce Capto (voir `Version()` dans extension.js).
const VERSION_EXTENSION: &str = "3";

/// Taille des animations.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum TailleEffets {
    Petite,
    #[default]
    Normale,
    Grande,
}

impl TailleEffets {
    pub const TOUTES: [TailleEffets; 3] = [
        TailleEffets::Petite,
        TailleEffets::Normale,
        TailleEffets::Grande,
    ];

    pub fn nom(self) -> &'static str {
        match self {
            TailleEffets::Petite => t!("Petite", "Small"),
            TailleEffets::Normale => t!("Normale", "Normal"),
            TailleEffets::Grande => t!("Grande", "Large"),
        }
    }

    pub fn echelle(self) -> f64 {
        match self {
            TailleEffets::Petite => 0.75,
            TailleEffets::Normale => 1.0,
            TailleEffets::Grande => 1.45,
        }
    }
}

#[cfg(target_os = "linux")]
pub const UUID: &str = "capto-effets@capto.local";
#[cfg(target_os = "linux")]
const EXTENSION_JS: &str = include_str!("effets/extension.js");
#[cfg(target_os = "linux")]
const METADATA: &str = r#"{
  "uuid": "capto-effets@capto.local",
  "name": "Capto – effets d'enregistrement",
  "description": "Animations des clics, de la roulette et des touches pendant les enregistrements vidéo de Capto.",
  "shell-version": ["45", "46", "47", "48", "49", "50", "51"],
  "version": 3
}
"#;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct OptionsEffets {
    pub clics: bool,
    pub halo: bool,
    pub touches: bool,
    pub roulette: bool,
    /// Traînée de comète derrière le curseur.
    pub comete: bool,
    /// Projecteur : l'écran s'assombrit sauf autour du curseur.
    pub projecteur: bool,
    pub couleur: Accent,
    pub taille: TailleEffets,
    /// Compte à rebours 3-2-1 avant de filmer.
    pub compte_a_rebours: bool,
    /// Montrer aussi le texte tapé (sinon : raccourcis et touches spéciales
    /// seulement, pour qu'aucun mot de passe n'apparaisse dans une vidéo).
    pub texte_tape: bool,
}

impl Default for OptionsEffets {
    fn default() -> Self {
        Self {
            clics: true,
            halo: false,
            touches: false,
            roulette: false,
            comete: false,
            projecteur: false,
            couleur: Accent::Orange,
            taille: TailleEffets::Normale,
            compte_a_rebours: true,
            texte_tape: false,
        }
    }
}

impl OptionsEffets {
    pub fn aucun(&self) -> bool {
        !(self.clics
            || self.halo
            || self.touches
            || self.roulette
            || self.comete
            || self.projecteur)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))] // seul Linux a l'extension GNOME
pub enum EtatExtension {
    /// Installée et chargée par GNOME : tout est prêt.
    Prete,
    /// Une ancienne version tourne : la nouvelle est copiée, se reconnecter
    /// une fois pour la charger.
    AMettreAJour,
    /// Installée, mais GNOME ne l'a pas encore chargée (se reconnecter).
    AReconnecter,
    Absente,
    /// Pas sous GNOME / pas sous Linux.
    Indisponible,
}

/// Ce que l'interface affiche dans les réglages.
#[derive(Clone, Copy, Debug)]
pub struct Etat {
    pub extension: EtatExtension,
    /// Le clavier et la roulette sont-ils lisibles (groupe `input`) ?
    pub peripheriques: bool,
}

pub use imp::{
    autoriser_peripheriques, etat, installer_extension, mettre_a_jour_en_arriere_plan,
    retirer_autorisation, superposition, Session,
};

// ─────────────── Clavier (commun à Linux et Windows) ───────────────

/// Compose ce qu'on affiche : les lettres s'accumulent en mots,
/// les raccourcis s'affichent « Ctrl + Maj + S ».
struct Clavier {
    ctrl: bool,
    maj: bool,
    alt: bool,
    altgr: bool,
    super_: bool,
    texte: String,
    dernier: Instant,
    en_mot: bool,
    texte_tape: bool,
}

impl Default for Clavier {
    fn default() -> Self {
        Self {
            ctrl: false,
            maj: false,
            alt: false,
            altgr: false,
            super_: false,
            texte: String::new(),
            dernier: Instant::now(),
            en_mot: false,
            texte_tape: false,
        }
    }
}

impl Clavier {
    /// `nom` = « KEY_A »… ; `valeur` = 1 appui, 0 relâche, 2 répétition.
    fn evenement(&mut self, nom: &str, valeur: i32) -> Option<String> {
        let appui = valeur != 0;
        match nom {
            "KEY_LEFTCTRL" | "KEY_RIGHTCTRL" => self.ctrl = appui,
            "KEY_LEFTSHIFT" | "KEY_RIGHTSHIFT" => self.maj = appui,
            "KEY_LEFTALT" => self.alt = appui,
            "KEY_RIGHTALT" => self.altgr = appui,
            "KEY_LEFTMETA" | "KEY_RIGHTMETA" => self.super_ = appui,
            _ => {}
        }
        if valeur != 1 || nom.starts_with("BTN_") {
            return None;
        }
        if matches!(
            nom,
            "KEY_LEFTCTRL"
                | "KEY_RIGHTCTRL"
                | "KEY_LEFTSHIFT"
                | "KEY_RIGHTSHIFT"
                | "KEY_LEFTALT"
                | "KEY_RIGHTALT"
                | "KEY_LEFTMETA"
                | "KEY_RIGHTMETA"
        ) {
            return None;
        }

        let caractere = caractere(nom, self.maj);
        let combinaison = self.ctrl || self.alt || self.altgr || self.super_;

        // Mode discret (par défaut) : ce qui s'écrit — lettres, chiffres,
        // AltGr+… (@, €…), retour arrière — ne s'affiche pas. Seuls les
        // raccourcis (Ctrl, Alt, Super) et les touches spéciales restent.
        if !self.texte_tape {
            let raccourci = self.ctrl || self.alt || self.super_;
            let ecriture = caractere.is_some() || nom == "KEY_BACKSPACE";
            if !raccourci && (ecriture || self.altgr) {
                return None;
            }
        }

        // Une lettre, un chiffre, une espace : on construit un mot.
        if let (Some(c), false) = (caractere, combinaison) {
            if !self.en_mot || self.dernier.elapsed() > Duration::from_millis(1500) {
                self.texte.clear();
            }
            self.texte.push(c);
            let n = self.texte.chars().count();
            if n > 28 {
                self.texte = self.texte.chars().skip(n - 28).collect();
            }
            self.en_mot = true;
            self.dernier = Instant::now();
            let affiche = if self.texte.trim().is_empty() {
                "␣".to_string()
            } else {
                self.texte.clone()
            };
            return Some(affiche);
        }

        // Retour arrière pendant un mot : on efface.
        if nom == "KEY_BACKSPACE" && !combinaison && self.en_mot && !self.texte.is_empty() {
            self.texte.pop();
            self.dernier = Instant::now();
            return Some(if self.texte.is_empty() {
                "⌫".to_string()
            } else {
                self.texte.clone()
            });
        }

        // Sinon : touche spéciale ou raccourci.
        self.en_mot = false;
        self.texte.clear();
        let mut parties: Vec<String> = Vec::new();
        if self.ctrl {
            parties.push("Ctrl".into());
        }
        if self.alt {
            parties.push("Alt".into());
        }
        if self.altgr {
            parties.push("AltGr".into());
        }
        if self.super_ {
            parties.push(if cfg!(windows) { "Win" } else { "Super" }.into());
        }
        if self.maj {
            parties.push(t!("Maj", "Shift").into());
        }
        parties.push(nom_touche(nom));
        Some(parties.join(" + "))
    }
}

/// Le caractère d'une touche « imprimable » (disposition QWERTY).
fn caractere(nom: &str, maj: bool) -> Option<char> {
    let reste = nom.strip_prefix("KEY_")?;
    if reste.len() == 1 {
        let c = reste.chars().next()?;
        if c.is_ascii_alphabetic() {
            return Some(if maj { c } else { c.to_ascii_lowercase() });
        }
        if c.is_ascii_digit() {
            return Some(c);
        }
    }
    match reste {
        "SPACE" => Some(' '),
        "DOT" => Some('.'),
        "COMMA" => Some(','),
        "MINUS" => Some('-'),
        "SLASH" => Some('/'),
        "SEMICOLON" => Some(';'),
        "APOSTROPHE" => Some('\''),
        "EQUAL" => Some('='),
        _ => None,
    }
}

/// Nom lisible d'une touche (pour les raccourcis et touches spéciales).
fn nom_touche(nom: &str) -> String {
    let reste = nom.strip_prefix("KEY_").unwrap_or(nom);
    let special = match reste {
        "ENTER" | "KPENTER" => t!("⏎ Entrée", "⏎ Enter"),
        "BACKSPACE" => "⌫",
        "TAB" => "⇥ Tab",
        "ESC" => t!("Échap", "Esc"),
        "DELETE" => t!("Suppr", "Del"),
        "INSERT" => t!("Inser", "Ins"),
        "LEFT" => "←",
        "RIGHT" => "→",
        "UP" => "↑",
        "DOWN" => "↓",
        "HOME" => t!("Début", "Home"),
        "END" => t!("Fin", "End"),
        "PAGEUP" => "Pg ↑",
        "PAGEDOWN" => "Pg ↓",
        "SPACE" => t!("Espace", "Space"),
        "SYSRQ" | "PRINT" => t!("Impr. écran", "PrtSc"),
        "CAPSLOCK" => t!("Verr. Maj", "Caps Lock"),
        _ => "",
    };
    if !special.is_empty() {
        return special.to_string();
    }
    if reste.len() == 1 {
        return reste.to_string();
    }
    // F1…F12 et le reste : tel quel, joliment.
    let mut chars = reste.chars();
    match chars.next() {
        Some(premier) => premier.to_string() + &chars.as_str().to_lowercase(),
        None => String::new(),
    }
}

// ───────────────────────── Linux ─────────────────────────

#[cfg(target_os = "linux")]
mod imp {
    use super::*;
    use std::process::{Command, Stdio};
    use crate::raccourci::{gsettings, gv, liste_gv};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::{self, Sender};
    use std::sync::{Arc, Mutex};
    use std::time::Instant;

    fn dossier_extension() -> Option<std::path::PathBuf> {
        Some(dirs::data_dir()?.join("gnome-shell/extensions").join(UUID))
    }

    fn appel(methode: &str, args: &[String]) -> Result<String, String> {
        let sortie = Command::new("gdbus")
            .args([
                "call",
                "--session",
                "--dest",
                "org.gnome.Shell",
                "--object-path",
                "/org/capto/Effets",
                "--method",
                &format!("org.capto.Effets.{methode}"),
            ])
            .args(args)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| tf!("gdbus introuvable ({e})", "gdbus not found ({e})"))?;
        if sortie.status.success() {
            Ok(String::from_utf8_lossy(&sortie.stdout).trim().to_string())
        } else {
            Err(String::from_utf8_lossy(&sortie.stderr).trim().to_string())
        }
    }

    pub fn etat() -> Etat {
        let extension = if std::env::var_os("GNOME_SETUP_DISPLAY").is_none()
            && !std::env::var("XDG_CURRENT_DESKTOP")
                .unwrap_or_default()
                .to_lowercase()
                .contains("gnome")
        {
            EtatExtension::Indisponible
        } else if let Ok(v) = appel("Version", &[]) {
            // gdbus répond « ('2',) »
            if v.contains(&format!("'{VERSION_EXTENSION}'")) {
                EtatExtension::Prete
            } else {
                EtatExtension::AMettreAJour
            }
        } else if dossier_extension().is_some_and(|d| d.join("extension.js").exists()) {
            EtatExtension::AReconnecter
        } else {
            EtatExtension::Absente
        };
        Etat {
            extension,
            peripheriques: clavier_lisible(),
        }
    }

    fn clavier_lisible() -> bool {
        evdev::enumerate().any(|(_, d)| {
            d.supported_keys()
                .is_some_and(|k| k.contains(evdev::Key::KEY_A))
        })
    }

    /// Si l'extension est déjà installée, recopie la version de ce Capto
    /// (prise en compte à la prochaine ouverture de session).
    pub fn mettre_a_jour_en_arriere_plan() {
        std::thread::spawn(|| {
            let Some(d) = dossier_extension() else { return };
            let js = d.join("extension.js");
            if !js.exists() {
                return;
            }
            if std::fs::read_to_string(&js).ok().as_deref() != Some(EXTENSION_JS) {
                let _ = std::fs::write(&js, EXTENSION_JS);
                let _ = std::fs::write(d.join("metadata.json"), METADATA);
            }
        });
    }

    pub fn installer_extension() -> Result<String, String> {
        let dossier =
            dossier_extension().ok_or_else(|| {
                t!("Dossier ~/.local/share introuvable", "~/.local/share folder not found").to_string()
            })?;
        std::fs::create_dir_all(&dossier).map_err(|e| e.to_string())?;
        std::fs::write(dossier.join("metadata.json"), METADATA).map_err(|e| e.to_string())?;
        std::fs::write(dossier.join("extension.js"), EXTENSION_JS).map_err(|e| e.to_string())?;

        // Activation : par l'outil de GNOME, et directement dans la liste au
        // cas où GNOME ne connaît pas encore l'extension (avant reconnexion).
        let _ = Command::new("gnome-extensions")
            .args(["enable", UUID])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let _ = gsettings(&["set", "org.gnome.shell", "disable-user-extensions", "false"]);
        if let Ok(actuelle) = gsettings(&["get", "org.gnome.shell", "enabled-extensions"]) {
            let mut liste = liste_gv(&actuelle);
            if !liste.iter().any(|u| u == UUID) {
                liste.push(UUID.to_string());
                let valeur = format!(
                    "[{}]",
                    liste.iter().map(|u| gv(u)).collect::<Vec<_>>().join(", ")
                );
                let _ = gsettings(&["set", "org.gnome.shell", "enabled-extensions", &valeur]);
            }
        }

        if appel("Version", &[]).is_ok() {
            Ok(t!("Effets prêts !", "Effects ready!").to_string())
        } else {
            Ok(
                t!(
                    "Extension installée. Déconnecte-toi puis reconnecte-toi une fois pour l'activer.",
                    "Extension installed. Log out and back in once to enable it."
                )
                .to_string(),
            )
        }
    }

    /// Donne à l'utilisateur le droit de lire claviers et souris, tout de
    /// suite (ACL) et après chaque redémarrage (règle udev). Pas besoin de se
    /// reconnecter. Le mot de passe est demandé une fois.
    pub fn autoriser_peripheriques() -> Result<String, String> {
        let utilisateur = std::env::var("USER").map_err(|_| t!("Utilisateur inconnu", "Unknown user").to_string())?;
        if utilisateur.is_empty()
            || !utilisateur
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
        {
            return Err(t!("Nom d'utilisateur inattendu", "Unexpected user name").to_string());
        }
        let script = format!(
            "set -e\n\
             printf '%s\\n' 'SUBSYSTEM==\"input\", KERNEL==\"event*\", RUN+=\"/usr/bin/setfacl -m u:{u}:r /dev/input/%k\"' \
               > /etc/udev/rules.d/70-capto.rules\n\
             udevadm control --reload-rules || true\n\
             for f in /dev/input/event*; do setfacl -m u:{u}:r \"$f\" || true; done\n",
            u = utilisateur
        );
        let statut = Command::new("pkexec")
            .args(["sh", "-c", &script])
            .status()
            .map_err(|e| tf!("pkexec introuvable ({e})", "pkexec not found ({e})"))?;
        if !statut.success() {
            return Err(t!("Autorisation refusée ou annulée.", "Permission denied or cancelled.").to_string());
        }
        if clavier_lisible() {
            Ok(t!(
                "C'est bon : clavier et roulette sont accessibles.",
                "Done: keyboard and scroll wheel are accessible."
            )
            .to_string())
        } else {
            Err(
                t!(
                    "Autorisation donnée, mais le clavier reste illisible (paquet « acl » installé ?).",
                    "Permission granted, but the keyboard is still unreadable (is the “acl” package installed?)."
                )
                .to_string(),
            )
        }
    }

    /// Retire le droit de lire claviers et souris (règle udev + ACL).
    pub fn retirer_autorisation() -> Result<String, String> {
        let utilisateur = std::env::var("USER").map_err(|_| t!("Utilisateur inconnu", "Unknown user").to_string())?;
        if utilisateur.is_empty()
            || !utilisateur
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
        {
            return Err(t!("Nom d'utilisateur inattendu", "Unexpected user name").to_string());
        }
        let script = format!(
            "rm -f /etc/udev/rules.d/70-capto.rules\n\
             udevadm control --reload-rules || true\n\
             for f in /dev/input/event*; do setfacl -x u:{u} \"$f\" 2>/dev/null || true; done\n",
            u = utilisateur
        );
        let statut = Command::new("pkexec")
            .args(["sh", "-c", &script])
            .status()
            .map_err(|e| tf!("pkexec introuvable ({e})", "pkexec not found ({e})"))?;
        if !statut.success() {
            return Err(t!("Retrait annulé.", "Removal cancelled.").to_string());
        }
        Ok(if clavier_lisible() {
            t!(
                "Règle retirée. Si tu fais partie du groupe « input », le clavier reste lisible \
                 (sudo gpasswd -d $USER input).",
                "Rule removed. If you're in the “input” group, the keyboard stays readable \
                 (sudo gpasswd -d $USER input)."
            )
            .to_string()
        } else {
            t!(
                "Autorisation retirée : Capto ne lit plus le clavier ni la souris.",
                "Permission removed: Capto no longer reads the keyboard or mouse."
            )
            .to_string()
        })
    }

    enum Appel {
        Configurer(String, f64, bool, bool),
        Activer(bool, bool),
        Battement,
        Touche(String),
        Roulette(i32),
        Desactiver,
    }

    /// Les effets d'un enregistrement : actifs tant que la session vit.
    pub struct Session {
        arret: Arc<AtomicBool>,
        envoi: Sender<Appel>,
    }

    impl Session {
        pub fn demarrer(o: OptionsEffets) -> Self {
            let arret = Arc::new(AtomicBool::new(false));
            let (envoi, reception) = mpsc::channel::<Appel>();

            // Un seul fil parle à GNOME, dans l'ordre.
            std::thread::spawn(move || {
                while let Ok(a) = reception.recv() {
                    let (methode, args): (&str, Vec<String>) = match &a {
                        Appel::Configurer(rgb, e, comete, projecteur) => (
                            "Configurer",
                            vec![
                                gv(rgb),
                                format!("{e:.2}"),
                                comete.to_string(),
                                projecteur.to_string(),
                            ],
                        ),
                        Appel::Activer(c, h) => ("Activer", vec![c.to_string(), h.to_string()]),
                        Appel::Battement => ("Battement", vec![]),
                        Appel::Touche(t) => ("Touche", vec![gv(t)]),
                        // « @i -1 » : un nombre négatif seul serait pris pour une option de gdbus.
                        Appel::Roulette(s) => ("Roulette", vec![format!("@i {s}")]),
                        Appel::Desactiver => ("Desactiver", vec![]),
                    };
                    let _ = appel(methode, &args);
                    if matches!(a, Appel::Desactiver) {
                        break;
                    }
                }
            });

            // (Une ancienne extension ne connaît pas « Configurer » : l'appel
            // échoue sans gêner, les effets de base marchent quand même.)
            let c = o.couleur.couleur();
            let _ = envoi.send(Appel::Configurer(
                format!("{},{},{}", c.r(), c.g(), c.b()),
                o.taille.echelle(),
                o.comete,
                o.projecteur,
            ));
            let _ = envoi.send(Appel::Activer(o.clics, o.halo));

            // Battement de cœur : sans lui, l'extension s'arrête seule.
            {
                let (arret, envoi) = (arret.clone(), envoi.clone());
                std::thread::spawn(move || {
                    while !arret.load(Ordering::Relaxed) {
                        let _ = envoi.send(Appel::Battement);
                        std::thread::sleep(Duration::from_secs(1));
                    }
                });
            }

            if o.touches || o.roulette {
                let clavier = Arc::new(Mutex::new(Clavier {
                    texte_tape: o.texte_tape,
                    ..Clavier::default()
                }));
                for (_, appareil) in evdev::enumerate() {
                    let touches = appareil.supported_keys();
                    let a_touches =
                        o.touches && touches.is_some_and(|k| k.contains(evdev::Key::KEY_A));
                    let rel = appareil.supported_relative_axes();
                    let molette =
                        rel.is_some_and(|r| r.contains(evdev::RelativeAxisType::REL_WHEEL));
                    let trackpoint = rel
                        .is_some_and(|r| r.contains(evdev::RelativeAxisType::REL_Y))
                        && touches.is_some_and(|k| k.contains(evdev::Key::BTN_MIDDLE));
                    let pave = appareil
                        .supported_absolute_axes()
                        .is_some_and(|a| a.contains(evdev::AbsoluteAxisType::ABS_Y))
                        && touches.is_some_and(|k| k.contains(evdev::Key::BTN_TOOL_DOUBLETAP));
                    let a_roulette = o.roulette && (molette || trackpoint || pave);
                    if !a_touches && !a_roulette {
                        continue;
                    }
                    let (arret, envoi, clavier) = (arret.clone(), envoi.clone(), clavier.clone());
                    std::thread::spawn(move || {
                        lire(appareil, a_touches, a_roulette, arret, envoi, clavier)
                    });
                }
            }

            Session { arret, envoi }
        }
    }

    /// Linux : c'est l'extension GNOME qui dessine.
    pub fn superposition(_ctx: &eframe::egui::Context) {}

    impl Drop for Session {
        fn drop(&mut self) {
            self.arret.store(true, Ordering::Relaxed);
            let _ = self.envoi.send(Appel::Desactiver);
        }
    }

    /// Repère le défilement, quelle que soit sa source.
    #[derive(Default)]
    struct Defilement {
        deux_doigts: bool,
        dernier_y: Option<i32>,
        cumul_pave: i32,
        milieu: bool,
        cumul_trackpoint: i32,
    }

    fn lire(
        mut appareil: evdev::Device,
        touches: bool,
        roulette: bool,
        arret: Arc<AtomicBool>,
        envoi: Sender<Appel>,
        clavier: Arc<Mutex<Clavier>>,
    ) {
        // Seuils : ~4 mm de glissement à deux doigts, quelques crans de TrackPoint.
        let seuil_pave = 150; // unités du pavé tactile (≈ 4 mm)
        const SEUIL_TRACKPOINT: i32 = 25;

        let mut d = Defilement::default();
        let mut derniere = Instant::now() - Duration::from_secs(1);
        let mut signaler = |sens: i32, envoi: &Sender<Appel>| {
            if derniere.elapsed() > Duration::from_millis(70) {
                derniere = Instant::now();
                let _ = envoi.send(Appel::Roulette(sens));
            }
        };

        // shortcut: fetch_events() bloque, donc un appareil inactif garde son fil
        // et son /dev/input ouverts après l'arrêt (le non-bloquant demande libc/nix,
        // absents) ; à revoir si les fils s'accumulent (evdev ≥ 0.13 ou dépendance libc).
        while !arret.load(Ordering::Relaxed) {
            let Ok(evenements) = appareil.fetch_events() else {
                return;
            };
            for ev in evenements {
                if arret.load(Ordering::Relaxed) {
                    return;
                }
                match ev.kind() {
                    // Défilement : doigts posés, bouton du milieu (TrackPoint).
                    evdev::InputEventKind::Key(k)
                        if roulette && k == evdev::Key::BTN_TOOL_DOUBLETAP =>
                    {
                        d.deux_doigts = ev.value() != 0;
                        d.dernier_y = None;
                        d.cumul_pave = 0;
                    }
                    evdev::InputEventKind::Key(k) if roulette && k == evdev::Key::BTN_MIDDLE => {
                        d.milieu = ev.value() != 0;
                        d.cumul_trackpoint = 0;
                    }
                    evdev::InputEventKind::Key(touche) if touches => {
                        let nom = format!("{touche:?}");
                        let texte = clavier
                            .lock()
                            .ok()
                            .and_then(|mut c| c.evenement(&nom, ev.value()));
                        if let Some(t) = texte {
                            let _ = envoi.send(Appel::Touche(t));
                        }
                    }
                    // Vraie molette de souris.
                    evdev::InputEventKind::RelAxis(axe)
                        if roulette && axe == evdev::RelativeAxisType::REL_WHEEL =>
                    {
                        signaler(ev.value().signum(), &envoi);
                    }
                    // TrackPoint : bouton du milieu tenu + mouvement vertical.
                    evdev::InputEventKind::RelAxis(axe)
                        if roulette && d.milieu && axe == evdev::RelativeAxisType::REL_Y =>
                    {
                        d.cumul_trackpoint += ev.value();
                        if d.cumul_trackpoint.abs() >= SEUIL_TRACKPOINT {
                            signaler(-d.cumul_trackpoint.signum(), &envoi);
                            d.cumul_trackpoint = 0;
                        }
                    }
                    // Pavé tactile : deux doigts qui glissent verticalement.
                    evdev::InputEventKind::AbsAxis(axe)
                        if roulette && d.deux_doigts && axe == evdev::AbsoluteAxisType::ABS_Y =>
                    {
                        let y = ev.value();
                        if let Some(avant) = d.dernier_y {
                            d.cumul_pave += y - avant;
                            if d.cumul_pave.abs() >= seuil_pave {
                                signaler(-d.cumul_pave.signum(), &envoi);
                                d.cumul_pave = 0;
                            }
                        }
                        d.dernier_y = Some(y);
                    }
                    _ => {}
                }
            }
        }
    }
}

// ───────────────────────── Windows ─────────────────────────
//
// Souris et clavier : « hooks » bas niveau de Windows (aucun droit spécial).
// Dessin : une fenêtre transparente, traversée par la souris, posée sur
// l'écran filmé ; ffmpeg la filme avec le reste.

#[cfg(target_os = "windows")]
mod imp {
    use super::*;
    use eframe::egui::{self, pos2, vec2, Color32, Stroke};
    use std::collections::{HashSet, VecDeque};
    use std::sync::Mutex;

    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }
    #[repr(C)]
    struct InfoSouris {
        pt: Point,
        donnee: u32,
        drapeaux: u32,
        temps: u32,
        extra: usize,
    }
    #[repr(C)]
    struct InfoTouche {
        vk: u32,
        scan: u32,
        drapeaux: u32,
        temps: u32,
        extra: usize,
    }
    #[repr(C)]
    struct Msg {
        hwnd: isize,
        message: u32,
        wparam: usize,
        lparam: isize,
        temps: u32,
        pt: Point,
        prive: u32,
    }
    type Procedure = unsafe extern "system" fn(i32, usize, isize) -> isize;
    #[link(name = "user32")]
    extern "system" {
        fn SetWindowsHookExW(id: i32, p: Procedure, module: isize, fil: u32) -> isize;
        fn UnhookWindowsHookEx(h: isize) -> i32;
        fn CallNextHookEx(h: isize, code: i32, w: usize, l: isize) -> isize;
        fn GetMessageW(m: *mut Msg, hwnd: isize, min: u32, max: u32) -> i32;
        fn PostThreadMessageW(fil: u32, message: u32, w: usize, l: isize) -> i32;
        fn GetCursorPos(p: *mut Point) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentThreadId() -> u32;
        fn GetModuleHandleW(nom: *const u16) -> isize;
    }

    /// Ce qui est à dessiner, rempli par les hooks, lu à chaque image.
    struct Vue {
        o: OptionsEffets,
        souris: (i32, i32),
        traine: VecDeque<((i32, i32), Instant)>,
        /// (position, bouton 0 gauche / 1 droit / 2 milieu, moment)
        clics: Vec<((i32, i32), u8, Instant)>,
        texte: Option<(String, Instant)>,
        roulette: Option<(i32, Instant)>,
        clavier: Clavier,
        enfoncees: HashSet<u32>,
        ctx: Option<egui::Context>,
    }

    static VUE: Mutex<Option<Vue>> = Mutex::new(None);

    fn avec_vue(f: impl FnOnce(&mut Vue)) {
        if let Some(v) = VUE.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            f(v);
        }
    }

    unsafe extern "system" fn hook_souris(code: i32, w: usize, l: isize) -> isize {
        if code >= 0 {
            let s = &*(l as *const InfoSouris);
            let p = (s.pt.x, s.pt.y);
            avec_vue(|v| {
                let maintenant = Instant::now();
                v.souris = p;
                let bouton = match w as u32 {
                    0x201 => Some(0),
                    0x204 => Some(1),
                    0x207 => Some(2),
                    _ => None,
                };
                let visible = match w as u32 {
                    0x200 => {
                        if v.o.comete {
                            v.traine.push_back((p, maintenant));
                        }
                        v.o.halo || v.o.comete || v.o.projecteur
                    }
                    0x20A if v.o.roulette => {
                        let cran = (s.donnee >> 16) as u16 as i16;
                        v.roulette = Some((i32::from(cran).signum(), maintenant));
                        true
                    }
                    _ if v.o.clics => bouton.is_some_and(|b| {
                        v.clics.push((p, b, maintenant));
                        true
                    }),
                    _ => false,
                };
                if visible {
                    if let Some(c) = &v.ctx {
                        // Au plus ~60 images/s : une souris rapide envoie jusqu'à
                        // 1000 mouvements/s (sans vsync, autant de dessins).
                        c.request_repaint_after(std::time::Duration::from_millis(16));
                    }
                }
            });
        }
        CallNextHookEx(0, code, w, l)
    }

    unsafe extern "system" fn hook_clavier(code: i32, w: usize, l: isize) -> isize {
        if code >= 0 {
            let k = &*(l as *const InfoTouche);
            // AltGr : Windows ajoute un faux Ctrl gauche (scan 0x21D).
            let faux_ctrl = k.vk == 0xA2 && k.scan == 0x21D;
            if let (false, Some(nom)) = (faux_ctrl, nom_vk(k.vk)) {
                let appui = matches!(w as u32, 0x100 | 0x104);
                avec_vue(|v| {
                    let valeur = if !appui {
                        v.enfoncees.remove(&k.vk);
                        0
                    } else if v.enfoncees.insert(k.vk) {
                        1
                    } else {
                        2
                    };
                    if let Some(t) = v.clavier.evenement(&nom, valeur) {
                        v.texte = Some((t, Instant::now()));
                        if let Some(c) = &v.ctx {
                            c.request_repaint();
                        }
                    }
                });
            }
        }
        CallNextHookEx(0, code, w, l)
    }

    /// Code de touche Windows → nom façon Linux (« KEY_A »), que `Clavier` comprend.
    fn nom_vk(vk: u32) -> Option<String> {
        let nom = match vk {
            0x30..=0x39 | 0x41..=0x5A => return Some(format!("KEY_{}", char::from(vk as u8))),
            0x60..=0x69 => return Some(format!("KEY_{}", vk - 0x60)),
            0x70..=0x7B => return Some(format!("KEY_F{}", vk - 0x6F)),
            0x20 => "SPACE",
            0x0D => "ENTER",
            0x08 => "BACKSPACE",
            0x09 => "TAB",
            0x1B => "ESC",
            0x2E => "DELETE",
            0x2D => "INSERT",
            0x25 => "LEFT",
            0x26 => "UP",
            0x27 => "RIGHT",
            0x28 => "DOWN",
            0x24 => "HOME",
            0x23 => "END",
            0x21 => "PAGEUP",
            0x22 => "PAGEDOWN",
            0x2C => "SYSRQ",
            0x14 => "CAPSLOCK",
            0xA0 => "LEFTSHIFT",
            0xA1 => "RIGHTSHIFT",
            0xA2 => "LEFTCTRL",
            0xA3 => "RIGHTCTRL",
            0xA4 => "LEFTALT",
            0xA5 => "RIGHTALT",
            0x5B => "LEFTMETA",
            0x5C => "RIGHTMETA",
            0xBA => "SEMICOLON",
            0xBB => "EQUAL",
            0xBC => "COMMA",
            0xBD => "MINUS",
            0xBE => "DOT",
            0xBF => "SLASH",
            0xDE => "APOSTROPHE",
            _ => return None,
        };
        Some(format!("KEY_{nom}"))
    }

    pub fn etat() -> Etat {
        Etat {
            extension: EtatExtension::Indisponible,
            peripheriques: true,
        }
    }

    fn rien_a_faire() -> Result<String, String> {
        Ok(t!("Rien à installer sous Windows.", "Nothing to install on Windows.").to_string())
    }

    pub fn installer_extension() -> Result<String, String> {
        rien_a_faire()
    }

    pub fn autoriser_peripheriques() -> Result<String, String> {
        rien_a_faire()
    }

    pub fn retirer_autorisation() -> Result<String, String> {
        rien_a_faire()
    }

    pub fn mettre_a_jour_en_arriere_plan() {
        let _ = VERSION_EXTENSION;
    }

    /// Les effets d'un enregistrement : actifs tant que la session vit.
    pub struct Session {
        fil: u32,
    }

    impl Session {
        pub fn demarrer(o: OptionsEffets) -> Self {
            let mut p = Point { x: 0, y: 0 };
            unsafe { GetCursorPos(&mut p) };
            *VUE.lock().unwrap_or_else(|e| e.into_inner()) = Some(Vue {
                o,
                souris: (p.x, p.y),
                traine: VecDeque::new(),
                clics: Vec::new(),
                texte: None,
                roulette: None,
                clavier: Clavier {
                    texte_tape: o.texte_tape,
                    ..Clavier::default()
                },
                enfoncees: HashSet::new(),
                ctx: None,
            });
            let (envoi, reception) = std::sync::mpsc::channel();
            // Les hooks bas niveau ont besoin d'un fil qui lit ses messages.
            std::thread::spawn(move || unsafe {
                let module = GetModuleHandleW(std::ptr::null());
                let souris = SetWindowsHookExW(14, hook_souris, module, 0);
                let clavier = if o.touches {
                    SetWindowsHookExW(13, hook_clavier, module, 0)
                } else {
                    0
                };
                let _ = envoi.send(GetCurrentThreadId());
                let mut m: Msg = std::mem::zeroed();
                while GetMessageW(&mut m, 0, 0, 0) > 0 {}
                for h in [souris, clavier] {
                    if h != 0 {
                        UnhookWindowsHookEx(h);
                    }
                }
            });
            Session {
                fil: reception.recv().unwrap_or(0),
            }
        }
    }

    impl Drop for Session {
        fn drop(&mut self) {
            unsafe { PostThreadMessageW(self.fil, 0x0012, 0, 0) }; // WM_QUIT
            *VUE.lock().unwrap_or_else(|e| e.into_inner()) = None;
        }
    }

    /// Dessine les effets en cours (à appeler à chaque image).
    /// Désactivée : pour laisser passer les clics, winit rend la fenêtre
    /// « layered » (WS_EX_LAYERED) ; dessinée en OpenGL, elle devient alors
    /// opaque et couvre l'écran de noir pendant tout l'enregistrement.
    /// À réactiver une fois la transparence vérifiée.
    const SUPERPOSITION_ACTIVE: bool = false;

    pub fn superposition(ctx: &egui::Context) {
        if !SUPERPOSITION_ACTIVE {
            return;
        }
        let mut garde = VUE.lock().unwrap_or_else(|e| e.into_inner());
        let Some(v) = garde.as_mut() else { return };
        if v.ctx.is_none() {
            v.ctx = Some(ctx.clone());
        }
        let maintenant = Instant::now();
        let age = |t: Instant| maintenant.duration_since(t).as_secs_f32();
        v.traine.retain(|(_, t)| age(*t) < 0.35);
        v.clics.retain(|(_, _, t)| age(*t) < 0.45);
        if v.texte.as_ref().is_some_and(|(_, t)| age(*t) > 1.6) {
            v.texte = None;
        }
        if v.roulette.is_some_and(|(_, t)| age(t) > 0.5) {
            v.roulette = None;
        }

        // Une copie de ce qu'il faut dessiner, puis le verrou est rendu : les
        // hooks (souris et clavier de tout Windows) l'attendaient pendant tout
        // le dessin, et la souris ralentissait partout pendant l'enregistrement.
        struct Copie {
            o: OptionsEffets,
            souris: (i32, i32),
            traine: VecDeque<((i32, i32), Instant)>,
            clics: Vec<((i32, i32), u8, Instant)>,
            texte: Option<(String, Instant)>,
            roulette: Option<(i32, Instant)>,
        }
        let v = Copie {
            o: v.o,
            souris: v.souris,
            traine: v.traine.clone(),
            clics: v.clics.clone(),
            texte: v.texte.clone(),
            roulette: v.roulette,
        };
        drop(garde);

        let ecran = crate::capture::ecran();
        let (ox, oy, f) = ecran.map_or((0, 0, ctx.pixels_per_point()), |e| (e.x, e.y, e.f));
        let mut fenetre = egui::ViewportBuilder::default()
            .with_title("Capto – effets")
            .with_active(false) // ne pas voler le clavier à l'appli filmée
            .with_fullscreen(true)
            .with_decorations(false)
            .with_transparent(true)
            .with_mouse_passthrough(true)
            .with_taskbar(false)
            .with_window_level(egui::WindowLevel::AlwaysOnTop);
        if let Some(e) = ecran {
            let (position, taille) = crate::capture::fenetre_sur(&e, ctx.zoom_factor());
            fenetre = fenetre.with_position(position).with_inner_size(taille);
        }
        let point = |(x, y): (i32, i32)| pos2((x - ox) as f32 / f, (y - oy) as f32 / f);
        let e: f32 = v.o.taille.echelle() as f32;
        let couleur = v.o.couleur.couleur();
        let alpha = |c: Color32, a: f32| {
            Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0) as u8)
        };

        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("capto-effets"),
            fenetre,
            |ctx, _| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::none())
                    .show(ctx, |ui| {
                        let p = ui.painter();
                        let tout = ctx.screen_rect();
                        let curseur = point(v.souris);
                        if v.o.projecteur {
                            // Un anneau immense : tout s'assombrit sauf autour du curseur.
                            let large = 6000.0;
                            p.circle_stroke(
                                curseur,
                                110.0 * e + large / 2.0,
                                Stroke::new(large, Color32::from_black_alpha(140)),
                            );
                        }
                        let n = v.traine.len().max(1) as f32;
                        for (i, (q, t)) in v.traine.iter().enumerate() {
                            let force = (1.0 - age(*t) / 0.35) * (i as f32 + 1.0) / n;
                            p.circle_filled(point(*q), (3.0 + 6.0 * force) * e, alpha(couleur, force * 0.8));
                        }
                        if v.o.halo {
                            p.circle_filled(curseur, 26.0 * e, alpha(couleur, 0.25));
                            p.circle_stroke(curseur, 26.0 * e, Stroke::new(2.0 * e, alpha(couleur, 0.7)));
                        }
                        for (q, bouton, t) in &v.clics {
                            let x = age(*t) / 0.45;
                            let c = match bouton {
                                2 => Color32::WHITE,
                                _ => couleur,
                            };
                            let r = (10.0 + 28.0 * x) * e;
                            p.circle_stroke(point(*q), r, Stroke::new(3.0 * e, alpha(c, 1.0 - x)));
                            if *bouton == 1 {
                                // Clic droit : deux anneaux.
                                p.circle_stroke(point(*q), r * 0.6, Stroke::new(2.0 * e, alpha(c, 1.0 - x)));
                            }
                        }
                        if let Some((sens, t)) = v.roulette {
                            let force = 1.0 - age(t) / 0.5;
                            let c = curseur + vec2(28.0, -28.0) * e;
                            let s = -(sens as f32) * 9.0 * e; // molette vers le haut = flèche vers le haut
                            p.add(egui::Shape::convex_polygon(
                                vec![c + vec2(0.0, s), c + vec2(-8.0 * e, -s * 0.2), c + vec2(8.0 * e, -s * 0.2)],
                                alpha(couleur, force),
                                Stroke::NONE,
                            ));
                        }
                        if let Some((texte, t)) = &v.texte {
                            let force = ((1.6 - age(*t)) / 0.3).min(1.0);
                            let galet = p.layout_no_wrap(
                                texte.clone(),
                                egui::FontId::proportional(26.0 * e),
                                alpha(Color32::WHITE, force),
                            );
                            let centre = tout.center_bottom() - vec2(0.0, 90.0 * e);
                            let cadre = egui::Rect::from_center_size(centre, galet.size() + vec2(36.0, 20.0) * e);
                            p.rect_filled(cadre, 12.0 * e, Color32::from_black_alpha((190.0 * force) as u8));
                            p.galley(cadre.center() - galet.size() / 2.0, galet, Color32::WHITE);
                        }
                    });
            },
        );
        let anime = !v.traine.is_empty() || !v.clics.is_empty() || v.texte.is_some() || v.roulette.is_some();
        if anime {
            ctx.request_repaint_after(std::time::Duration::from_millis(16));
        }
    }
}

// ───────────────────────── Autres systèmes ─────────────────────────

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
mod imp {
    use super::*;

    pub fn etat() -> Etat {
        Etat {
            extension: EtatExtension::Indisponible,
            peripheriques: false,
        }
    }

    pub fn installer_extension() -> Result<String, String> {
        Err(t!(
            "Effets pas encore disponibles sous Windows",
            "Effects aren't available on Windows yet"
        )
        .to_string())
    }

    pub fn autoriser_peripheriques() -> Result<String, String> {
        Err(t!(
            "Effets pas encore disponibles sous Windows",
            "Effects aren't available on Windows yet"
        )
        .to_string())
    }

    pub fn mettre_a_jour_en_arriere_plan() {
        let _ = VERSION_EXTENSION;
    }

    pub fn retirer_autorisation() -> Result<String, String> {
        Err(t!(
            "Effets pas encore disponibles sous Windows",
            "Effects aren't available on Windows yet"
        )
        .to_string())
    }

    pub fn superposition(_ctx: &eframe::egui::Context) {}

    pub struct Session;

    impl Session {
        pub fn demarrer(_o: OptionsEffets) -> Self {
            let _ = Duration::ZERO;
            Session
        }
    }
}
