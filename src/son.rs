//! Sons de Capto : le « clic-clac » du déclencheur (fabriqué par Capto,
//! sans dépendre du thème sonore) et le test du micro.
//!
//! Pour jouer un son, on essaie les lecteurs présents sur la machine, dans
//! l'ordre : pw-play (PipeWire, Ubuntu récent), paplay, aplay, ffplay.

use std::path::{Path, PathBuf};
use std::process::Stdio;

const FREQUENCE: u32 = 48_000;

/// Dossier privé ~/.cache/capto (jamais /tmp : un autre compte pourrait y
/// poser un lien piégé à la place de nos fichiers).
fn dossier() -> Result<PathBuf, String> {
    crate::securite::dossier_cache().ok_or_else(|| t!("Dossier ~/.cache introuvable", "~/.cache folder not found").to_string())
}

/// En-tête WAV + échantillons 16 bits mono.
fn wav(echantillons: &[i16]) -> Vec<u8> {
    let donnees = (echantillons.len() * 2) as u32;
    let mut o = Vec::with_capacity(44 + donnees as usize);
    o.extend_from_slice(b"RIFF");
    o.extend_from_slice(&(36 + donnees).to_le_bytes());
    o.extend_from_slice(b"WAVEfmt ");
    o.extend_from_slice(&16u32.to_le_bytes());
    o.extend_from_slice(&1u16.to_le_bytes()); // PCM
    o.extend_from_slice(&1u16.to_le_bytes()); // mono
    o.extend_from_slice(&FREQUENCE.to_le_bytes());
    o.extend_from_slice(&(FREQUENCE * 2).to_le_bytes());
    o.extend_from_slice(&2u16.to_le_bytes());
    o.extend_from_slice(&16u16.to_le_bytes());
    o.extend_from_slice(b"data");
    o.extend_from_slice(&donnees.to_le_bytes());
    for e in echantillons {
        o.extend_from_slice(&e.to_le_bytes());
    }
    o
}

/// Un déclencheur d'appareil photo : deux claquements secs (« clic… clac »),
/// chacun = un souffle de bruit très court + un petit choc grave.
fn declencheur() -> Vec<i16> {
    let n = (FREQUENCE as f32 * 0.22) as usize;
    let mut sortie = vec![0f32; n];
    let mut graine: u32 = 0x1234_5678;
    let mut bruit = || {
        graine = graine.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (graine >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0
    };
    for (debut, force, grave) in [(0.0f32, 1.0f32, 210.0f32), (0.085, 0.75, 160.0)] {
        let d = (debut * FREQUENCE as f32) as usize;
        for i in 0..(FREQUENCE as usize / 20) {
            let t = i as f32 / FREQUENCE as f32;
            let souffle = bruit() * (-t / 0.006).exp();
            let choc = (2.0 * std::f32::consts::PI * grave * t).sin() * (-t / 0.018).exp();
            if let Some(s) = sortie.get_mut(d + i) {
                *s += force * (0.7 * souffle + 0.45 * choc);
            }
        }
    }
    sortie
        .into_iter()
        .map(|v| (v.clamp(-1.0, 1.0) * 0.8 * i16::MAX as f32) as i16)
        .collect()
}

/// Joue un fichier avec le premier lecteur qui marche ; renvoie son nom.
fn jouer(fichier: &Path) -> Result<&'static str, String> {
    // Windows : PlaySound, directement (PowerShell mettait ~1,8 s à démarrer :
    // le « clic-clac » arrivait longtemps après la capture).
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        #[link(name = "winmm")]
        extern "system" {
            fn PlaySoundW(son: *const u16, module: isize, drapeaux: u32) -> i32;
        }
        const SND_SYNC: u32 = 0x0000;
        const SND_NODEFAULT: u32 = 0x0002;
        const SND_FILENAME: u32 = 0x0002_0000;
        let chemin: Vec<u16> = fichier.as_os_str().encode_wide().chain([0]).collect();
        // Appelé depuis un fil : jouer en entier puis rendre la main.
        let ok = unsafe { PlaySoundW(chemin.as_ptr(), 0, SND_SYNC | SND_NODEFAULT | SND_FILENAME) } != 0;
        if ok {
            return Ok(t!("le lecteur de Windows", "the Windows player"));
        }
    }
    let lecteurs: [(&'static str, &[&str]); 4] = [
        ("pw-play", &[]),
        ("paplay", &[]),
        ("aplay", &["-q"]),
        ("ffplay", &["-nodisp", "-autoexit", "-loglevel", "quiet"]),
    ];
    for (programme, options) in lecteurs {
        let ok = crate::sortie::commande(programme)
            .args(options)
            .arg(fichier)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        if ok {
            return Ok(programme);
        }
    }
    Err(t!(
        "Aucun lecteur de son n'a fonctionné (pw-play, paplay, aplay, ffplay).",
        "No sound player worked (pw-play, paplay, aplay, ffplay)."
    )
    .to_string())
}

