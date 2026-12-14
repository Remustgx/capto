//! Panneau ouvert par un clic gauche sur l'icône de la barre du système :
//! les captures, le retardateur, la grande fenêtre et les réglages.
//! Il se ferme au clic ailleurs, avec Échap, ou après un choix.

use super::*;

const TAILLE: egui::Vec2 = egui::Vec2::new(500.0, 108.0);

pub(super) struct Panneau {
    position: egui::Pos2,
    a_eu_focus: bool,
    /// Quand la souris est sortie du panneau (sans focus : on ferme après un temps).
    sortie: Option<Instant>,
    a_eu_souris: bool,
}

enum Choix {
    Capture(ModeCapture),
    Delai,
    Ouvrir,
    Reglages,
    Fermer,
}

impl App {
    /// Ouvre le panneau près de l'icône, ou le ferme s'il est ouvert.
    pub(super) fn basculer_panneau(&mut self, ctx: &egui::Context) {
        if self.panneau.take().is_some() {
            return;
        }
        let ecran = ctx
            .input(|i| i.viewport().monitor_size)
            .unwrap_or(vec2(1920.0, 1080.0));
        let ppp = ctx.pixels_per_point();
        let marge = 12.0;
        let x_max = (ecran.x - TAILLE.x - marge).max(0.0);
        let position = match crate::barre::position_clic() {
            // Au-dessus de l'icône si elle est en bas (Windows), dessous sinon.
            Some((x, y)) => {
                let (x, y) = (x / ppp, y / ppp);
                let y = if y > ecran.y / 2.0 {
                    y - TAILLE.y - marge
                } else {
                    y + marge
                };
                pos2((x - TAILLE.x / 2.0).clamp(marge, x_max), y.max(0.0))
            }
            None if cfg!(windows) => pos2(x_max, ecran.y - TAILLE.y - 60.0),
            None => pos2(x_max, 40.0),
        };
        self.panneau = Some(Panneau {
            position,
            a_eu_focus: false,
            sortie: None,
            a_eu_souris: false,
        });
    }

    pub(super) fn afficher_panneau(&mut self, ctx: &egui::Context) {
        let Some(p) = self.panneau.as_mut() else {
            return;
        };
        let delai = self.delai;
        let mut choix = None;
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("capto-panneau"),
            egui::ViewportBuilder::default()
                .with_title(tf!("{NOM} – panneau", "{NOM} – panel"))
                .with_decorations(false)
                .with_resizable(false)
                .with_taskbar(false)
                .with_window_level(egui::WindowLevel::AlwaysOnTop)
                .with_position(p.position)
                .with_inner_size(TAILLE),
            |ctx, _| {
                let (focus, echap, fermer, survol) = ctx.input(|i| {
                    (
                        i.viewport().focused,
                        i.key_pressed(egui::Key::Escape),
                        i.viewport().close_requested(),
                        i.pointer.hover_pos().is_some(),
                    )
                });
                if focus == Some(true) {
                    p.a_eu_focus = true;
                }
                if survol {
                    p.a_eu_souris = true;
                    p.sortie = None;
                } else if p.a_eu_souris && p.sortie.is_none() {
                    p.sortie = Some(Instant::now());
                }
                // Clic ailleurs ; ou, si le système ne nous a jamais donné le
                // focus, souris partie depuis un moment.
                let parti = p.sortie.is_some_and(|t| t.elapsed() > Duration::from_millis(1200));
                if echap
                    || fermer
                    || (p.a_eu_focus && focus == Some(false))
                    || (!p.a_eu_focus && parti)
                {
                    choix = Some(Choix::Fermer);
                }
                if p.sortie.is_some() {
                    ctx.request_repaint_after(Duration::from_millis(200));
                }

                egui::CentralPanel::default()
                    .frame(
                        egui::Frame::none()
                            .fill(theme::FOND)
                            .stroke(Stroke::new(1.0_f32, theme::BORDURE))
                            .inner_margin(12.0),
                    )
                    .show(ctx, |ui| {
                        ui.horizontal(|ui| {
                            theme::entete_logo(ui);
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if theme::bouton(ui, Icone::Reglages, None, Genre::Normal)
                                    .on_hover_text(t!("Réglages", "Settings"))
                                    .clicked()
                                {
                                    choix = Some(Choix::Reglages);
                                }
                                if theme::bouton(ui, Icone::Agrandir, Some(t!("Ouvrir", "Open")), Genre::Normal)
                                    .on_hover_text(tf!("Ouvrir la fenêtre de {NOM}", "Open the {NOM} window"))
                                    .clicked()
                                {
                                    choix = Some(Choix::Ouvrir);
                                }
                            });
                        });
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if theme::bouton(ui, Icone::Zone, Some(t!("Zone", "Area")), Genre::Actif).clicked() {
                                choix = Some(Choix::Capture(ModeCapture::Zone));
                            }
                            if cfg!(target_os = "linux")
                                && theme::bouton(ui, Icone::Fenetre, Some(t!("Fenêtre", "Window")), Genre::Normal)
                                    .clicked()
                            {
                                choix = Some(Choix::Capture(ModeCapture::Fenetre));
                            }
                            if theme::bouton(ui, Icone::Ecran, Some(t!("Écran", "Screen")), Genre::Normal).clicked() {
                                choix = Some(Choix::Capture(ModeCapture::Ecran));
                            }
                            if theme::bouton(ui, Icone::Video, Some(t!("Vidéo", "Video")), Genre::Normal).clicked() {
                                choix = Some(Choix::Capture(ModeCapture::Video));
                            }
                            let (texte, genre) = if delai > 0 {
                                (tf!("Délai {delai} s", "Delay {delai} s"), Genre::Actif)
                            } else {
                                (t!("Sans délai", "No delay").to_string(), Genre::Normal)
                            };
                            if theme::bouton(ui, Icone::Minuteur, Some(&texte), genre)
                                .on_hover_text(t!(
                                    "Retardateur : pratique pour capturer un menu",
                                    "Timer: handy to capture a menu"
                                ))
                                .clicked()
                            {
                                choix = Some(Choix::Delai);
                            }
                        });
                    });
            },
        );

        match choix {
            None => {}
            Some(Choix::Delai) => self.delai_suivant(),
            Some(Choix::Fermer) => self.panneau = None,
            Some(Choix::Capture(mode)) => {
                // Panneau encore là pendant lancer_capture : il compte parmi
                // les fenêtres dont il faut attendre l'effacement.
                self.lancer_capture(ctx, mode);
                self.panneau = None;
            }
            Some(Choix::Ouvrir) => {
                self.panneau = None;
                self.ouvrir_fenetre(ctx);
            }
            Some(Choix::Reglages) => {
                self.panneau = None;
                self.reglages_ouverts = true;
                self.etat_effets = Some(effets::etat());
                self.ouvrir_fenetre(ctx);
            }
        }
    }
}
