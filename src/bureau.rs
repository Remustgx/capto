//! Intégration au bureau Ubuntu : un lanceur (.desktop) et l'icône, pour
//! avoir le logo dans le dock et Capto dans le menu des applications.

#[cfg(target_os = "linux")]
pub fn installer_lanceur_en_arriere_plan() {
    std::thread::spawn(|| {
        let _ = installer_lanceur();
    });
}

#[cfg(not(target_os = "linux"))]
pub fn installer_lanceur_en_arriere_plan() {}

#[cfg(target_os = "linux")]
fn installer_lanceur() -> Result<(), String> {
    let donnees = dirs::data_dir().ok_or("dossier ~/.local/share introuvable")?;

    // Ancienne version (« ClicClac ») : on retire son lanceur et son icône.
    let _ = std::fs::remove_file(donnees.join("applications/clicclac.desktop"));
    let _ = std::fs::remove_file(donnees.join("icons/hicolor/256x256/apps/clicclac.png"));
    let exe = crate::maj::programme().map_err(|e| e.to_string())?;

    // L'icône (le logo, en 256 × 256).
    let dossier_icone = donnees.join("icons/hicolor/256x256/apps");
    std::fs::create_dir_all(&dossier_icone).map_err(|e| e.to_string())?;
    let icone = dossier_icone.join("capto.png");
    if !icone.exists() {
        crate::rendu::logo(256)
            .save(&icone)
            .map_err(|e| e.to_string())?;
    }

    // Le lanceur. Dans Exec, les guillemets protègent les espaces et l'apostrophe.
    let echappe = exe_echappe(&exe);
    let contenu = format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=Capto\n\
         Comment=Capture d'écran et annotations\n\
         Exec=\"{echappe}\" --principale\n\
         Icon={}\n\
         Terminal=false\n\
         Categories=Graphics;Utility;\n\
         StartupWMClass=capto\n\
         StartupNotify=false\n",
        icone.display()
    );
    let dossier_apps = donnees.join("applications");
    std::fs::create_dir_all(&dossier_apps).map_err(|e| e.to_string())?;
    let lanceur = dossier_apps.join("capto.desktop");
    if std::fs::read_to_string(&lanceur).ok().as_deref() != Some(contenu.as_str()) {
        std::fs::write(&lanceur, contenu).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Chemin du programme, protégé pour la ligne Exec d'un fichier .desktop.
#[cfg(target_os = "linux")]
fn exe_echappe(exe: &std::path::Path) -> String {
    exe.display()
        .to_string()
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('`', "\\`")
        .replace('$', "\\$")
}

#[cfg(target_os = "linux")]
fn fichier_demarrage() -> Option<std::path::PathBuf> {
    Some(dirs::config_dir()?.join("autostart").join("capto.desktop"))
}

/// Capto démarre-t-il avec la session ?
#[cfg(target_os = "linux")]
pub fn demarrage_actif() -> bool {
    fichier_demarrage().is_some_and(|f| f.exists())
}

/// Lance (ou non) Capto en widget à l'ouverture de la session.
#[cfg(target_os = "linux")]
pub fn definir_demarrage(actif: bool) -> Result<(), String> {
    let f = fichier_demarrage().ok_or(t!("dossier ~/.config introuvable", "~/.config folder not found"))?;
    if !actif {
        return match std::fs::remove_file(&f) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.to_string()),
        };
    }
    let exe = crate::maj::programme().map_err(|e| e.to_string())?;
    let contenu = format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=Capto\n\
         Comment=Widget de capture d'écran\n\
         Exec=\"{}\"\n\
         Icon=capto\n\
         Terminal=false\n\
         X-GNOME-Autostart-enabled=true\n\
         X-GNOME-Autostart-Delay=3\n",
        exe_echappe(&exe)
    );
    if let Some(d) = f.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    std::fs::write(&f, contenu).map_err(|e| e.to_string())
}

// Windows : clé « Run » de l'utilisateur (aucun droit administrateur requis).
#[cfg(windows)]
const CLE_RUN: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

#[cfg(windows)]
pub fn demarrage_actif() -> bool {
    crate::sortie::commande("reg")
        .args(["query", CLE_RUN, "/v", "Capto"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

#[cfg(windows)]
pub fn definir_demarrage(actif: bool) -> Result<(), String> {
    let mut c = crate::sortie::commande("reg");
    if actif {
        let exe = crate::maj::programme().map_err(|e| e.to_string())?;
        c.args(["add", CLE_RUN, "/v", "Capto", "/t", "REG_SZ", "/f", "/d"])
            .arg(format!("\"{}\"", exe.display()));
    } else {
        if !demarrage_actif() {
            return Ok(());
        }
        c.args(["delete", CLE_RUN, "/v", "Capto", "/f"]);
    }
    let ok = c
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if ok {
        Ok(())
    } else {
        Err(t!("Impossible de modifier le démarrage de Windows.", "Cannot change Windows startup.").to_string())
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
pub fn demarrage_actif() -> bool {
    false
}

#[cfg(not(any(target_os = "linux", windows)))]
pub fn definir_demarrage(_actif: bool) -> Result<(), String> {
    Err(t!("Système non pris en charge.", "Unsupported system.").to_string())
}