fn fichier_declencheur() -> Result<PathBuf, String> {
    let f = dossier()?.join("declencheur.wav");
    let contenu = wav(&declencheur());
    if std::fs::read(&f).ok().as_deref() != Some(contenu.as_slice()) {
        std::fs::write(&f, contenu).map_err(|e| tf!("Son : {e}", "Sound: {e}"))?;
    }
    Ok(f)
}

/// Le « clic-clac », sans bloquer l'interface.
pub fn jouer_declencheur() {
    std::thread::spawn(|| {
        if let Ok(f) = fichier_declencheur() {
            let _ = jouer(&f);
        }
    });
}

/// Test (bloquant, à lancer dans un fil) : dit quel lecteur a servi.
pub fn tester_declencheur() -> Result<String, String> {
    let f = fichier_declencheur()?;
    let lecteur = jouer(&f)?;
    Ok(tf!(
        "Son joué avec {lecteur}. Rien entendu ? Vérifie le volume et la sortie dans Paramètres → Son.",
        "Played with {lecteur}. Heard nothing? Check the volume and output in Settings → Sound."
    ))
}

/// Arguments ffmpeg pour lire le micro par défaut.
pub fn entree_micro() -> Result<Vec<String>, String> {
    #[cfg(windows)]
    {
        // shortcut: premier micro de la liste (DirectShow n'a pas de « par défaut ») ; à rendre réglable si besoin.
        let nom = crate::sortie::dshow()
            .1
            .first()
            .ok_or_else(|| t!("Aucun micro trouvé", "No microphone found").to_string())?;
        Ok(vec![
            "-f".into(),
            "dshow".into(),
            "-audio_buffer_size".into(),
            "50".into(),
            "-i".into(),
            format!("audio={nom}"),
        ])
    }
    #[cfg(not(windows))]
    Ok(["-f", "pulse", "-i", "default"].map(String::from).to_vec())
}

/// Test du micro (bloquant, ~6 s) : enregistre 3 secondes, mesure le
/// niveau, puis fait réécouter.
pub fn tester_micro() -> Result<String, String> {
    let f = dossier()?.join("test-micro.wav");
    let _ = std::fs::remove_file(&f);
    let sortie = crate::sortie::commande("ffmpeg")
        .args(["-y", "-loglevel", "error"])
        .args(entree_micro()?)
        .args(["-t", "3"])
        .args([
            "-ac",
            "1",
            "-ar",
            &FREQUENCE.to_string(),
            "-c:a",
            "pcm_s16le",
        ])
        .arg(&f)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| tf!("ffmpeg introuvable ({e})", "ffmpeg not found ({e})"))?;
    if !sortie.status.success() {
        return Err(tf!(
            "Micro inaccessible : {}",
            "Microphone unavailable: {}",
            String::from_utf8_lossy(&sortie.stderr).trim()
        ));
    }
    let octets = std::fs::read(&f).map_err(|e| tf!("Micro : {e}", "Microphone: {e}"))?;
    // Les échantillons suivent le bloc « data » (l'en-tête peut varier).
    let debut = octets
        .windows(4)
        .position(|w| w == b"data")
        .map_or(44, |i| i + 8);
    let pic = octets
        .get(debut..)
        .unwrap_or_default()
        .chunks_exact(2)
        .map(|c| i16::from_le_bytes([c[0], c[1]]).unsigned_abs())
        .max()
        .unwrap_or(0);
    let niveau = pic as u32 * 100 / i16::MAX as u32;
    if niveau < 2 {
        return Err(
            t!(
                "Le micro ne capte rien (niveau 0 %). Vérifie l'entrée et son volume dans \
                 Paramètres → Son, et qu'il n'est pas coupé.",
                "The microphone picks up nothing (level 0%). Check the input and its volume in \
                 Settings → Sound, and that it isn't muted."
            )
            .to_string(),
        );
    }
    let ecoute = match jouer(&f) {
        Ok(_) => t!("réécoute terminée", "playback done"),
        Err(_) => t!("réécoute impossible (aucun lecteur)", "playback failed (no player)"),
    };
    let avis = if niveau < 15 {
        t!(" — un peu faible, monte le volume d'entrée", " — a bit low, raise the input volume")
    } else {
        ""
    };
    Ok(tf!(
        "Micro OK : niveau max {niveau} %{avis} ({ecoute}).",
        "Microphone OK: peak level {niveau}%{avis} ({ecoute})."
    ))
}
