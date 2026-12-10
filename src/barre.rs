//! Icône dans la barre du système : en haut à droite sous Ubuntu
//! (AppIndicator), près de l'horloge sous Windows. Son menu lance les
//! captures ; pendant une vidéo elle devient rouge et propose Arrêter / Pause.
//!
//! Chaque choix du menu passe par la file des commandes (ipc::envoyer_local),
//! comme Impr. écran.

use crate::rendu;

const ORANGE: [u8; 4] = [255, 106, 61, 255];
const ROUGE: [u8; 4] = [220, 38, 38, 255];

/// (commande, texte) du menu, selon l'état.
fn entrees(enregistre: bool, pause: bool) -> Vec<(&'static str, &'static str)> {
    if enregistre {
        vec![
            ("stop", t!("Arrêter l'enregistrement", "Stop recording")),
            ("pause", if pause { t!("Reprendre", "Resume") } else { t!("Pause", "Pause") }),
        ]
    } else {
        vec![
            ("zone", t!("Zone", "Area")),
            ("fenetre", t!("Fenêtre", "Window")),
            ("ecran", t!("Écran", "Screen")),
            ("video", t!("Vidéo", "Video")),
            ("", ""),
            ("afficher", t!("Ouvrir Capto", "Open Capto")),
            ("quitter", t!("Quitter", "Quit")),
        ]
    }
}

fn logo(taille: u32, enregistre: bool) -> image::RgbaImage {
    rendu::logo_de(taille, if enregistre { ROUGE } else { ORANGE })
}

pub struct Barre {
    etat: (bool, bool),
    imp: imp::Icone,
}

impl Barre {
    /// None si le système n'a pas de zone d'icônes (le widget prend le relais).
    pub fn demarrer() -> Option<Self> {
        Some(Barre { etat: (false, false), imp: imp::Icone::demarrer()? })
    }

    /// À appeler à chaque image : ne fait rien tant que l'état ne change pas.
    pub fn suivre(&mut self, enregistre: bool, pause: bool) {
        if self.etat != (enregistre, pause) {
            self.etat = (enregistre, pause);
            self.imp.changer(enregistre, pause);
        }
    }
}

// ───────────────────────── Linux ─────────────────────────

#[cfg(target_os = "linux")]
mod imp {
    use ksni::blocking::TrayMethods;

    struct Tray {
        enregistre: bool,
        pause: bool,
    }

    impl ksni::Tray for Tray {
        const MENU_ON_ACTIVATE: bool = true;

        fn id(&self) -> String {
            "capto".into()
        }
        fn title(&self) -> String {
            "Capto".into()
        }
        fn icon_pixmap(&self) -> Vec<ksni::Icon> {
            [22, 32, 64]
                .into_iter()
                .map(|t| {
                    let mut data = super::logo(t, self.enregistre).into_raw();
                    // RGBA → ARGB (ordre réseau)
                    data.chunks_exact_mut(4).for_each(|p| p.rotate_right(1));
                    ksni::Icon { width: t as i32, height: t as i32, data }
                })
                .collect()
        }
        fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
            use ksni::menu::StandardItem;
            super::entrees(self.enregistre, self.pause)
                .into_iter()
                .map(|(commande, texte)| {
                    if commande.is_empty() {
                        return ksni::MenuItem::Separator;
                    }
                    StandardItem {
                        label: texte.into(),
                        activate: Box::new(move |_: &mut Self| crate::ipc::envoyer_local(commande)),
                        ..Default::default()
                    }
                    .into()
                })
                .collect()
        }
    }

    pub struct Icone(ksni::blocking::Handle<Tray>);

    impl Icone {
        pub fn demarrer() -> Option<Self> {
            match (Tray { enregistre: false, pause: false }).spawn() {
                Ok(h) => Some(Icone(h)),
                Err(e) => {
                    eprintln!("Icône de barre indisponible : {e}");
                    None
                }
            }
        }
        pub fn changer(&mut self, enregistre: bool, pause: bool) {
            self.0.update(|t| {
                t.enregistre = enregistre;
                t.pause = pause;
            });
        }
    }
}

// ───────────────────────── Windows ─────────────────────────

#[cfg(target_os = "windows")]
mod imp {
    use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

    pub struct Icone(TrayIcon);

    fn icone(enregistre: bool) -> Option<Icon> {
        Icon::from_rgba(super::logo(32, enregistre).into_raw(), 32, 32).ok()
    }

    fn menu(enregistre: bool, pause: bool) -> Menu {
        let menu = Menu::new();
        for (commande, texte) in super::entrees(enregistre, pause) {
            let _ = if commande.is_empty() {
                menu.append(&PredefinedMenuItem::separator())
            } else {
                menu.append(&MenuItem::with_id(commande, texte, true, None))
            };
        }
        menu
    }

    impl Icone {
        pub fn demarrer() -> Option<Self> {
            MenuEvent::set_event_handler(Some(|e: MenuEvent| crate::ipc::envoyer_local(&e.id.0)));
            let icone = TrayIconBuilder::new()
                .with_menu(Box::new(menu(false, false)))
                .with_icon(icone(false)?)
                .with_tooltip("Capto")
                .build();
            match icone {
                Ok(i) => Some(Icone(i)),
                Err(e) => {
                    eprintln!("Icône de barre indisponible : {e}");
                    None
                }
            }
        }
        pub fn changer(&mut self, enregistre: bool, pause: bool) {
            let _ = self.0.set_icon(icone(enregistre));
            self.0.set_menu(Some(Box::new(menu(enregistre, pause))));
        }
    }
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
mod imp {
    pub struct Icone;
    impl Icone {
        pub fn demarrer() -> Option<Self> {
            None
        }
        pub fn changer(&mut self, _: bool, _: bool) {}
    }
}
