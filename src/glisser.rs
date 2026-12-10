//! Glisser une capture ou une vidéo hors de Capto (dossier, courriel, site web).
//!
//! - Windows : vrai glisser-déposer (OLE) depuis la liste, crate `drag`.
//! - Linux : le serveur d'affichage réserve la souris à la fenêtre où le
//!   bouton a été enfoncé ; une petite fenêtre GTK (python3-gi, présent sur
//!   Ubuntu, Debian et Fedora avec GNOME) montre la capture : on la glisse
//!   depuis là. Marche sous Wayland comme sous X11.

use std::path::Path;

#[cfg(target_os = "linux")]
pub fn glisser(chemin: &Path) -> Result<(), String> {
    const SCRIPT: &str = include_str!("glisser/fenetre.py");
    let titre = chemin.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let consigne = tf!("{titre}\nGlisse-moi vers un dossier ou un site", "{titre}\nDrag me to a folder or a website");
    let mut c = std::process::Command::new("python3");
    // La vraie session Wayland (Capto, lui, tourne sous XWayland) : glisser vers toutes les applis.
    if let Some(w) = std::env::var_os("CAPTO_WAYLAND_DISPLAY") {
        c.env("WAYLAND_DISPLAY", w).env("GDK_BACKEND", "wayland,x11");
    }
    let mut enfant = c
        .args(["-I", "-c", SCRIPT])
        .arg(chemin)
        .arg(consigne)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| tf!("python3 introuvable : {e}", "python3 not found: {e}"))?;
    // Ramasse le processus à sa fin (pas de zombie).
    std::thread::spawn(move || {
        let _ = enfant.wait();
    });
    Ok(())
}

#[cfg(windows)]
pub fn glisser(chemin: &Path) -> Result<(), String> {
    use raw_window_handle::{HandleError, HasWindowHandle, RawWindowHandle, Win32WindowHandle, WindowHandle};
    struct Fenetre(isize);
    impl HasWindowHandle for Fenetre {
        fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
            let h = std::num::NonZeroIsize::new(self.0).ok_or(HandleError::Unavailable)?;
            // SAFETY : la fenêtre au premier plan (celle de Capto, où l'on glisse) vit pendant l'appel.
            Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::Win32(Win32WindowHandle::new(h))) })
        }
    }
    #[link(name = "user32")]
    extern "system" {
        fn GetForegroundWindow() -> isize;
    }
    // Petite image sous la souris pendant le glissement (rien pour une vidéo).
    let mut apercu = Vec::new();
    if let Ok(i) = image::open(chemin) {
        let _ = i.thumbnail(160, 160).write_to(&mut std::io::Cursor::new(&mut apercu), image::ImageFormat::Png);
    }
    drag::start_drag(
        &Fenetre(unsafe { GetForegroundWindow() }),
        drag::DragItem::Files(vec![chemin.to_path_buf()]),
        drag::Image::Raw(apercu),
        |_, _| {},
        drag::Options::default(),
    )
    .map_err(|e| e.to_string())
}

#[cfg(not(any(target_os = "linux", windows)))]
pub fn glisser(_chemin: &Path) -> Result<(), String> {
    Err(t!("Système non pris en charge", "Unsupported system").to_string())
}
