//! Prise de la capture, selon le système.
//!
//! - Linux (Wayland) : portail XDG.
//!   - Zone : capture plein écran sans dialogue (la zone est ensuite
//!     tracée dans notre propre sélecteur, voir `selection.rs`).
//!   - Fenêtre : sélecteur interactif de GNOME.
//! - Windows : capture du premier écran avec `xcap`.

use image::RgbaImage;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ModeCapture {
    Zone,
    Fenetre,
    /// Choix de la zone à filmer (même capture que Zone ; « Plein écran »
    /// dans la sélection pour tout l'écran).
    Video,
}

impl ModeCapture {
    pub fn depuis_texte(texte: &str) -> Option<Self> {
        match texte {
            "zone" => Some(Self::Zone),
            "fenetre" => Some(Self::Fenetre),
            "video" => Some(Self::Video),
            _ => None,
        }
    }
}

/// Bloquant : à appeler depuis un thread, pas depuis l'interface.
/// Écran de la dernière capture (Windows) : position et taille en pixels,
/// facteur d'échelle. Sert à ouvrir la sélection et à filmer au bon endroit.
#[derive(Clone, Copy)]
pub struct Ecran {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    /// Lu par les effets à l'écran (Windows seulement).
    #[cfg_attr(not(windows), allow(dead_code))]
    pub f: f32,
}

pub static ECRAN: std::sync::Mutex<Option<Ecran>> = std::sync::Mutex::new(None);

pub fn ecran() -> Option<Ecran> {
    *ECRAN.lock().unwrap_or_else(|e| e.into_inner())
}

/// Facteur d'échelle de l'écran principal (bits d'un f32 ; 1.0 au départ).
static ECHELLE_PRINCIPALE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x3f80_0000);

/// egui-winit convertit la position et la taille d'une *nouvelle* fenêtre
/// en pixels avec l'échelle de l'écran principal, quel que soit l'écran visé.
pub fn echelle_principale() -> f32 {
    f32::from_bits(ECHELLE_PRINCIPALE.load(std::sync::atomic::Ordering::Relaxed))
}

/// Windows : pose la fenêtre `titre` exactement sur l'écran `e`, en pixels
/// réels (à appeler à chaque image : ne fait rien si elle y est déjà).
/// egui convertit positions et tailles avec une échelle qui n'est pas
/// toujours celle de l'écran visé : sur un écran à 125 %, la sélection
/// s'ouvrait décalée de ~200 px, l'écran à moitié couvert.
#[cfg(windows)]
pub fn caler_fenetre(titre: &str, e: &Ecran) -> bool {
    #[repr(C)]
    #[derive(PartialEq)]
    struct Rect(i32, i32, i32, i32);
    #[link(name = "user32")]
    extern "system" {
        fn FindWindowW(classe: *const u16, titre: *const u16) -> isize;
        fn GetWindowRect(h: isize, r: *mut Rect) -> i32;
        fn SetWindowPos(h: isize, apres: isize, x: i32, y: i32, l: i32, ht: i32, drapeaux: u32) -> i32;
    }
    const HWND_TOPMOST: isize = -1;
    const SWP_NOACTIVATE: u32 = 0x0010;
    let titre: Vec<u16> = titre.encode_utf16().chain([0]).collect();
    let voulu = Rect(e.x, e.y, e.x + e.w as i32, e.y + e.h as i32);
    unsafe {
        let h = FindWindowW(std::ptr::null(), titre.as_ptr());
        let mut r = Rect(0, 0, 0, 0);
        if h == 0 || GetWindowRect(h, &mut r) == 0 {
            return false;
        }
        if r == voulu {
            return true;
        }
        SetWindowPos(h, HWND_TOPMOST, e.x, e.y, e.w as i32, e.h as i32, SWP_NOACTIVATE);
        false
    }
}

/// Windows : la souris est-elle sur l'écran `e` ?
#[cfg(windows)]
pub fn souris_sur(e: &Ecran) -> bool {
    souris().is_some_and(|[x, y]| (e.x..e.x + e.w as i32).contains(&x) && (e.y..e.y + e.h as i32).contains(&y))
}

