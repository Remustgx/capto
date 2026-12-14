//! Enregistrement vidéo de l'écran (MP4) et export GIF.
//!
//! Ubuntu (Wayland) : le portail ScreenCast de GNOME donne un flux PipeWire.
//!   gst-launch-1.0 le lit (pipewiresrc) et le passe en Y4M à ffmpeg,
//!   qui recadre, ajoute le micro et encode en H.264.
//! Windows : ffmpeg filme directement l'écran (gdigrab).
//!
//! Outils nécessaires sous Ubuntu :
//!   sudo apt install ffmpeg gstreamer1.0-tools gstreamer1.0-pipewire

use eframe::egui;
use image::RgbaImage;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
#[cfg(target_os = "linux")]
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Zone à filmer, en pixels : [x, y, largeur, hauteur]. None = écran entier.
pub type Zone = Option<[u32; 4]>;

enum Message {
    Demarre,
    Fini(Result<PathBuf, String>),
}

/// Réglages d'un enregistrement.
#[derive(Clone, Debug)]
pub struct Reglages {
    pub micro: bool,
    /// Qualité x264 (18 = haute, 23 = normale, 28 = légère).
    pub crf: u32,
    /// Images par seconde.
    pub ips: u32,
    /// Filigrane : image PNG du texte et position pour « overlay ».
    pub filigrane: Option<(PathBuf, String)>,
}

/// Arguments ffmpeg pour ajouter l'image du filigrane comme entrée.
fn entree_filigrane(r: &Reglages) -> Vec<String> {
    match &r.filigrane {
        Some((png, _)) => vec!["-i".to_string(), png.display().to_string()],
        None => Vec::new(),
    }
}

pub enum Etat {
    /// En attente du portail (choix de l'écran la première fois).
    Preparation,
    Enregistre,
}

pub struct Enregistrement {
    debut: Instant,
    etat: Etat,
    arret: Sender<()>,
    messages: Receiver<Message>,
    arret_demande: bool,
    /// Partagé avec le fil d'enregistrement : les images reçues pendant la
    /// pause sont jetées (la vidéo continue sans trou).
    pause: Arc<AtomicBool>,
    pause_debut: Option<Instant>,
    duree_pause: Duration,
}

impl Enregistrement {
    /// `en_pause` : démarre en pause (pour le compte à rebours).
    pub fn demarrer(zone: Zone, reglages: Reglages, en_pause: bool, ctx: egui::Context) -> Self {
        let (tx_arret, rx_arret) = mpsc::channel();
        let (tx_msg, rx_msg) = mpsc::channel();
        let pause = Arc::new(AtomicBool::new(en_pause));
        let pause_fil = pause.clone();
        std::thread::spawn(move || {
            let sortie = nouveau_fichier();
            let resultat = match std::fs::create_dir_all(dossier_videos()) {
                Ok(()) => enregistrer(
                    zone, reglages, &sortie, &rx_arret, &tx_msg, &pause_fil, &ctx,
                ),
                Err(e) => Err(tf!("Impossible de créer le dossier des vidéos : {e}", "Can't create the videos folder: {e}")),
            };
            let _ = tx_msg.send(Message::Fini(resultat));
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        });
        Self {
            debut: Instant::now(),
            etat: Etat::Preparation,
            arret: tx_arret,
            messages: rx_msg,
            arret_demande: false,
            pause_debut: en_pause.then(Instant::now),
            pause,
            duree_pause: Duration::ZERO,
        }
    }

    pub fn en_pause(&self) -> bool {
        self.pause.load(Ordering::Relaxed)
    }

    pub fn mettre_en_pause(&mut self, oui: bool) {
        if oui == self.en_pause() {
            return;
        }
        if oui {
            self.pause_debut = Some(Instant::now());
        } else if let Some(d) = self.pause_debut.take() {
            self.duree_pause += d.elapsed();
        }
        self.pause.store(oui, Ordering::Relaxed);
    }

    pub fn arreter(&mut self) {
        self.arret_demande = true;
        let _ = self.arret.send(());
    }

    pub fn arret_demande(&self) -> bool {
        self.arret_demande
    }

    pub fn etat(&self) -> &Etat {
        &self.etat
    }

    pub fn duree(&self) -> Duration {
        match self.etat {
            Etat::Preparation => Duration::ZERO,
            Etat::Enregistre => {
                let pause_en_cours = self.pause_debut.map_or(Duration::ZERO, |d| d.elapsed());
                self.debut
                    .elapsed()
                    .saturating_sub(self.duree_pause + pause_en_cours)
            }
        }
    }

