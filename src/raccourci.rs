//! Raccourcis clavier dans GNOME : un par action (zone, écran, fenêtre,
//! vidéo), chacun lance `capto --zone`, `capto --ecran`, etc.

use crate::reglages::Raccourcis;

#[cfg(target_os = "linux")]
mod imp {
    use super::Raccourcis;
    use std::process::Command;

    const RACINE: &str = "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/";
    const SCHEMA: &str = "org.gnome.settings-daemon.plugins.media-keys";
    /// Raccourcis des anciennes versions, remplacés par ceux de Capto.
    const ANCIENS: [&str; 2] = ["/capture-d-ecran/", "/clicclac/"];
    /// Raccourcis de GNOME qui pourraient prendre les mêmes touches.
    const GNOME: [&str; 4] = [
        "show-screenshot-ui",
        "screenshot",
        "screenshot-window",
        "show-screen-recording-ui",
    ];

    /// (sous-chemin, nom affiché dans GNOME, option de Capto)
    fn actions() -> [(&'static str, &'static str, &'static str); 5] {
        [
            ("capto", t!("Capto (zone)", "Capto (area)"), "--zone"),
            ("capto-ecran", t!("Capto (écran)", "Capto (screen)"), "--ecran"),
            ("capto-fenetre", t!("Capto (fenêtre)", "Capto (window)"), "--fenetre"),
            ("capto-video", t!("Capto (vidéo)", "Capto (video)"), "--video"),
            ("capto-video-ecran", t!("Capto (vidéo plein écran)", "Capto (full-screen video)"), "--video-ecran"),
        ]
    }

    pub(crate) fn gsettings(args: &[&str]) -> Result<String, String> {
        let sortie = Command::new("gsettings")
            .args(args)
            .output()
            .map_err(|e| tf!("gsettings introuvable : {e}", "gsettings not found: {e}"))?;
        if sortie.status.success() {
            Ok(String::from_utf8_lossy(&sortie.stdout).trim().to_string())
        } else {
            Err(format!(
                "gsettings : {}",
                String::from_utf8_lossy(&sortie.stderr).trim()
            ))
        }
    }

    /// Chaîne au format GVariant : 'texte' avec les ' et \ échappés.
    pub(crate) fn gv(s: &str) -> String {
        format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'"))
    }

    pub(crate) fn liste_gv(texte: &str) -> Vec<String> {
        texte
            .trim_start_matches("@as")
            .trim()
            .trim_start_matches('[')
            .trim_end_matches(']')
            .split(',')
            .map(|s| s.trim().trim_matches('\'').to_string())
            .filter(|s| !s.is_empty())
            .collect()
    }

    fn chemin(id: &str) -> String {
        format!("{RACINE}{id}/")
    }

    fn schema(id: &str) -> String {
        format!("{SCHEMA}.custom-keybinding:{}", chemin(id))
    }

    fn exe() -> Result<String, String> {
        crate::maj::programme()
            .map(|e| e.display().to_string())
            .map_err(|e| tf!("Exécutable introuvable : {e}", "Executable not found: {e}"))
    }

    pub fn installer(r: &Raccourcis) -> Result<String, String> {
        let exe = exe()?;
        let touches = [&r.zone, &r.ecran, &r.fenetre, &r.video, &r.video_ecran];
        let voulues: Vec<String> = touches
            .iter()
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .collect();

        // 1. Libérer nos touches si GNOME les garde pour ses propres outils.
        const CLES: &str = "org.gnome.shell.keybindings";
        for cle in GNOME {
            let Ok(v) = gsettings(&["get", CLES, cle]) else { continue };
            let mut actuelles = liste_gv(&v);
            // Vide (sans doute vidé par Capto) : GNOME récupère sa touche par
            // défaut, sauf si Capto la veut toujours (vidée de nouveau juste après).
            if actuelles.is_empty() && gsettings(&["reset", CLES, cle]).is_ok() {
                actuelles = gsettings(&["get", CLES, cle])
                    .map(|v| liste_gv(&v))
                    .unwrap_or_default();
            }
            if actuelles.iter().any(|t| voulues.contains(t)) {
                let _ = gsettings(&["set", CLES, cle, "[]"]);
            }
        }

        // 2. La liste des raccourcis personnalisés : on garde ceux des autres,
        //    on retire les anciens et ceux de Capto (remis juste après).
        let mut chemins: Vec<String> =
            liste_gv(&gsettings(&["get", SCHEMA, "custom-keybindings"])?)
                .into_iter()
                .filter(|c| !ANCIENS.iter().any(|a| c.ends_with(a)))
                .filter(|c| !actions().iter().any(|(id, ..)| *c == chemin(id)))
                .collect();

        // 3. Décrire chaque raccourci de Capto.
        let mut installes = Vec::new();
        for ((id, nom, option), touche) in actions().iter().zip(touches) {
            let touche = touche.trim();
            if touche.is_empty() {
                continue;
            }
            let s = schema(id);
            gsettings(&["set", &s, "name", &gv(nom)])?;
            gsettings(&["set", &s, "command", &gv(&format!("\"{exe}\" {option}"))])?;
            gsettings(&["set", &s, "binding", &gv(touche)])?;
            chemins.push(chemin(id));
            installes.push(crate::reglages::nom_raccourci(touche));
        }
        let liste = format!(
            "[{}]",
            chemins.iter().map(|c| gv(c)).collect::<Vec<_>>().join(", ")
        );
        gsettings(&["set", SCHEMA, "custom-keybindings", &liste])?;

        Ok(if installes.is_empty() {
            t!("Raccourcis retirés.", "Shortcuts removed.").to_string()
        } else {
            tf!("Raccourcis actifs : {}", "Active shortcuts: {}", installes.join(", "))
        })
    }

    /// Si les raccourcis pointent vers un autre exécutable (projet déplacé,
    /// recompilé ailleurs, installé en .deb…), on les remet à jour.
    pub fn actualiser() -> Result<(), String> {
        let liste = gsettings(&["get", SCHEMA, "custom-keybindings"])?;
        if ANCIENS.iter().any(|a| liste.contains(a)) {
            // Ancienne version : on réinstalle la touche Impr. écran seule.
            return installer(&Raccourcis {
                zone: "Print".to_string(),
                ecran: String::new(),
                fenetre: String::new(),
                video: String::new(),
                video_ecran: String::new(),
            })
            .map(|_| ());
        }
        let exe = exe()?;
        for (id, _, option) in actions() {
            if !liste.contains(&chemin(id)) {
                continue;
            }
            let s = schema(id);
            let actuelle = gsettings(&["get", &s, "command"])?;
            if actuelle.len() > 2 && !actuelle.contains(&exe) {
                gsettings(&["set", &s, "command", &gv(&format!("\"{exe}\" {option}"))])?;
            }
        }
        Ok(())
    }
}

#[cfg(target_os = "linux")]
pub(crate) use imp::{gsettings, gv, liste_gv};

#[cfg(target_os = "linux")]
pub fn installer(r: &Raccourcis) -> Result<String, String> {
    imp::installer(r)
}

#[cfg(target_os = "linux")]
pub fn actualiser_en_arriere_plan() {
    std::thread::spawn(|| {
        let _ = imp::actualiser();
    });
}

// ───────────────────────── Windows ─────────────────────────
//
// Pas de GNOME : Capto enregistre lui-même des raccourcis globaux. Un appui
// dépose la commande directement dans la file des commandes de Capto.

#[cfg(windows)]
mod win {
    use super::Raccourcis;
    use global_hotkey::hotkey::HotKey;
    use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::sync::Mutex;