/// Windows : la position de la souris, en pixels du bureau.
#[cfg(windows)]
pub fn souris() -> Option<[i32; 2]> {
    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }
    #[link(name = "user32")]
    extern "system" {
        fn GetCursorPos(p: *mut Point) -> i32;
    }
    let mut p = Point { x: 0, y: 0 };
    (unsafe { GetCursorPos(&mut p) } != 0).then_some([p.x, p.y])
}

/// Windows : disposition des écrans (nombre, puis zone qu'ils couvrent
/// ensemble) ; elle change quand on branche ou débranche un écran.
#[cfg(windows)]
pub fn disposition_ecrans() -> [i32; 5] {
    #[link(name = "user32")]
    extern "system" {
        fn GetSystemMetrics(i: i32) -> i32;
    }
    // SM_CMONITORS, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN
    [80, 76, 77, 78, 79].map(|i| unsafe { GetSystemMetrics(i) })
}

/// Position et taille (en points egui) d'une nouvelle fenêtre qui doit
/// couvrir exactement cet écran, même si son échelle diffère du principal.
pub fn fenetre_sur(e: &Ecran, zoom: f32) -> ([f32; 2], [f32; 2]) {
    let p = echelle_principale() * zoom;
    (
        [e.x as f32 / p, e.y as f32 / p],
        [e.w as f32 / p, e.h as f32 / p],
    )
}

/// Une image par écran capturé, avec sa place (Windows ; None ailleurs).
/// Windows, Zone / Vidéo / Fenêtre : tous les écrans, pour tracer la zone
/// sur n'importe lequel. Sinon : une seule image.
pub fn capturer(mode: ModeCapture) -> Result<Vec<(Option<Ecran>, RgbaImage)>, String> {
    imp::capturer(mode)
}

#[cfg(target_os = "linux")]
mod imp {
    use super::ModeCapture;
    use ashpd::desktop::screenshot::Screenshot;
    use image::RgbaImage;

    pub fn capturer(mode: ModeCapture) -> Result<Vec<(Option<super::Ecran>, RgbaImage)>, String> {
        un(mode).map(|i| vec![(None, i)])
    }

    fn un(mode: ModeCapture) -> Result<RgbaImage, String> {
        let interactif = mode == ModeCapture::Fenetre;

        let uri = pollster::block_on(async {
            let reponse = Screenshot::request()
                .interactive(interactif)
                .send()
                .await?
                .response()?;
            Ok::<_, ashpd::Error>(reponse.uri().clone())
        })
        .map_err(|e| tf!("Capture annulée ou refusée ({e})", "Capture cancelled or denied ({e})"))?;

        let chemin = uri
            .to_file_path()
            .map_err(|_| tf!("Adresse de fichier inattendue : {uri}", "Unexpected file address: {uri}"))?;

        let image = image::open(&chemin)
            .map_err(|e| tf!("Impossible de lire {} : {e}", "Cannot read {}: {e}", chemin.display()))?
            .to_rgba8();

        // Le portail dépose son propre fichier : on le supprime,
        // c'est nous qui gérons la sauvegarde.
        let _ = std::fs::remove_file(&chemin);

        Ok(image)
    }
}