    /// À appeler à chaque image : renvoie le résultat quand c'est fini.
    pub fn suivre(&mut self) -> Option<Result<PathBuf, String>> {
        while let Ok(m) = self.messages.try_recv() {
            match m {
                Message::Demarre => {
                    self.etat = Etat::Enregistre;
                    self.debut = Instant::now();
                    self.duree_pause = Duration::ZERO;
                    self.pause_debut = self.en_pause().then(Instant::now);
                }
                Message::Fini(r) => return Some(r),
            }
        }
        None
    }
}

pub fn dossier_videos() -> PathBuf {
    dirs::video_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_default()
        .join("Capto")
}

fn nouveau_fichier() -> PathBuf {
    dossier_videos().join(format!(
        "video_{}.mp4",
        chrono::Local::now().format("%Y-%m-%d_%H-%M-%S")
    ))
}

/// Journal des outils externes (utile pour comprendre une erreur).
fn journal(nom: &str) -> (PathBuf, Stdio) {
    let Some(dossier) = crate::securite::dossier_cache() else {
        return (PathBuf::new(), Stdio::null());
    };
    let chemin = dossier.join(nom);
    let sortie = File::create(&chemin)
        .map(Stdio::from)
        .unwrap_or_else(|_| Stdio::null());
    (chemin, sortie)
}

fn fin_du_journal(chemin: &Path) -> String {
    let texte = std::fs::read_to_string(chemin).unwrap_or_default();
    let lignes: Vec<&str> = texte.lines().rev().take(3).collect();
    lignes.into_iter().rev().collect::<Vec<_>>().join(" ")
}

/// Vérifie que ffmpeg (et GStreamer sous Linux) sont installés.
pub fn verifier_outils() -> Result<(), String> {
    let present = |programme: &str, arg: &str| {
        crate::sortie::commande(programme)
            .arg(arg)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok()
    };
    let mut manquants = Vec::new();
    if !present("ffmpeg", "-version") {
        manquants.push("ffmpeg");
    }
    if cfg!(target_os = "linux") && !present("gst-launch-1.0", "--version") {
        manquants.push("gstreamer1.0-tools gstreamer1.0-pipewire");
    }
    if manquants.is_empty() {
        Ok(())
    } else if cfg!(target_os = "linux") {
        Err(tf!(
            "Pour la vidéo, installe : sudo apt install {}",
            "For video, install: sudo apt install {}",
            manquants.join(" ")
        ))
    } else {
        Err(t!("Pour la vidéo, installe ffmpeg (et ajoute-le au PATH)", "For video, install ffmpeg (and add it to the PATH)").to_string())
    }
}

/// Arguments ffmpeg communs : recadrage, encodage H.264, son éventuel.
///
/// `entree_filigrane` : numéro de l'entrée ffmpeg qui porte l'image du filigrane.
fn args_encodage(
    zone: Zone,
    r: &Reglages,
    micro: bool,
    entree_filigrane: Option<usize>,
    sortie: &Path,
) -> Vec<String> {
    let mut args: Vec<String> = Vec::new();
    let mut filtres = Vec::new();
    if let Some([x, y, w, h]) = zone {
        // H.264 veut des dimensions paires.
        let (w, h) = ((w / 2 * 2).max(2), (h / 2 * 2).max(2));
        filtres.push(format!("crop={w}:{h}:{x}:{y}"));
    }
    filtres.push("scale=trunc(iw/2)*2:trunc(ih/2)*2".to_string());
    match (entree_filigrane, &r.filigrane) {
        (Some(n), Some((_, position))) => {
            args.extend([
                "-filter_complex".to_string(),
                format!(
                    "[0:v]{}[ecran];[ecran][{n}:v]overlay={position}[video]",
                    filtres.join(",")
                ),
                "-map".to_string(),
                "[video]".to_string(),
            ]);
            if micro {
                args.extend(["-map", "1:a"].map(String::from));
            }
        }
        _ => args.extend(["-vf".to_string(), filtres.join(",")]),
    }
    args.extend(
        [
            "-c:v", "libx264", "-preset", "veryfast", "-pix_fmt", "yuv420p",
        ]
        .map(String::from),
    );
    args.extend(["-crf".to_string(), r.crf.to_string()]);
    if micro {
        args.extend(["-c:a", "aac", "-b:a", "128k", "-shortest"].map(String::from));
    }
    args.extend(["-movflags", "+faststart"].map(String::from));
    args.push(sortie.display().to_string());
    args
}

