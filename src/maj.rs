//! Mises à jour depuis les Releases GitHub (même principe que Vanadium NC) :
//! au démarrage, Capto regarde la dernière version ; s'il y en a une plus
//! récente, il la propose, la télécharge, remplace le programme et redémarre.
//!
//! Téléchargement par `gh` s'il est connecté (marche avec un dépôt privé),
//! sinon par `curl` et l'API publique de GitHub (Ubuntu et Windows 10+ l'ont).
//!
//! Paquets attendus dans chaque Release (voir .github/workflows/release.yml) :
//!   capto_<v>_amd64.deb                     installé en /usr/bin (apt)
//!   capto-<v>-linux-x86_64.rpm              installé en /usr/bin (rpm : Fedora, openSUSE)
//!   capto-<v>-x86_64.AppImage               un seul fichier, n'importe quel Linux
//!   capto-<v>-linux-x86_64.tar.gz           copie décompressée
//!   capto-<v>-windows-x86_64.zip            capto.exe seul (mise à jour)
//!   capto-<v>-windows-x86_64-setup.exe      installeur (première installation)

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::Sender;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const DEPOT: &str = "Remustgx/capto";
/// Posée pour le Capto lancé après une mise à jour : la version qu'il remplace.
pub const VARIABLE: &str = "CAPTO_MAJ_DE";

/// La dernière Release sur GitHub.
#[derive(Clone, Debug, PartialEq)]
pub struct Derniere {
    pub tag: String,
    pub version: String,
    /// Le paquet de ce système : (nom du fichier, adresse).
    pub paquet: Option<(String, String)>,
    /// Sa taille en octets (progression, et refus d'un fichier tronqué).
    pub taille: Option<u64>,
}

/// Comment ce Capto a été installé : décide du paquet à télécharger.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Installation {
    /// Paquet Debian (/usr/bin) : le nouveau .deb est installé par apt (mot de passe).
    Deb,
    /// Paquet RPM (/usr/bin, sans dpkg) : installé par rpm (mot de passe).
    Rpm,
    /// AppImage : le fichier lui-même est remplacé.
    AppImage,
    /// Installeur Windows ou copie décompressée : on remplace le programme.
    Fichier,
}

fn installation() -> Installation {
    if !cfg!(target_os = "linux") {
        Installation::Fichier
    } else if appimage().is_some() {
        Installation::AppImage
    } else if std::env::current_exe().is_ok_and(|e| e.starts_with("/usr/")) {
        if Path::new("/var/lib/dpkg/info/capto.list").exists() {
            Installation::Deb
        } else {
            Installation::Rpm
        }
    } else {
        Installation::Fichier
    }
}

/// Le fichier .AppImage d'où Capto a été lancé (son programme tourne, lui,
/// depuis un dossier temporaire).
fn appimage() -> Option<PathBuf> {
    std::env::var_os("APPIMAGE").map(PathBuf::from).filter(|p| p.is_file())
}

/// Le programme à lancer pour ouvrir Capto (raccourcis, menu, démarrage).
pub fn programme() -> std::io::Result<PathBuf> {
    appimage().map_or_else(|| std::env::current_exe().map(|e| chemin_vivant(&e)), Ok)
}

fn suffixe(i: Installation, windows: bool) -> &'static str {
    match i {
        Installation::Deb => "_amd64.deb",
        Installation::Rpm => "-linux-x86_64.rpm",
        Installation::AppImage => "-x86_64.AppImage",
        Installation::Fichier if windows => "-windows-x86_64.zip",
        Installation::Fichier => "-linux-x86_64.tar.gz",
    }
}

fn suffixe_ici() -> &'static str {
    suffixe(installation(), cfg!(windows))
}

/// `autre` est plus récente que `actuelle` (« 0.10.0 » > « 0.9.0 »).
pub fn plus_recente(actuelle: &str, autre: &str) -> bool {
    let nombres = |v: &str| -> Vec<u64> {
        v.trim_start_matches('v')
            .split(['.', '-'])
            .map(|p| p.parse().unwrap_or(0))
            .collect()
    };
    nombres(autre) > nombres(actuelle)
}

