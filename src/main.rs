//! Capto — capture d'écran façon Screenpresso.

// Windows : pas de fenêtre de console noire derrière Capto (version finale).
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[macro_use]
mod langue;
mod lecteur;
mod app;
mod barre;
mod bibliotheque;
mod bureau;
#[cfg(windows)]
mod calque;
mod capture;
#[cfg(windows)]
mod selecteur;
mod editeur;
mod glisser;
mod effets;
mod icones;
mod ipc;
mod maj;
mod montage;
mod plantage;
mod polices;
mod projet;
mod raccourci;
mod reglages;
mod rendu;
mod securite;
mod selection;
mod son;
mod sortie;
mod theme;
mod video;
mod webcam;

use capture::ModeCapture;
use eframe::egui;

fn main() -> eframe::Result {
    // Options :
    //   --zone / --fenetre / --video lance une capture (touche Impr. écran)
    //   --principale                   démarre sur la grande fenêtre
    plantage::installer();
    let args: Vec<String> = std::env::args().skip(1).collect();

    // Pour le paquet .deb : écrit le logo en PNG et s'arrête.
    if let [option, chemin, ..] = args.as_slice() {
        if option == "--logo" {
            if let Err(e) = rendu::logo(256).save(chemin) {
                eprintln!("Logo : {e}");
                std::process::exit(1);
            }
            return Ok(());
        }
    }
    let commande = args
        .iter()
        .find_map(|a| a.strip_prefix("--").and_then(ModeCapture::depuis_texte));
    let principale = args.iter().any(|a| a == "--principale");

    // Déjà lancée ? On lui passe la commande et on s'arrête là.
    let message = match commande {
        Some(ModeCapture::Zone) => "zone",
        Some(ModeCapture::Fenetre) => "fenetre",
        Some(ModeCapture::Video) => "video",
        None => "afficher",
    };
    // Lancé par une mise à jour : l'ancien Capto est en train de se fermer,
    // on attend qu'il libère son verrou au lieu de lui passer la main.
    let apres_maj = std::env::var_os(maj::VARIABLE).is_some();
    if !apres_maj && ipc::envoyer(message) {
        return Ok(());
    }
    let mut instance = ipc::verrouiller();
    if apres_maj {
        for _ in 0..75 {
            if !matches!(instance, ipc::Instance::DejaLancee) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
            instance = ipc::verrouiller();
        }
    }
    // Un seul Capto à la fois, garanti par un verrou : si un autre est en
    // train de démarrer, on attend qu'il réponde au lieu d'en ouvrir un second.
    let _verrou = match instance {
        ipc::Instance::DejaLancee => {
            for _ in 0..25 {
                std::thread::sleep(std::time::Duration::from_millis(200));
                if ipc::envoyer(message) {
                    return Ok(());
                }
            }
            eprintln!("Capto est déjà ouvert.");
            return Ok(());
        }
        ipc::Instance::Premiere(f) => Some(f),
        ipc::Instance::Inconnue => None,
    };
    // Windows : l'ancien programme mis de côté par la mise à jour (maj::remplacer),
    // libre maintenant que le verrou est à nous.
    #[cfg(windows)]
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::fs::remove_file(exe.with_extension("ancien.exe"));
    }
    let ecouteur = ipc::reserver();

    // Wayland interdit à une appli de se mettre « toujours au premier plan ».
    // On passe donc par XWayland (fourni avec Ubuntu), qui l'autorise.
    // La capture, elle, passe toujours par le portail GNOME.
    // Depuis GNOME 50, XWayland ne démarre qu'à la demande : lancé par un
    // raccourci ou au démarrage de la session, Capto peut ne pas avoir de
    // DISPLAY. On cherche alors l'écran X11 de la session (/tmp/.X11-unix/X0…)
    // ; s'y connecter suffit à réveiller XWayland.
    #[cfg(target_os = "linux")]
    {
        if std::env::var_os("DISPLAY").is_none() {
            if let Some(n) = premier_ecran_x11() {
                std::env::set_var("DISPLAY", format!(":{n}"));
            }
        }
        if std::env::var_os("DISPLAY").is_some() {
            // Gardée pour la fenêtre « glisser » (GTK), qui, elle, parle Wayland.
            if let Some(w) = std::env::var_os("WAYLAND_DISPLAY") {
                std::env::set_var("CAPTO_WAYLAND_DISPLAY", w);
            }
            std::env::remove_var("WAYLAND_DISPLAY");
        } else {
            eprintln!(
                "Capto : XWayland introuvable, le widget ne pourra pas rester au premier plan."
            );
        }
    }

    #[cfg(target_os = "linux")]
    ignorer_erreurs_x11();

    bureau::installer_lanceur_en_arriere_plan();

    // La fenêtre racine est toujours le widget (languette en haut de l'écran).
    // La grande fenêtre s'ouvre à côté : au lancement normal, ou à la demande.
    let fenetre_ouverte = principale || commande.is_none();
    let viewport = egui::ViewportBuilder::default()
        .with_title(app::TITRE_WIDGET)
        // Windows : pas de bouton dans la barre des tâches (l'icône près de l'horloge suffit).
        .with_taskbar(false)
        .with_app_id("capto")
        .with_icon(app::icone_app())
        .with_transparent(true)
        .with_inner_size(app::WIDGET_REPLIE)
        .with_decorations(false)
        .with_window_level(egui::WindowLevel::AlwaysOnTop);

    let options = eframe::NativeOptions {
        viewport,
        // Windows : chaque fenêtre (widget, une sélection par écran…) attendait
        // le balayage de l'écran à tour de rôle ; avec trois écrans, le tracé
        // de la zone tombait vers 15 images/s. egui ne redessine qu'au besoin.
        // Linux : XWayland fait attendre 1 s par image une fenêtre masquée par
        // une autre ; un éditeur resté derrière figeait tout Capto.
        vsync: false,
        ..Default::default()
    };

    eframe::run_native(
        app::NOM,
        options,
        Box::new(move |cc| {
            Ok(Box::new(app::App::new(
                cc,
                fenetre_ouverte,
                commande,
                ecouteur,
            )))
        }),
    )
}

/// winit garde en mémoire la dernière erreur X11, même sans rapport, et fait
/// échouer la prochaine création de fenêtre : egui plante alors (vu en 0.13.0
/// à la fin d'un enregistrement). On note l'erreur dans le journal et on
/// continue. Les erreurs OpenGL restent vues par glutin, qui a son propre suivi.
#[cfg(target_os = "linux")]
fn ignorer_erreurs_x11() {
    winit::platform::x11::register_xlib_error_hook(Box::new(|_, erreur| {
        // SAFETY : Xlib donne ici un XErrorEvent valide pendant l'appel.
        let e = unsafe { &*(erreur as *const x11_dl::xlib::XErrorEvent) };
        eprintln!(
            "Capto : erreur X11 ignorée (code {}, requête {}.{})",
            e.error_code, e.request_code, e.minor_code
        );
        true
    }));
}

/// Le plus petit numéro d'écran X11 disponible (/tmp/.X11-unix/X0 → 0).
#[cfg(target_os = "linux")]
fn premier_ecran_x11() -> Option<u32> {
    std::fs::read_dir("/tmp/.X11-unix")
        .ok()?
        .flatten()
        .filter_map(|e| e.file_name().to_str()?.strip_prefix('X')?.parse().ok())
        .min()
}
