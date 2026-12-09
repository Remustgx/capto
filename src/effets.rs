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
use std::time::Duration;

/// Version de l'extension livrée avec ce Capto (voir `Version()` dans extension.js).
const VERSION_EXTENSION: &str = "2";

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

    #[cfg(target_os = "linux")]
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
  "version": 2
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
    retirer_autorisation, Session,
};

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
                parties.push("Super".into());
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
}

// ───────────────────────── Autres systèmes ─────────────────────────

#[cfg(not(target_os = "linux"))]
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

    pub struct Session;

    impl Session {
        pub fn demarrer(_o: OptionsEffets) -> Self {
            let _ = Duration::ZERO;
            Session
        }
    }
}
