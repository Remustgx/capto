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
    const ACTIONS: [(&str, &str, &str); 4] = [
        ("capto", "Capto (zone)", "--zone"),
        ("capto-ecran", "Capto (écran)", "--ecran"),
        ("capto-fenetre", "Capto (fenêtre)", "--fenetre"),
        ("capto-video", "Capto (vidéo)", "--video"),
    ];

    fn gsettings(args: &[&str]) -> Result<String, String> {
        let sortie = Command::new("gsettings")
            .args(args)
            .output()
            .map_err(|e| format!("gsettings introuvable : {e}"))?;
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
    fn gv(s: &str) -> String {
        format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'"))
    }

    fn liste_gv(texte: &str) -> Vec<String> {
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
        std::env::current_exe()
            .map(|e| e.display().to_string())
            .map_err(|e| format!("Exécutable introuvable : {e}"))
    }

    pub fn installer(r: &Raccourcis) -> Result<String, String> {
        let exe = exe()?;
        let touches = [&r.zone, &r.ecran, &r.fenetre, &r.video];
        let voulues: Vec<String> = touches
            .iter()
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .collect();

        // 1. Libérer nos touches si GNOME les garde pour ses propres outils.
        for cle in GNOME {
            if let Ok(v) = gsettings(&["get", "org.gnome.shell.keybindings", cle]) {
                if liste_gv(&v).iter().any(|t| voulues.contains(t)) {
                    let _ = gsettings(&["set", "org.gnome.shell.keybindings", cle, "[]"]);
                }
            }
        }

        // 2. La liste des raccourcis personnalisés : on garde ceux des autres,
        //    on retire les anciens et ceux de Capto (remis juste après).
        let mut chemins: Vec<String> =
            liste_gv(&gsettings(&["get", SCHEMA, "custom-keybindings"])?)
                .into_iter()
                .filter(|c| !ANCIENS.iter().any(|a| c.ends_with(a)))
                .filter(|c| !ACTIONS.iter().any(|(id, ..)| *c == chemin(id)))
                .collect();

        // 3. Décrire chaque raccourci de Capto.
        let mut installes = Vec::new();
        for ((id, nom, option), touche) in ACTIONS.iter().zip(touches) {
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
            "Raccourcis retirés.".to_string()
        } else {
            format!("Raccourcis actifs : {}", installes.join(", "))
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
            })
            .map(|_| ());
        }
        let exe = exe()?;
        for (id, _, option) in ACTIONS {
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
pub fn installer(r: &Raccourcis) -> Result<String, String> {
    imp::installer(r)
}

#[cfg(target_os = "linux")]
pub fn actualiser_en_arriere_plan() {
    std::thread::spawn(|| {
        let _ = imp::actualiser();
    });
}

#[cfg(not(target_os = "linux"))]
pub fn installer(_r: &Raccourcis) -> Result<String, String> {
    Err("Raccourcis clavier : pas encore disponibles sous Windows".to_string())
}

#[cfg(not(target_os = "linux"))]
pub fn actualiser_en_arriere_plan() {}