/// Attend la demande d'arrêt (ou la fin inattendue du processus surveillé).
#[cfg(target_os = "linux")]
fn attendre_arret(arret: &Receiver<()>, surveille: &mut Child) {
    loop {
        match arret.recv_timeout(Duration::from_millis(200)) {
            Ok(()) | Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => {
                if let Ok(Some(_)) = surveille.try_wait() {
                    return;
                }
            }
        }
    }
}

/// Attend la fin d'un processus, et le tue s'il traîne.
/// Vrai s'il s'est terminé de lui-même et sans erreur.
fn attendre_fin(enfant: &mut Child, delai: Duration) -> bool {
    let debut = Instant::now();
    while debut.elapsed() < delai {
        if let Ok(Some(statut)) = enfant.try_wait() {
            return statut.success();
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let _ = enfant.kill();
    let _ = enfant.wait();
    false
}

/// ffmpeg peut encore encoder les images en attente puis réécrire tout le
/// fichier (faststart) : le tuer trop tôt laisserait un MP4 illisible.
const DELAI_FFMPEG: Duration = Duration::from_secs(600);

fn verifier_resultat(
    ffmpeg_ok: bool,
    sortie: &Path,
    journal_ffmpeg: &Path,
    autre: Option<&Path>,
) -> Result<PathBuf, String> {
    let taille = std::fs::metadata(sortie).map(|m| m.len()).unwrap_or(0);
    if ffmpeg_ok && taille > 0 {
        return Ok(sortie.to_path_buf());
    }
    let mut detail = fin_du_journal(journal_ffmpeg);
    if detail.is_empty() {
        if let Some(j) = autre {
            detail = fin_du_journal(j);
        }
    }
    Err(tf!("La vidéo n'a pas pu être enregistrée. {detail}", "The video couldn't be recorded. {detail}"))
}

// ───────────────────────── Linux (Wayland) ─────────────────────────

#[cfg(target_os = "linux")]
fn enregistrer(
    zone: Zone,
    r: Reglages,
    sortie: &Path,
    arret: &Receiver<()>,
    messages: &Sender<Message>,
    pause: &Arc<AtomicBool>,
    ctx: &egui::Context,
) -> Result<PathBuf, String> {
    use ashpd::desktop::screencast::{CursorMode, Screencast, SourceType};
    use ashpd::desktop::PersistMode;
    use ashpd::WindowIdentifier;

    let err = |e: ashpd::Error| tf!("Partage d'écran refusé ou impossible ({e})", "Screen sharing refused or unavailable ({e})");

    pollster::block_on(async {
        let proxy = Screencast::new().await.map_err(err)?;
        let session = proxy.create_session().await.map_err(err)?;
        let jeton = lire_jeton();
        proxy
            .select_sources(
                &session,
                CursorMode::Embedded,
                SourceType::Monitor.into(),
                false,
                jeton.as_deref(),
                PersistMode::ExplicitlyRevoked,
            )
            .await
            .map_err(err)?;
        let reponse = proxy
            .start(&session, &WindowIdentifier::default())
            .await
            .map_err(err)?
            .response()
            .map_err(err)?;
        if let Some(j) = reponse.restore_token() {
            ecrire_jeton(j);
        }
        let flux = reponse
            .streams()
            .first()
            .cloned()
            .ok_or_else(|| t!("Aucun écran partagé", "No screen shared").to_string())?;
        let fd = proxy.open_pipe_wire_remote(&session).await.map_err(err)?;

        // La zone a été choisie sur une capture de tous les écrans : on la
        // ramène dans le repère de l'écran filmé.
        let zone = zone.map(|[x, y, w, h]| {
            let (px, py) = flux.position().unwrap_or((0, 0));
            [
                x.saturating_sub(px.max(0) as u32),
                y.saturating_sub(py.max(0) as u32),
                w,
                h,
            ]
        });

        let resultat = encoder(
            fd,
            flux.pipe_wire_node_id(),
            zone,
            r,
            sortie,
            arret,
            messages,
            pause,
            ctx,
        );
        let _ = session.close().await;
        resultat
    })
}

#[cfg(target_os = "linux")]
#[allow(clippy::too_many_arguments)]
fn encoder(
    fd: std::os::fd::OwnedFd,
    noeud: u32,
    zone: Zone,
    r: Reglages,
    sortie: &Path,
    arret: &Receiver<()>,
    messages: &Sender<Message>,
    pause: &Arc<AtomicBool>,
    ctx: &egui::Context,
) -> Result<PathBuf, String> {
    let (journal_gst, erreurs_gst) = journal("gstreamer.log");
    let (journal_ffmpeg, erreurs_ffmpeg) = journal("ffmpeg.log");

    // Le flux PipeWire est passé à GStreamer comme « entrée standard » (fd 0).
    // GNOME n'envoie une image que si l'écran change : keepalive-time renvoie
    // la dernière toutes les 50 ms, pour que le flux reste en temps réel
    // (sinon, après une pause ou un écran immobile, on recevait d'un coup des
    // copies d'une vieille image : la vidéo semblait figée au début).
    let mut gst = Command::new("gst-launch-1.0")
        .args([
            "-q",
            "-e",
            "pipewiresrc",
            "fd=0",
            &format!("path={noeud}"),
            "do-timestamp=true",
            "keepalive-time=50",
            "always-copy=true",
            "!",
            "videorate",
            "!",
            "videoconvert",
            "!",
            &format!("video/x-raw,format=I420,framerate={}/1", r.ips),
            "!",
            "y4menc",
            "!",
            "fdsink",
            "fd=1",
        ])
        .stdin(Stdio::from(fd))
        .stdout(Stdio::piped())
        .stderr(erreurs_gst)
        .spawn()
        .map_err(|e| tf!("gst-launch-1.0 introuvable ({e})", "gst-launch-1.0 not found ({e})"))?;
    let video_gst = gst
        .stdout
        .take()
        .ok_or_else(|| t!("Flux vidéo indisponible", "Video stream unavailable").to_string())?;

    // Le micro passe lui aussi par Capto (son brut via un tube nommé), pour
    // être coupé pendant les pauses en même temps que l'image.
    let mut micro: Option<(Child, PathBuf)> = None;
    if r.micro {
        let (_, erreurs_micro) = journal("micro.log");
        // Le tube vit dans le dossier privé ~/.cache/capto (jamais dans /tmp).
        let tube = crate::securite::dossier_cache()
            .unwrap_or_default()
            .join(format!("micro-{}.pcm", std::process::id()));
        let _ = std::fs::remove_file(&tube);
        let tube_ok = tube.is_absolute()
            && Command::new("mkfifo")
                .args(["-m", "600"])
                .arg(&tube)
                .status()
                .is_ok_and(|s| s.success());
        let son = crate::sortie::commande("ffmpeg")
            .args([
                "-loglevel",
                "error",
                "-f",
                "pulse",
                "-i",
                "default",
                "-ac",
                "2",
                "-ar",
                "48000",
                "-f",
                "s16le",
                "-",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(erreurs_micro)
            .spawn();
        match (tube_ok, son) {
            (true, Ok(son)) => micro = Some((son, tube)),
            (_, Ok(mut son)) => {
                let _ = son.kill();
                let _ = son.wait();
            }
            _ => {}
        }
    }

    let mut args: Vec<String> = [
        "-y",
        "-loglevel",
        "error",
        // Pas d'analyse des entrées : leur format est connu. Sans ça, ffmpeg
        // écoute le micro 5 s avant de démarrer et cesse de lire l'image
        // pendant ce temps (la vidéo semblait figée au début).
        "-analyzeduration",
        "0",
        "-thread_queue_size",
        "512",
        "-f",
        "yuv4mpegpipe",
        "-i",
        "-",
    ]
    .map(String::from)
    .to_vec();
    if let Some((_, tube)) = &micro {
        args.extend(
            [
                "-analyzeduration",
                "0",
                "-probesize",
                "32",
                "-thread_queue_size",
                "512",
                "-f",
                "s16le",
                "-ar",
                "48000",
                "-ac",
                "2",
                "-i",
            ]
            .map(String::from),
        );
        args.push(tube.display().to_string());
    }
    // Filigrane : entrée suivante (1 sans micro, 2 avec).
    let index_filigrane = r
        .filigrane
        .as_ref()
        .map(|_| 1 + usize::from(micro.is_some()));
    args.extend(entree_filigrane(&r));
    args.extend(args_encodage(
        zone,
        &r,
        micro.is_some(),
        index_filigrane,
        sortie,
    ));
    let mut ffmpeg = match crate::sortie::commande("ffmpeg")
        .args(&args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(erreurs_ffmpeg)
        .spawn()
    {
        Ok(f) => f,
        Err(e) => {
            let _ = gst.kill();
            if let Some((mut son, tube)) = micro {
                let _ = son.kill();
                let _ = std::fs::remove_file(tube);
            }
            return Err(tf!("ffmpeg introuvable ({e})", "ffmpeg not found ({e})"));
        }
    };

    // Relais image : GStreamer → Capto → ffmpeg, en jetant les images de la pause.
    let entree_ffmpeg = ffmpeg.stdin.take();
    let relais_video = {
        let pause = pause.clone();
        std::thread::spawn(move || {
            if let Some(entree) = entree_ffmpeg {
                let _ = relayer_y4m(video_gst, entree, &pause);
            }
        })
    };

    // Relais son : lu sans arrêt (pour ne jamais prendre de retard), gardé
    // seulement hors pause, puis écrit dans le tube dès que ffmpeg l'ouvre.
    let mut relais_son = Vec::new();
    if let Some((son, tube)) = micro.as_mut() {
        if let Some(mut sortie_son) = son.stdout.take() {
            let (tx, rx) = mpsc::channel::<Vec<u8>>();
            let pause = pause.clone();
            relais_son.push(std::thread::spawn(move || {
                use std::io::Read;
                let mut morceau = vec![0u8; 4096];
                while sortie_son.read_exact(&mut morceau).is_ok() {
                    if !pause.load(Ordering::Relaxed) && tx.send(morceau.clone()).is_err() {
                        break;
                    }
                }
            }));
            let tube = tube.clone();
            relais_son.push(std::thread::spawn(move || {
                use std::io::Write;
                let Ok(mut f) = std::fs::OpenOptions::new().write(true).open(&tube) else {
                    return;
                };
                for morceau in rx {
                    if f.write_all(&morceau).is_err() {
                        break;
                    }
                }
            }));
        }
    }

    let _ = messages.send(Message::Demarre);
    ctx.request_repaint_of(egui::ViewportId::ROOT);

    attendre_arret(arret, &mut gst);

    // Ctrl+C « propre » : GStreamer termine le flux, ffmpeg finalise le MP4.
    let _ = Command::new("kill")
        .args(["-INT", &gst.id().to_string()])
        .status();
    attendre_fin(&mut gst, Duration::from_secs(5));
    let _ = relais_video.join();
    if let Some((son, _)) = micro.as_mut() {
        let _ = Command::new("kill")
            .args(["-INT", &son.id().to_string()])
            .status();
        attendre_fin(son, Duration::from_secs(3));
    }
    let ffmpeg_ok = attendre_fin(&mut ffmpeg, DELAI_FFMPEG);
    if let Some((_, tube)) = &micro {
        // Si ffmpeg n'a jamais ouvert le tube, le fil d'écriture attend encore :
        // une ouverture en lecture (non bloquante) le libère.
        use std::os::unix::fs::OpenOptionsExt;
        let _ = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(0o4000) // O_NONBLOCK
            .open(tube);
        let _ = std::fs::remove_file(tube);
    }
    // Les fils du son se terminent d'eux-mêmes (fin du flux ou tube fermé).
    drop(relais_son);

    verifier_resultat(ffmpeg_ok, sortie, &journal_ffmpeg, Some(journal_gst.as_path()))
}

/// Recopie un flux Y4M image par image, sauf pendant la pause.
#[cfg(target_os = "linux")]
fn relayer_y4m(
    source: impl std::io::Read,
    destination: impl std::io::Write + Send + 'static,
    pause: &AtomicBool,
) -> std::io::Result<()> {
    use std::io::{BufRead, BufReader, BufWriter, Read, Write};
    let mut lecteur = BufReader::with_capacity(1 << 20, source);

    // En-tête : « YUV4MPEG2 W1920 H1080 F30:1 … C420… »
    let mut entete = Vec::new();
    lecteur.read_until(b'\n', &mut entete)?;
    let texte = String::from_utf8_lossy(&entete).to_string();
    let valeur = |lettre: char| -> Option<usize> {
        texte
            .split_whitespace()
            .find_map(|m| m.strip_prefix(lettre))
            .and_then(|v| v.parse().ok())
    };
    let (Some(l), Some(h)) = (valeur('W'), valeur('H')) else {
        return Err(std::io::Error::other("en-tête Y4M illisible"));
    };
    // I420 : luminance pleine + deux plans de chrominance divisés par deux.
    let taille_image = l * h + 2 * l.div_ceil(2) * h.div_ceil(2);

    // Réserve d'images entre l'écran et ffmpeg (≈ 400 Mo au plus) : si
    // ffmpeg traîne un instant, l'écran continue d'être lu et rien ne fige.
    let places = (400_000_000 / taille_image.max(1)).clamp(8, 300);
    let (envoi, reception) = std::sync::mpsc::sync_channel::<Vec<u8>>(places);
    let ecriture = std::thread::spawn(move || -> std::io::Result<()> {
        let mut ecrivain = BufWriter::with_capacity(1 << 20, destination);
        ecrivain.write_all(&entete)?;
        ecrivain.flush()?;
        for bloc in reception {
            ecrivain.write_all(&bloc)?;
            ecrivain.flush()?;
        }
        ecrivain.flush()
    });

    let mut ligne = Vec::new();
    loop {
        ligne.clear();
        if lecteur.read_until(b'\n', &mut ligne)? == 0 {
            break;
        }
        let mut bloc = Vec::with_capacity(ligne.len() + taille_image);
        bloc.extend_from_slice(&ligne);
        bloc.resize(ligne.len() + taille_image, 0);
        lecteur.read_exact(&mut bloc[ligne.len()..])?;
        if !pause.load(Ordering::Relaxed) && envoi.send(bloc).is_err() {
            break;
        }
    }
    drop(envoi);
    ecriture
        .join()
        .unwrap_or_else(|_| Err(std::io::Error::other("fil d'écriture")))
}

/// Le portail peut se souvenir de l'écran choisi : on garde son « jeton ».
#[cfg(target_os = "linux")]
fn fichier_jeton() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("capto")
        .join("jeton-partage-ecran")
}

#[cfg(target_os = "linux")]
fn lire_jeton() -> Option<String> {
    std::fs::read_to_string(fichier_jeton())
        .ok()
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
}

#[cfg(target_os = "linux")]
fn ecrire_jeton(jeton: &str) {
    // Ce jeton permet de filmer l'écran sans redemander : fichier privé (600).
    let _ = crate::securite::ecrire_prive(&fichier_jeton(), jeton.as_bytes());
}

/// Oublie l'écran mémorisé : GNOME redemandera quoi partager.
#[cfg(target_os = "linux")]
pub fn oublier_ecran() -> bool {
    std::fs::remove_file(fichier_jeton()).is_ok()
}

#[cfg(not(target_os = "linux"))]
pub fn oublier_ecran() -> bool {
    false
}

// ───────────────────────── Windows ─────────────────────────

#[cfg(not(target_os = "linux"))]
fn enregistrer(
    zone: Zone,
    r: Reglages,
    sortie: &Path,
    arret: &Receiver<()>,
    messages: &Sender<Message>,
    pause: &Arc<AtomicBool>,
    ctx: &egui::Context,
) -> Result<PathBuf, String> {
    use std::io::Write;

    let _ = messages.send(Message::Demarre);
    ctx.request_repaint_of(egui::ViewportId::ROOT);

    // Entrées : l'écran (0), le micro (1), le filigrane (dernier).
    // Sans zone : l'écran capturé ; les coordonnées partent de son coin.
    let ecran = crate::capture::ecran();
    let zone = zone.or(ecran.map(|e| [0, 0, e.w, e.h]));
    let paire = |w: u32, h: u32| ((w / 2 * 2).max(2), (h / 2 * 2).max(2));

    // gdigrab : copie de l'écran par GDI. Marche partout, mais perd des
    // images (56 sur 60 par seconde, mesuré) et charge le processeur.
    let mut gdigrab: Vec<String> = ["-f", "gdigrab", "-thread_queue_size", "512"]
        .map(String::from)
        .to_vec();
    gdigrab.extend(["-framerate".to_string(), r.ips.to_string()]);
    if let Some([x, y, w, h]) = zone {
        let (x, y) = ecran.map_or((x as i32, y as i32), |e| (e.x + x as i32, e.y + y as i32));
        let (w, h) = paire(w, h);
        gdigrab.extend([
            "-offset_x".to_string(),
            x.to_string(),
            "-offset_y".to_string(),
            y.to_string(),
            "-video_size".to_string(),
            format!("{w}x{h}"),
        ]);
    }
    gdigrab.extend(["-i", "desktop"].map(String::from));

    // ddagrab (Desktop Duplication) : copie par la carte graphique, sans perte
    // d'image. Ses coordonnées partent du coin de l'écran filmé.
    let ddagrab = ecran.and_then(|e| {
        let sortie = sortie_dxgi(e.x, e.y)?;
        let mut source = format!("ddagrab=output_idx={sortie}:framerate={}", r.ips);
        if let Some([x, y, w, h]) = zone {
            let (w, h) = paire(w, h);
            source.push_str(&format!(":offset_x={x}:offset_y={y}:video_size={w}x{h}"));
        }
        source.push_str(",hwdownload,format=bgra");
        Some(vec!["-f".to_string(), "lavfi".to_string(), "-i".to_string(), source])
    });
    let mut via_ddagrab = ddagrab.is_some();
    let mut entree_ecran = ddagrab.unwrap_or_else(|| gdigrab.clone());

    let mut entrees: Vec<String> = Vec::new();
    if r.micro {
        entrees.extend(["-thread_queue_size".to_string(), "512".to_string()]);
        entrees.extend(crate::son::entree_micro()?);
    }
    let index_filigrane = r.filigrane.as_ref().map(|_| 1 + usize::from(r.micro));
    entrees.extend(entree_filigrane(&r));

    // La pause coupe l'enregistrement en morceaux, recollés à la fin.
    let (journal_ffmpeg, _) = journal("ffmpeg.log");
    let mut morceaux: Vec<PathBuf> = Vec::new();
    'morceaux: loop {
        // Attendre la fin de la pause (compte à rebours compris).
        while pause.load(Ordering::Relaxed) {
            match arret.recv_timeout(Duration::from_millis(50)) {
                Ok(()) | Err(RecvTimeoutError::Disconnected) => break 'morceaux,
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
        let morceau = sortie.with_extension(format!("morceau{}.mp4", morceaux.len()));
        let (_, erreurs_ffmpeg) = journal("ffmpeg.log");
        let mut args: Vec<String> = ["-y", "-loglevel", "error"].map(String::from).to_vec();
        args.extend(entree_ecran.iter().cloned());
        args.extend(entrees.iter().cloned());
        args.extend(args_encodage(None, &r, r.micro, index_filigrane, &morceau));
        let mut ffmpeg = crate::sortie::commande("ffmpeg")
            .args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(erreurs_ffmpeg)
            .spawn()
            .map_err(|e| tf!("ffmpeg introuvable ({e})", "ffmpeg not found ({e})"))?;

        // Jusqu'à l'arrêt, la pause, ou la fin inattendue de ffmpeg.
        let mut parti_seul = false;
        let fini = loop {
            match arret.recv_timeout(Duration::from_millis(100)) {
                Ok(()) | Err(RecvTimeoutError::Disconnected) => break true,
                Err(RecvTimeoutError::Timeout) => {
                    if pause.load(Ordering::Relaxed) {
                        break false;
                    }
                    if let Ok(Some(_)) = ffmpeg.try_wait() {
                        parti_seul = true;
                        break true;
                    }
                }
            }
        };
        // « q » demande à ffmpeg de s'arrêter proprement.
        if let Some(entree) = ffmpeg.stdin.as_mut() {
            let _ = entree.write_all(b"q");
        }
        let ok = attendre_fin(&mut ffmpeg, DELAI_FFMPEG);
        let taille = std::fs::metadata(&morceau).map(|m| m.len()).unwrap_or(0);
        if !ok || taille == 0 {
            let _ = std::fs::remove_file(&morceau);
            if morceaux.is_empty() && via_ddagrab && parti_seul {
                // ddagrab refusé (bureau à distance, pilote, ffmpeg ancien…) :
                // on repasse par gdigrab, sans attendre une nouvelle demande.
                via_ddagrab = false;
                entree_ecran = gdigrab.clone();
                continue;
            }
            if morceaux.is_empty() {
                return verifier_resultat(false, sortie, &journal_ffmpeg, None);
            }
            break; // on garde ce qui a déjà été filmé
        }
        morceaux.push(morceau);
        if fini {
            break;
        }
    }

    let resultat = match morceaux.as_slice() {
        [] => Err(t!("Enregistrement annulé", "Recording cancelled").to_string()),
        [seul] => std::fs::rename(seul, sortie)
            .map(|_| sortie.to_path_buf())
            .map_err(|e| e.to_string()),
        plusieurs => recoller(plusieurs, sortie, &journal_ffmpeg),
    };
    for m in &morceaux {
        let _ = std::fs::remove_file(m);
    }
    resultat
}

/// Numéro de l'écran pour ddagrab, d'après son coin en haut à gauche.
/// ddagrab compte les sorties de la première carte graphique (celle
/// qu'ouvre ffmpeg), dans un ordre qui n'est pas celui de xcap.
#[cfg(windows)]
fn sortie_dxgi(x: i32, y: i32) -> Option<u32> {
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};
    unsafe {
        let usine: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        let carte = usine.EnumAdapters1(0).ok()?;
        (0..16)
            .map_while(|i| carte.EnumOutputs(i).ok().map(|s| (i, s)))
            .find(|(_, s)| {
                s.GetDesc()
                    .is_ok_and(|d| d.DesktopCoordinates.left == x && d.DesktopCoordinates.top == y)
            })
            .map(|(i, _)| i)
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
fn sortie_dxgi(_x: i32, _y: i32) -> Option<u32> {
    None
}

/// Recolle les morceaux (mêmes réglages) sans réencoder.
#[cfg(not(target_os = "linux"))]
fn recoller(morceaux: &[PathBuf], sortie: &Path, journal_ffmpeg: &Path) -> Result<PathBuf, String> {
    let liste = sortie.with_extension("liste.txt");
    let texte: String = morceaux
        .iter()
        .map(|m| format!("file '{}'\n", m.display().to_string().replace('\'', "'\\''")))
        .collect();
    std::fs::write(&liste, texte).map_err(|e| e.to_string())?;
    let (_, erreurs) = journal("ffmpeg.log");
    let ok = crate::sortie::commande("ffmpeg")
        .args(["-y", "-loglevel", "error", "-f", "concat", "-safe", "0", "-i"])
        .arg(&liste)
        .args(["-c", "copy", "-movflags", "+faststart"])
        .arg(sortie)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(erreurs)
        .status()
        .is_ok_and(|s| s.success());
    let _ = std::fs::remove_file(&liste);
    verifier_resultat(ok, sortie, journal_ffmpeg, None)
}

// ───────────────────────── Bibliothèque de vidéos ─────────────────────────

/// Les vidéos du dossier, de la plus ancienne à la plus récente.
pub fn lister() -> Vec<PathBuf> {
    let Ok(lecture) = std::fs::read_dir(dossier_videos()) else {
        return Vec::new();
    };
    let mut fichiers: Vec<(std::time::SystemTime, PathBuf)> = lecture
        .flatten()
        .filter_map(|e| {
            let chemin = e.path();
            let ext = chemin.extension()?.to_str()?.to_ascii_lowercase();
            if ext != "mp4" {
                return None;
            }
            Some((e.metadata().ok()?.modified().ok()?, chemin))
        })
        .collect();
    fichiers.sort_by_key(|(date, _)| *date);
    fichiers.into_iter().map(|(_, c)| c).collect()
}

/// La date d'une vidéo, pour l'affichage.
pub fn nom(chemin: &Path) -> String {
    std::fs::metadata(chemin)
        .and_then(|m| m.modified())
        .map(crate::bibliotheque::nom)
        .unwrap_or_else(|_| {
            chemin
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default()
        })
}

/// Image extraite du début de la vidéo (gardée dans `.capto/`).
pub fn vignette(mp4: &Path) -> Option<RgbaImage> {
    let dossier = mp4.parent()?.join(".capto");
    let _ = std::fs::create_dir_all(&dossier);
    let png = dossier.join(format!("{}.png", mp4.file_stem()?.to_string_lossy()));
    if !png.exists() {
        crate::sortie::commande("ffmpeg")
            .args(["-y", "-loglevel", "error", "-ss", "0.3", "-i"])
            .arg(mp4)
            .args(["-frames:v", "1", "-vf", "scale=360:-2"])
            .arg(&png)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .ok()?;
    }
    image::open(&png).ok().map(|i| i.to_rgba8())
}

/// Vignettes calculées en arrière-plan.
pub fn generer_vignettes(
    chemins: Vec<PathBuf>,
    ctx: egui::Context,
) -> Receiver<(PathBuf, RgbaImage)> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for chemin in chemins.into_iter().rev() {
            if let Some(image) = vignette(&chemin) {
                if tx.send((chemin, image)).is_err() {
                    break;
                }
                ctx.request_repaint_of(egui::ViewportId::ROOT);
            }
        }
    });
    rx
}

pub fn chemin_gif(mp4: &Path) -> PathBuf {
    mp4.with_extension("gif")
}

/// Convertit une vidéo en GIF (12 images/s, 960 px de large au plus),
/// avec une palette calculée pour la vidéo : net et pas trop lourd.
pub fn exporter_gif(mp4: &Path) -> Result<PathBuf, String> {
    let o = crate::montage::OptionsExport {
        format: crate::montage::Format::Gif,
        qualite: crate::montage::Qualite::Haute, // palette complète (256 couleurs)
        ..Default::default()
    };
    crate::montage::exporter_vers(mp4, 0.0, f64::INFINITY, &o, chemin_gif(mp4))
}