#[cfg(target_os = "windows")]
mod imp {
    use super::ModeCapture;
    use image::RgbaImage;

    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }
    #[link(name = "user32")]
    extern "system" {
        fn GetCursorPos(p: *mut Point) -> i32;
    }

    /// L'écran où se trouve la souris ; à défaut, le principal, puis le premier.
    fn sous_souris() -> Result<xcap::Monitor, String> {
        let mut p = Point { x: 0, y: 0 };
        if unsafe { GetCursorPos(&mut p) } != 0 {
            if let Ok(m) = xcap::Monitor::from_point(p.x, p.y) {
                return Ok(m);
            }
        }
        let ecrans = xcap::Monitor::all()
            .map_err(|e| tf!("Écrans introuvables : {e}", "No screens found: {e}"))?;
        let principal = ecrans.iter().position(|m| m.is_primary().unwrap_or(false));
        ecrans
            .into_iter()
            .nth(principal.unwrap_or(0))
            .ok_or_else(|| t!("Aucun écran trouvé", "No screen found").to_string())
    }

    fn place(m: &xcap::Monitor) -> Option<super::Ecran> {
        let (x, y, w, h, f) = (m.x().ok()?, m.y().ok()?, m.width().ok()?, m.height().ok()?, m.scale_factor().ok()?);
        Some(super::Ecran { x, y, w, h, f })
    }

    fn image(m: &xcap::Monitor) -> Result<RgbaImage, String> {
        let brute = m
            .capture_image()
            .map_err(|e| tf!("Échec de la capture : {e}", "Capture failed: {e}"))?;
        // On reconstruit l'image avec notre version du crate `image`
        // (xcap peut en utiliser une autre).
        let (largeur, hauteur) = (brute.width(), brute.height());
        RgbaImage::from_raw(largeur, hauteur, brute.into_raw())
            .ok_or_else(|| t!("Image capturée invalide", "Invalid captured image").to_string())
    }

    pub fn capturer(mode: ModeCapture) -> Result<Vec<(Option<super::Ecran>, RgbaImage)>, String> {
        let ecrans = xcap::Monitor::all().unwrap_or_default();
        if let Some(f) = ecrans
            .iter()
            .find(|m| m.is_primary().unwrap_or(false))
            .and_then(|m| m.scale_factor().ok())
        {
            super::ECHELLE_PRINCIPALE.store(f.to_bits(), std::sync::atomic::Ordering::Relaxed);
        }
        let souris = sous_souris()?;
        let ici = place(&souris);
        *super::ECRAN.lock().unwrap_or_else(|e| e.into_inner()) = ici;
        if !matches!(mode, ModeCapture::Zone | ModeCapture::Video | ModeCapture::Fenetre) {
            return Ok(vec![(ici, image(&souris)?)]);
        }
        let autres: Vec<super::Ecran> = ecrans
            .iter()
            .filter_map(place)
            .filter(|e| Some((e.x, e.y)) != ici.map(|i| (i.x, i.y)))
            .collect();
        // Tous les écrans en même temps : chaque capture prend 30 à 90 ms.
        std::thread::scope(|s| {
            let fils: Vec<_> = autres
                .iter()
                .map(|&e| {
                    s.spawn(move || {
                        let m = xcap::Monitor::from_point(e.x, e.y).ok()?;
                        image(&m).ok().map(|i| (Some(e), i))
                    })
                })
                .collect();
            let principale = image(&souris);
            // Les autres écrans d'abord : celui de la souris, ouvert en dernier, a le clavier.
            let mut images: Vec<_> = fils.into_iter().filter_map(|f| f.join().ok().flatten()).collect();
            images.push((ici, principale?));
            Ok(images)
        })
    }
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
mod imp {
    use super::ModeCapture;
    use image::RgbaImage;

    pub fn capturer(_mode: ModeCapture) -> Result<Vec<(Option<super::Ecran>, RgbaImage)>, String> {
        Err(t!("Système non pris en charge", "Unsupported system").to_string())
    }
}

/// Windows : les images des écrans assemblées en une seule, chacune à sa
/// place (pixels réels) ; ce qu'aucun écran ne couvre reste transparent.
/// Rend aussi le rectangle couvert. Une seule fenêtre de sélection pour
/// tous les écrans : Windows met ~350 ms à créer chaque fenêtre OpenGL.
#[cfg(windows)]
pub fn assembler(images: &[(Ecran, RgbaImage)]) -> (Ecran, RgbaImage) {
    let x0 = images.iter().map(|(e, _)| e.x).min().unwrap_or(0);
    let y0 = images.iter().map(|(e, _)| e.y).min().unwrap_or(0);
    let x1 = images.iter().map(|(e, _)| e.x + e.w as i32).max().unwrap_or(0);
    let y1 = images.iter().map(|(e, _)| e.y + e.h as i32).max().unwrap_or(0);
    let mut tout = RgbaImage::new((x1 - x0) as u32, (y1 - y0) as u32);
    for (e, i) in images {
        image::imageops::replace(&mut tout, i, (e.x - x0) as i64, (e.y - y0) as i64);
    }
    let f = images.first().map_or(1.0, |(e, _)| e.f);
    (Ecran { x: x0, y: y0, w: tout.width(), h: tout.height(), f }, tout)
}

