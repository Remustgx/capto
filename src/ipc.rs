//! Instance unique : si Capto tourne déjà, un second lancement
//! (ex. `capto --zone` depuis la touche Impr. écran) lui transmet la
//! commande puis se termine.
//!
//! Sécurité : seul l'utilisateur lui-même doit pouvoir donner des ordres à
//! Capto (une commande peut lancer un enregistrement de l'écran !).
//!   - Linux : une « prise » Unix dans le dossier privé de la session
//!     ($XDG_RUNTIME_DIR, droits 700) : les autres comptes n'y ont pas accès.
//!   - Windows : port local + jeton secret lu dans un fichier privé.

use eframe::egui;
use std::io::{BufRead, BufReader, Read, Write};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::OnceLock;
use std::time::Duration;

/// Commandes acceptées (tout le reste est ignoré).
const COMMANDES: [&str; 7] = ["zone", "fenetre", "ecran", "video", "video-ecran", "afficher", "stop"];

/// Lit une ligne courte (64 octets au plus) et ne garde qu'une commande connue.
fn lire_commande(flux: impl Read) -> Option<String> {
    let mut ligne = String::new();
    BufReader::new(flux.take(64)).read_line(&mut ligne).ok()?;
    let ligne = ligne.trim();
    COMMANDES.contains(&ligne).then(|| ligne.to_string())
}

/// Entrée directe dans la file des commandes (raccourcis Windows, icône de
/// barre), sans port. Accepte aussi « pause » et « quitter ».
static LOCAL: OnceLock<(Sender<String>, egui::Context)> = OnceLock::new();

/// Dépose une commande dans la file de Capto, même si le port est pris.
pub fn envoyer_local(commande: &str) {
    if let Some((tx, ctx)) = LOCAL.get() {
        if tx.send(commande.to_string()).is_ok() {
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        }
    }
}

fn transmettre(
    commandes: impl Iterator<Item = Option<String>> + Send + 'static,
    ctx: egui::Context,
) -> Receiver<String> {
    let (tx, rx) = mpsc::channel();
    let _ = LOCAL.set((tx.clone(), ctx.clone()));
    std::thread::spawn(move || {
        for commande in commandes.flatten() {
            if tx.send(commande).is_err() {
                break;
            }
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        }
    });
    rx
}

// ───────────────────────── Linux ─────────────────────────

#[cfg(unix)]
mod imp {
    use super::*;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::PathBuf;

    pub struct Ecouteur(UnixListener);

    fn chemin() -> Option<PathBuf> {
        // $XDG_RUNTIME_DIR (/run/user/1000) : propre à l'utilisateur, droits 700.
        let dossier = match dirs::runtime_dir() {
            Some(d) => d,
            None => crate::securite::dossier_cache()?,
        };
        Some(dossier.join("capto.sock"))
    }

    pub fn envoyer(commande: &str) -> bool {
        let Some(c) = chemin() else { return false };
        match UnixStream::connect(c) {
            Ok(mut flux) => {
                let _ = flux.set_write_timeout(Some(Duration::from_millis(300)));
                flux.write_all(format!("{commande}\n").as_bytes()).is_ok()
            }
            Err(_) => false,
        }
    }

    pub fn reserver() -> Option<Ecouteur> {
        let c = chemin()?;
        // Une ancienne prise (Capto fermé brutalement) : personne n'y répond
        // (on vient d'essayer d'envoyer), on la remplace.
        let _ = std::fs::remove_file(&c);
        let ecouteur = UnixListener::bind(&c).ok()?;
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&c, std::fs::Permissions::from_mode(0o600));
        }
        Some(Ecouteur(ecouteur))
    }

    pub fn ecouter(e: Ecouteur, ctx: egui::Context) -> Receiver<String> {
        // Une erreur passagère ne doit jamais arrêter l'écoute (sinon les
        // lancements suivants ne trouveraient plus Capto).
        let commandes = std::iter::from_fn(move || match e.0.accept() {
            Ok((flux, _)) => {
                let _ = flux.set_read_timeout(Some(Duration::from_millis(500)));
                Some(lire_commande(flux))
            }
            Err(_) => {
                std::thread::sleep(Duration::from_millis(50));
                Some(None)
            }
        });
        transmettre(commandes, ctx)
    }
}

// ───────────────────────── Windows ─────────────────────────

#[cfg(not(unix))]
mod imp {
    use super::*;
    use std::net::{SocketAddr, TcpListener, TcpStream};