    thread_local! {
        // Le gestionnaire vit sur le fil de l'interface (exigence de Windows).
        static GESTIONNAIRE: RefCell<Option<(GlobalHotKeyManager, Vec<HotKey>)>> =
            const { RefCell::new(None) };
    }
    static COMMANDES: Mutex<Option<HashMap<u32, &'static str>>> = Mutex::new(None);

    /// « <Ctrl><Shift>r » (format GNOME, gardé pour les réglages) → « control+shift+KeyR ».
    fn vers_global_hotkey(r: &str) -> String {
        let mut parties = Vec::new();
        let mut reste = r.trim();
        while let Some(debut) = reste.strip_prefix('<') {
            let Some(fin) = debut.find('>') else { break };
            parties.push(match debut[..fin].to_ascii_lowercase().as_str() {
                "ctrl" | "control" | "primary" => "control".to_string(),
                "shift" => "shift".to_string(),
                "alt" => "alt".to_string(),
                "super" => "super".to_string(),
                autre => autre.to_string(),
            });
            reste = &debut[fin + 1..];
        }
        parties.push(match reste {
            "Print" => "PrintScreen".to_string(),
            t if t.len() == 1 && t.chars().all(|c| c.is_ascii_alphabetic()) => {
                format!("Key{}", t.to_ascii_uppercase())
            }
            t if t.len() == 1 && t.chars().all(|c| c.is_ascii_digit()) => format!("Digit{t}"),
            t => t.to_string(),
        });
        parties.join("+")
    }