/// Windows : une zone [x, y, l, h] tracée sur l'image assemblée (`tout`),
/// ramenée à l'écran qui en contient le plus : cet écran, et la zone sur
/// lui (rognée à ses bords). None si elle ne touche aucun écran.
#[cfg(windows)]
pub fn zone_sur_ecran(tout: &Ecran, ecrans: &[Ecran], [x, y, l, h]: [u32; 4]) -> Option<(Ecran, [u32; 4])> {
    let (zx, zy) = (tout.x + x as i32, tout.y + y as i32);
    let (zx1, zy1) = (zx + l as i32, zy + h as i32);
    let commun = |e: &Ecran| {
        let (ax, ay) = (zx.max(e.x), zy.max(e.y));
        let (bx, by) = (zx1.min(e.x + e.w as i32), zy1.min(e.y + e.h as i32));
        (bx > ax && by > ay).then(|| [ax, ay, bx, by])
    };
    let (e, [ax, ay, bx, by]) = ecrans
        .iter()
        .filter_map(|e| Some((*e, commun(e)?)))
        .max_by_key(|(_, [ax, ay, bx, by])| (bx - ax) as i64 * (by - ay) as i64)?;
    Some((e, [(ax - e.x) as u32, (ay - e.y) as u32, (bx - ax) as u32, (by - ay) as u32]))
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    fn ecran(x: i32, y: i32, w: u32, h: u32) -> Ecran {
        Ecran { x, y, w, h, f: 1.0 }
    }

    #[test]
    fn assemble_a_la_bonne_place() {
        // Comme ici : un écran à gauche, le principal, un autre en dessous.
        let gauche = ecran(-4, 0, 4, 2);
        let principal = ecran(0, 0, 4, 2);
        let bas = ecran(-2, 2, 4, 3);
        let plein = |e: &Ecran, v| RgbaImage::from_pixel(e.w, e.h, image::Rgba([v, v, v, 255]));
        let (tout, image) =
            assembler(&[(gauche, plein(&gauche, 1)), (principal, plein(&principal, 2)), (bas, plein(&bas, 3))]);
        assert_eq!((tout.x, tout.y, tout.w, tout.h), (-4, 0, 8, 5));
        assert_eq!(image.get_pixel(0, 0).0, [1, 1, 1, 255]);
        assert_eq!(image.get_pixel(7, 1).0, [2, 2, 2, 255]);
        assert_eq!(image.get_pixel(2, 4).0, [3, 3, 3, 255]);
        assert_eq!(image.get_pixel(0, 4).0[3], 0, "hors écran : transparent");
    }

    #[test]
    fn zone_ramenee_a_l_ecran_qui_en_contient_le_plus() {
        let tout = ecran(-100, 0, 200, 100);
        let ecrans = [ecran(-100, 0, 100, 100), ecran(0, 0, 100, 100)];
        // De x=-20 à x=+40 (sur l'image : 80..140) : surtout sur le principal.
        let (e, zone) = zone_sur_ecran(&tout, &ecrans, [80, 10, 60, 20]).unwrap();
        assert_eq!((e.x, zone), (0, [0, 10, 40, 20]));
        // Entièrement sur l'écran de gauche.
        let (e, zone) = zone_sur_ecran(&tout, &ecrans, [5, 5, 10, 10]).unwrap();
        assert_eq!((e.x, zone), (-100, [5, 5, 10, 10]));
    }
}