    /// Sans port (pris par un autre programme) : seule la file locale marche.
    pub struct Ecouteur(Option<TcpListener>, String);

    /// Un port par compte Windows (47613 à 48612, sous la plage éphémère) :
    /// sur un poste partagé, `capto --zone` d'un compte allait au Capto d'un
    /// autre compte, qui l'ignorait (mauvais jeton), et la commande se perdait.
    fn adresse() -> SocketAddr {
        let compte = std::env::var("USERNAME").unwrap_or_default().to_lowercase();
        // FNV-1a : le même nombre à chaque lancement (pas RandomState).
        let h = compte
            .bytes()
            .fold(0x811c_9dc5_u32, |h, o| (h ^ u32::from(o)).wrapping_mul(0x0100_0193));
        SocketAddr::from(([127, 0, 0, 1], 47613 + (h % 1000) as u16))
    }

    fn fichier_jeton() -> Option<std::path::PathBuf> {
        Some(crate::securite::dossier_config()?.join("jeton-ipc"))
    }

    /// Jeton aléatoire sans dépendance (RandomState est semé par le système).
    fn nouveau_jeton() -> String {
        use std::collections::hash_map::RandomState;
        use std::hash::{BuildHasher, Hasher};
        let mut texte = String::new();
        for _ in 0..4 {
            let mut h = RandomState::new().build_hasher();
            h.write_u128(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or(0),
            );
            h.write_u32(std::process::id());
            texte.push_str(&format!("{:016x}", h.finish()));
        }
        texte
    }

    pub fn envoyer(commande: &str) -> bool {
        let Some(jeton) = fichier_jeton().and_then(|f| std::fs::read_to_string(f).ok()) else {
            return false;
        };
        match TcpStream::connect_timeout(&adresse(), Duration::from_millis(300)) {
            Ok(mut flux) => flux
                .write_all(format!("{} {commande}\n", jeton.trim()).as_bytes())
                .is_ok(),
            Err(_) => false,
        }
    }

    /// Toujours Some : même sans port, l'appli doit recevoir les raccourcis.
    pub fn reserver() -> Option<Ecouteur> {
        let jeton = nouveau_jeton();
        let ecouteur = TcpListener::bind(adresse()).ok().filter(|_| {
            fichier_jeton()
                .is_some_and(|f| crate::securite::ecrire_prive(&f, jeton.as_bytes()).is_ok())
        });
        Some(Ecouteur(ecouteur, jeton))
    }

    pub fn ecouter(e: Ecouteur, ctx: egui::Context) -> Receiver<String> {
        let Ecouteur(ecouteur, jeton) = e;
        let commandes = std::iter::from_fn(move || {
            let Ok((flux, _)) = ecouteur.as_ref()?.accept() else {
                std::thread::sleep(Duration::from_millis(50));
                return Some(None);
            };
            let _ = flux.set_read_timeout(Some(Duration::from_millis(500)));
            let mut ligne = String::new();
            let _ = BufReader::new((&flux).take(128)).read_line(&mut ligne);
            // « jeton commande » : sans le bon jeton, on ignore.
            let commande = ligne
                .trim()
                .strip_prefix(jeton.as_str())
                .map(|c| c.trim().to_string());
            Some(commande.and_then(|c| lire_commande(format!("{c}\n").as_bytes())))
        });
        transmettre(commandes, ctx)
    }
}

pub use imp::{ecouter, envoyer, reserver, Ecouteur};

/// Le verrou qui garantit un seul Capto à la fois.
pub enum Instance {
    /// On est le premier : garder ce fichier ouvert jusqu'à la fin.
    Premiere(std::fs::File),
    /// Un autre Capto tourne déjà.
    DejaLancee,
    /// Verrou impossible (dossier introuvable…) : on fait comme avant.
    Inconnue,
}

/// Verrou exclusif sur `~/.cache/capto/instance.lock`, libéré par le
/// système à la fermeture de Capto (même en cas de plantage).
pub fn verrouiller() -> Instance {
    let Some(d) = crate::securite::dossier_cache() else {
        return Instance::Inconnue;
    };
    let Ok(f) = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(d.join("instance.lock"))
    else {
        return Instance::Inconnue;
    };
    match f.try_lock() {
        Ok(()) => Instance::Premiere(f),
        Err(std::fs::TryLockError::WouldBlock) => Instance::DejaLancee,
        Err(_) => Instance::Inconnue,
    }
}