#[derive(serde::Deserialize)]
struct ReponseGitHub {
    tag_name: String,
    #[serde(default)]
    assets: Vec<Fichier>,
}

#[derive(serde::Deserialize)]
struct Fichier {
    name: String,
    browser_download_url: String,
    size: u64,
}

/// Lit la réponse de `GET /repos/{depot}/releases/latest`.
fn lire_reponse(json: &str) -> Option<Derniere> {
    let r: ReponseGitHub = serde_json::from_str(json).ok()?;
    let suffixe = suffixe_ici();
    let fichier = r.assets.into_iter().find(|f| f.name.ends_with(suffixe));
    Some(Derniere {
        version: r.tag_name.trim_start_matches('v').to_string(),
        tag: r.tag_name,
        taille: fichier.as_ref().map(|f| f.size),
        paquet: fichier.map(|f| (f.name, f.browser_download_url)),
    })
}

/// Formulaire de bug sur GitHub, avec la version déjà remplie.
pub fn page_bug() -> String {
    format!("https://github.com/{DEPOT}/issues/new?template=bug_report.yml&version={VERSION}")
}

pub fn page_releases() -> String {
    format!("https://github.com/{DEPOT}/releases/latest")
}

fn lancer(programme: &str, args: &[&str]) -> Result<String, String> {
    let sortie = crate::sortie::commande(programme)
        .args(args)
        .env("GH_PROMPT_DISABLED", "1")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("{programme} : {e}"))?;
    if sortie.status.success() {
        Ok(String::from_utf8_lossy(&sortie.stdout).to_string())
    } else {
        let e = String::from_utf8_lossy(&sortie.stderr);
        Err(format!(
            "{programme} : {}",
            e.lines().find(|l| !l.trim().is_empty()).unwrap_or(t!("échec", "failed")).trim()
        ))
    }
}

/// La dernière Release (bloquant : à lancer dans un fil).
pub fn verifier() -> Result<Derniere, String> {
    let api = format!("repos/{DEPOT}/releases/latest");
    let json = lancer("gh", &["api", &api]).or_else(|e1| {
        lancer(
            "curl",
            &[
                "-fsSL",
                "-H",
                "Accept: application/vnd.github+json",
                &format!("https://api.github.com/{api}"),
            ],
        )
        .map_err(|e2| format!("{e1} / {e2}"))
    })?;
    lire_reponse(&json).ok_or_else(|| t!("GitHub : aucune version publiée", "GitHub: no release published").to_string())
}

/// Ce que le fil d'installation dit à l'interface.
pub enum Progres {
    /// Étape en cours ; `part` : partie du téléchargement faite (0 à 1).
    Etape { texte: String, part: Option<f32> },
    /// Fin : le programme à relancer, ou l'erreur.
    Fin(Result<PathBuf, String>),
}