    pub fn installer(r: &Raccourcis) -> Result<String, String> {
        // À chaque appui : on transmet la commande à Capto lui-même (sans le port).
        GlobalHotKeyEvent::set_event_handler(Some(|e: GlobalHotKeyEvent| {
            if e.state != HotKeyState::Pressed {
                return;
            }
            let commande = COMMANDES
                .lock()
                .ok()
                .and_then(|c| c.as_ref().and_then(|c| c.get(&e.id).copied()));
            if let Some(c) = commande {
                crate::ipc::envoyer_local(c);
            }
        }));

        GESTIONNAIRE.with(|g| {
            let mut g = g.borrow_mut();
            if g.is_none() {
                let m = GlobalHotKeyManager::new().map_err(|e| tf!("Raccourcis : {e}", "Shortcuts: {e}"))?;
                *g = Some((m, Vec::new()));
            }
            let (gestionnaire, anciens) = g.as_mut().expect("gestionnaire");
            let _ = gestionnaire.unregister_all(anciens);
            anciens.clear();

            let mut table = HashMap::new();
            let mut actifs = Vec::new();
            let mut erreurs = Vec::new();
            for (touche, commande) in [
                (&r.zone, "zone"),
                (&r.ecran, "ecran"),
                (&r.fenetre, "fenetre"),
                (&r.video, "video"),
                (&r.video_ecran, "video-ecran"),
            ] {
                if touche.trim().is_empty() {
                    continue;
                }
                let nom = crate::reglages::nom_raccourci(touche);
                match vers_global_hotkey(touche).parse::<HotKey>() {
                    Ok(h) => match gestionnaire.register(h) {
                        Ok(()) => {
                            table.insert(h.id(), commande);
                            anciens.push(h);
                            actifs.push(nom);
                        }
                        Err(_) => erreurs.push(tf!("{nom} (déjà pris)", "{nom} (already taken)")),
                    },
                    Err(_) => erreurs.push(tf!("{nom} (inconnu)", "{nom} (unknown)")),
                }
            }
            if let Ok(mut c) = COMMANDES.lock() {
                *c = Some(table);
            }
            let mut message = if actifs.is_empty() {
                t!("Aucun raccourci actif.", "No active shortcuts.").to_string()
            } else {
                tf!("Raccourcis actifs : {}", "Active shortcuts: {}", actifs.join(", "))
            };
            if !erreurs.is_empty() {
                message.push_str(&tf!(
                    ". Refusés : {}. Pour Impr. écran, désactive dans Windows : Paramètres → \
                     Accessibilité → Clavier → « Utiliser Impr. écran pour la capture ».",
                    ". Rejected: {}. For Print Screen, turn off in Windows: Settings → \
                     Accessibility → Keyboard → “Use the Print screen key to open screen capture”.",
                    erreurs.join(", ")
                ));
            }
            Ok(message)
        })
    }
}

#[cfg(windows)]
pub fn installer(r: &Raccourcis) -> Result<String, String> {
    win::installer(r)
}

#[cfg(not(any(target_os = "linux", windows)))]
pub fn installer(_r: &Raccourcis) -> Result<String, String> {
    Err(t!(
        "Raccourcis clavier : système non pris en charge",
        "Keyboard shortcuts: system not supported"
    )
    .to_string())
}

/// Au démarrage. Linux : GNOME garde les raccourcis, rien à faire.
/// Windows : Capto les enregistre lui-même (à refaire à chaque lancement).
#[cfg(windows)]
pub fn activer_au_demarrage(r: &Raccourcis) {
    let _ = win::installer(r);
}

#[cfg(not(windows))]
pub fn activer_au_demarrage(_r: &Raccourcis) {}

#[cfg(not(target_os = "linux"))]
pub fn actualiser_en_arriere_plan() {}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::{gv, liste_gv};
    use crate::reglages::nom_raccourci;

    #[test]
    fn listes_gvariant() {
        assert!(liste_gv("@as []").is_empty());
        assert!(liste_gv("[]").is_empty());
        assert_eq!(liste_gv("['a']"), ["a"]);
        assert_eq!(
            liste_gv("['/org/x/', '/org/y/']"),
            ["/org/x/", "/org/y/"]
        );
    }

    #[test]
    fn echappement_gvariant() {
        assert_eq!(gv("l'a"), r"'l\'a'");
        assert_eq!(gv(r"a\b"), r"'a\\b'");
    }

    #[test]
    fn noms_raccourcis() {
        assert_eq!(nom_raccourci(""), "Aucun");
        assert_eq!(nom_raccourci("Print"), "Impr. écran");
        assert_eq!(nom_raccourci("<Ctrl><Shift>r"), "Ctrl+Maj+R");
        assert_eq!(nom_raccourci("<Super><Shift>s"), "Super+Maj+S");
    }
}