/// Téléchargement qui donne sa progression (taille du fichier pendant que `programme` tourne).
fn telecharger(
    programme: &str,
    args: &[&str],
    fichier: &Path,
    total: Option<u64>,
    tx: &Sender<Progres>,
) -> Result<(), String> {
    let mut enfant = crate::sortie::commande(programme)
        .args(args)
        .env("GH_PROMPT_DISABLED", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{programme} : {e}"))?;
    loop {
        if let Some(statut) = enfant.try_wait().map_err(|e| e.to_string())? {
            if statut.success() {
                return Ok(());
            }
            let mut err = String::new();
            if let Some(mut e) = enfant.stderr.take() {
                let _ = std::io::Read::read_to_string(&mut e, &mut err);
            }
            return Err(format!(
                "{programme} : {}",
                err.lines().find(|l| !l.trim().is_empty()).unwrap_or(t!("échec", "failed")).trim()
            ));
        }
        let fait = std::fs::metadata(fichier).map_or(0, |m| m.len());
        let mo = |o: u64| o as f64 / 1e6;
        let _ = tx.send(Progres::Etape {
            texte: match total {
                Some(t) => tf!("Téléchargement : {:.1} / {:.1} Mo", "Downloading: {:.1} / {:.1} MB", mo(fait), mo(t)),
                None => tf!("Téléchargement : {:.1} Mo", "Downloading: {:.1} MB", mo(fait)),
            },
            part: total.filter(|t| *t > 0).map(|t| (fait as f32 / t as f32).min(1.0)),
        });
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
}

/// Un téléchargement coupé n'est jamais installé : la taille donnée par GitHub doit correspondre.
fn complet(fichier: &Path, taille: Option<u64>) -> Result<(), String> {
    let recu = std::fs::metadata(fichier).map_or(0, |m| m.len());
    match taille.filter(|n| *n != recu) {
        Some(n) => Err(tf!("téléchargement incomplet : {recu} / {n} octets", "incomplete download: {recu} / {n} bytes")),
        None => Ok(()),
    }
}

/// Le programme dans le paquet décompressé.
fn trouver_programme(dossier: &Path) -> Option<PathBuf> {
    let nom = if cfg!(windows) { "capto.exe" } else { "capto" };
    for e in std::fs::read_dir(dossier).ok()?.flatten() {
        let p = e.path();
        if p.is_dir() {
            if let Some(b) = trouver_programme(&p) {
                return Some(b);
            }
        } else if p.file_name().is_some_and(|n| n == nom) {
            return Some(p);
        }
    }
    None
}

/// Télécharge et installe la version `d` ; renvoie le programme à relancer.
/// Bloquant : à lancer dans un fil.
pub fn installer(d: &Derniere, tx: &Sender<Progres>) -> Result<PathBuf, String> {
    let (nom, adresse) = d
        .paquet
        .clone()
        .ok_or_else(|| tf!("pas de paquet pour ce système ({})", "no package for this system ({})", suffixe_ici()))?;
    // Dans le dossier privé de l'utilisateur, jamais /tmp : un autre compte
    // pourrait y glisser son propre paquet (installé en root pour un .deb).
    let dossier = crate::securite::dossier_cache()
        .ok_or(t!("dossier ~/.cache introuvable", "~/.cache folder not found"))?
        .join("maj");
    let _ = std::fs::remove_dir_all(&dossier);
    crate::securite::dossier_prive(&dossier).map_err(|e| e.to_string())?;
    let fichier = dossier.join(&nom);
    let d_txt = dossier.to_string_lossy().to_string();
    let f_txt = fichier.to_string_lossy().to_string();
    telecharger(
        "gh",
        &[
            "release", "download", &d.tag, "--repo", DEPOT, "--pattern", &nom, "--dir", &d_txt,
            "--clobber",
        ],
        &fichier,
        d.taille,
        tx,
    )
    .or_else(|_| telecharger("curl", &["-fsSL", "-o", &f_txt, &adresse], &fichier, d.taille, tx))?;
    if !fichier.is_file() {
        return Err(tf!("téléchargement raté : {nom}", "download failed: {nom}"));
    }
    complet(&fichier, d.taille)?;
    let etape = |texte: &str| {
        let _ = tx.send(Progres::Etape {
            texte: texte.to_string(),
            part: Some(1.0),
        });
    };
    if installation() == Installation::Deb {
        etape(t!("Installation du paquet (mot de passe demandé)…", "Installing the package (password required)…"));
        lancer(
            "pkexec",
            &["apt-get", "install", "-y", "--allow-downgrades", &f_txt],
        )?;
        return std::env::current_exe().map_err(|e| e.to_string());
    }
    if installation() == Installation::Rpm {
        etape(t!("Installation du paquet (mot de passe demandé)…", "Installing the package (password required)…"));
        lancer("pkexec", &["rpm", "-U", "--oldpackage", &f_txt])?;
        return std::env::current_exe().map_err(|e| e.to_string());
    }
    etape(t!("Installation…", "Installing…"));
    if let Some(exe) = appimage() {
        remplacer(&fichier, &exe)?;
        return Ok(exe);
    }
    // tar décompresse le .tar.gz partout, et le .zip sous Windows 10+.
    let options = if nom.ends_with(".zip") { "-xf" } else { "-xzf" };
    lancer("tar", &[options, &f_txt, "-C", &d_txt])?;
    let nouveau = trouver_programme(&dossier).ok_or(t!("programme absent du paquet", "program missing from the package"))?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    remplacer(&nouveau, &exe)?;
    Ok(exe)
}

#[cfg(unix)]
fn remplacer(nouveau: &Path, exe: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    // Copie à côté, puis renommage par-dessus (le Capto ouvert garde son ancien fichier).
    let prepare = exe.with_file_name(".capto.nouveau");
    std::fs::copy(nouveau, &prepare).map_err(|e| format!("{} : {e}", prepare.display()))?;
    std::fs::set_permissions(&prepare, std::fs::Permissions::from_mode(0o755))
        .map_err(|e| e.to_string())?;
    std::fs::rename(&prepare, exe).map_err(|e| format!("{} : {e}", exe.display()))
}

#[cfg(windows)]
fn remplacer(nouveau: &Path, exe: &Path) -> Result<(), String> {
    // Un .exe ouvert ne peut pas être écrasé, mais il peut être renommé.
    let ancien = exe.with_extension("ancien.exe");
    let _ = std::fs::remove_file(&ancien);
    std::fs::rename(exe, &ancien).map_err(|e| format!("{} : {e}", exe.display()))?;
    std::fs::copy(nouveau, exe).map(|_| ()).map_err(|e| {
        // Copie refusée (antivirus, disque plein) : l'ancien revient, jamais aucun programme.
        let _ = std::fs::remove_file(exe);
        let _ = std::fs::rename(&ancien, exe);
        format!("{} : {e}", exe.display())
    })
}

/// Explique un échec en clair, avec toujours la voie manuelle.
pub fn aide(erreur: &str) -> String {
    let e = erreur.to_lowercase();
    let a = |mots: &[&str]| mots.iter().any(|m| e.contains(m));
    let pourquoi = if a(&["could not resolve", "failed to connect", "timed out", "unreachable"]) {
        t!("Pas de connexion à GitHub : vérifie internet, puis réessaie.", "Can't reach GitHub: check your connection, then try again.")
    } else if a(&["dismissed", "not authorized", "pkexec"]) {
        t!("Mot de passe refusé ou fenêtre fermée : réessaie et entre ton mot de passe.", "Password refused or window closed: try again and enter your password.")
    } else if a(&["could not get lock", "lock-frontend", "dpkg was interrupted"]) {
        t!("Le gestionnaire de paquets est occupé (mise à jour du système) : attends la fin, puis réessaie.", "The package manager is busy (system update): wait for it to finish, then try again.")
    } else if a(&["no space", "os error 28"]) {
        t!("Le disque est plein : libère de la place, puis réessaie.", "The disk is full: free up some space, then try again.")
    } else if a(&["permission denied", "access is denied", "os error 13", "os error 5"]) {
        t!("Pas le droit de remplacer le programme à cet endroit.", "No permission to replace the program here.")
    } else {
        t!("La mise à jour automatique n'a pas marché.", "The automatic update failed.")
    };
    tf!("{pourquoi} ({erreur}) Version à installer à la main : {}", "{pourquoi} ({erreur}) Install it manually: {}", page_releases())
}

/// Le message du Capto lancé après une mise à jour.
pub fn message_reussite() -> Option<String> {
    let de = std::env::var(VARIABLE).ok().filter(|v| v != VERSION)?;
    Some(tf!("Mise à jour réussie : {de} → {VERSION}", "Update complete: {de} → {VERSION}"))
}

/// Linux : quand apt a remplacé le programme ouvert, current_exe() vaut
/// « /usr/bin/capto (deleted) » ; le nouveau fichier est au chemin sans la fin.
fn chemin_vivant(exe: &Path) -> PathBuf {
    let s = exe.to_string_lossy();
    match s.strip_suffix(" (deleted)") {
        Some(p) if !exe.exists() => PathBuf::from(p),
        _ => exe.to_path_buf(),
    }
}

/// Lance le nouveau Capto (l'appelant se ferme ensuite ; le nouveau attend
/// que l'ancien ait libéré son verrou, voir main.rs).
pub fn relancer(exe: &Path) -> Result<(), String> {
    Command::new(chemin_vivant(exe))
        .arg("--principale")
        .env(VARIABLE, VERSION)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert!(plus_recente("0.8.0", "v0.9.0"));
        assert!(plus_recente("0.9.0", "0.10.0"));
        assert!(plus_recente("0.9.9", "1.0.0"));
        assert!(!plus_recente("0.8.0", "0.8.0"));
        assert!(!plus_recente("0.9.0", "0.8.5"));
    }

    #[test]
    fn reponse_github() {
        let json = r#"{"tag_name":"v0.9.0","assets":[
            {"name":"capto-0.9.0-windows-x86_64-setup.exe","size":90000000,"browser_download_url":"https://x/capto-0.9.0-windows-x86_64-setup.exe"},
            {"name":"capto-0.9.0-windows-x86_64.zip","size":5000000,"browser_download_url":"https://x/capto-0.9.0-windows-x86_64.zip"},
            {"name":"capto-0.9.0-linux-x86_64.tar.gz","size":6000000,"browser_download_url":"https://x/capto-0.9.0-linux-x86_64.tar.gz"},
            {"name":"capto_0.9.0_amd64.deb","size":7000000,"browser_download_url":"https://x/capto_0.9.0_amd64.deb"}]}"#;
        let d = lire_reponse(json).unwrap();
        assert_eq!((d.tag.as_str(), d.version.as_str()), ("v0.9.0", "0.9.0"));
        // Lancé par cargo (target/release) : copie décompressée Linux.
        // (Sous Windows : le zip Windows.)
        let (attendu, taille) = if cfg!(windows) {
            ("capto-0.9.0-windows-x86_64.zip", 5_000_000)
        } else {
            ("capto-0.9.0-linux-x86_64.tar.gz", 6_000_000)
        };
        let (nom, adresse) = d.paquet.unwrap();
        assert_eq!(nom, attendu);
        assert!(adresse.ends_with(&nom));
        assert_eq!(d.taille, Some(taille));
        assert!(lire_reponse("{}").is_none());
    }

    #[test]
    fn paquet_selon_installation() {
        assert_eq!(suffixe(Installation::Deb, false), "_amd64.deb");
        assert_eq!(suffixe(Installation::Fichier, true), "-windows-x86_64.zip");
        assert_eq!(suffixe(Installation::Fichier, false), "-linux-x86_64.tar.gz");
        // le .rpm et l'AppImage ne se confondent ni entre eux ni avec le .tar.gz
        for (a, b) in [(Installation::Rpm, Installation::AppImage), (Installation::Rpm, Installation::Fichier), (Installation::AppImage, Installation::Fichier)] {
            assert!(!suffixe(a, false).ends_with(suffixe(b, false)) && !suffixe(b, false).ends_with(suffixe(a, false)));
        }
        // le setup.exe ne finit pas comme le .zip : jamais pris pour une mise à jour
        assert!(!"capto-0.9.0-windows-x86_64-setup.exe".ends_with(suffixe(Installation::Fichier, true)));
    }

    #[test]
    fn telechargement_incomplet_refuse() {
        let f = std::env::temp_dir().join(format!("capto-maj-{}.bin", std::process::id()));
        std::fs::write(&f, [0u8; 100]).unwrap();
        assert!(complet(&f, Some(100)).is_ok());
        assert!(complet(&f, None).is_ok());
        assert!(complet(&f, Some(5000)).unwrap_err().contains("incomplet"));
        let _ = std::fs::remove_file(&f);
    }

    #[test]
    fn redemarrage_apres_apt() {
        assert_eq!(
            chemin_vivant(Path::new("/usr/bin/capto (deleted)")),
            PathBuf::from("/usr/bin/capto")
        );
        assert_eq!(chemin_vivant(Path::new("/opt/capto")), PathBuf::from("/opt/capto"));
    }

    #[test]
    fn aide_toujours_avec_la_voie_manuelle() {
        assert!(aide("curl: (6) Could not resolve host").contains("internet"));
        assert!(aide("pkexec: Request dismissed").contains("Mot de passe"));
        assert!(aide("bizarre").contains("/releases/latest"));
    }
}
