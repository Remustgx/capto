//! Accueil de la première ouverture : réglages essentiels, puis tour des fonctions.
//! Revient par Réglages → Système → « Revoir l'accueil ».

use super::*;

const PAGES: usize = 4;

impl App {
    pub(super) fn dessiner_accueil(&mut self, ctx: &egui::Context) {
        let Some(page) = self.accueil else { return };
        let mut ouvert = true;
        let mut aller: Option<usize> = None;
        let mut fini = false;
        let mut changer_demarrage: Option<bool> = None;
        let mut installer_raccourci = false;

        egui::Window::new(tf!("Bienvenue dans {NOM}", "Welcome to {NOM}"))
            .open(&mut ouvert)
            .collapsible(false)
            .resizable(false)
            .default_width(460.0)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.set_width(460.0);
                ui.label(theme::discret(tf!("Étape {} sur {PAGES}", "Step {} of {PAGES}", page + 1)));
                ui.add_space(6.0);
                match page {
                    0 => {
                        ui.label(t!(
                            "Capto prend des captures d'écran et des vidéos, puis te laisse les annoter. \
                             Quelques réglages rapides, et c'est parti.",
                            "Capto takes screenshots and screen recordings, then lets you annotate them. \
                             A few quick settings and you're set.",
                        ));
                        ui.add_space(8.0);
                        ui.label(RichText::new(t!("Langue", "Language")).strong());
                        ui.horizontal(|ui| {
                            for l in crate::langue::Langue::TOUTES {
                                ui.radio_value(&mut self.langue, l, l.nom());
                            }
                        });
                        ui.add_space(8.0);
                        ui.label(RichText::new(t!("Couleur d'accent", "Accent color")).strong());
                        ui.horizontal(|ui| {
                            for a in theme::Accent::TOUS {
                                if theme::pastille(ui, a.couleur(), self.accent == a)
                                    .on_hover_text(a.nom())
                                    .clicked()
                                {
                                    self.accent = a;
                                }
                            }
                        });
                    }
                    1 => {
                        ui.label(RichText::new(t!("Démarrage", "Startup")).strong());
                        let mut demarrage = self.demarrage;
                        if ui
                            .checkbox(&mut demarrage, tf!("Lancer {NOM} au démarrage de l'ordinateur", "Start {NOM} when the computer starts"))
                            .changed()
                        {
                            changer_demarrage = Some(demarrage);
                        }
                        ui.add_space(8.0);
                        ui.label(RichText::new(t!("Raccourcis clavier", "Keyboard shortcuts")).strong());
                        let r = &self.raccourcis;
                        for (nom, touche) in [
                            (t!("Zone", "Area"), &r.zone),
                            (t!("Fenêtre", "Window"), &r.fenetre),
                            (t!("Vidéo", "Video"), &r.video),
                        ] {
                            if !touche.is_empty() {
                                ui.label(format!("{nom} : {}", reglages::nom_raccourci(touche)));
                            }
                        }
                        if ui.button(t!("Activer les raccourcis", "Turn on shortcuts")).clicked() {
                            installer_raccourci = true;
                        }
                        #[cfg(windows)]
                        {
                            ui.add_space(4.0);
                            ui.label(theme::discret(t!(
                                "Si Impr. écran ouvre l'Outil Capture de Windows, coupe « Utiliser la touche \
                                 Impr. écran pour ouvrir la capture d'écran » dans les paramètres du clavier.",
                                "If Print Screen opens the Windows Snipping Tool, turn off \"Use the Print \
                                 screen key to open screen capture\" in the keyboard settings.",
                            )));
                            if ui.button(t!("Ouvrir les paramètres du clavier", "Open keyboard settings")).clicked() {
                                let _ = std::process::Command::new("explorer")
                                    .arg("ms-settings:easeofaccess-keyboard")
                                    .spawn();
                            }
                        }
                        if let Some(m) = &self.message_systeme {
                            ui.add_space(4.0);
                            ui.label(theme::discret(m.as_str()));
                        }
                    }
                    2 => {
                        ui.label(RichText::new(t!("Après une capture", "After a screenshot")).strong());
                        ui.checkbox(&mut self.copie_auto, t!("Copier dans le presse-papier", "Copy to clipboard"));
                        ui.checkbox(&mut self.sauvegarde_auto, t!("Enregistrer automatiquement", "Save automatically"));
                        ui.checkbox(&mut self.editeur_auto, t!("Ouvrir l'éditeur", "Open the editor"));
                        ui.add_space(8.0);
                        ui.label(RichText::new(t!("Format des images", "Image format")).strong());
                        ui.horizontal(|ui| {
                            for f in sortie::FormatImage::TOUS {
                                ui.radio_value(&mut self.format_image, f, f.nom());
                            }
                        });
                        ui.label(theme::discret(sortie::dossier_captures().display().to_string()));
                    }
                    _ => {
                        ui.label(RichText::new(t!("Ce que Capto sait faire", "What Capto can do")).strong());
                        ui.add_space(4.0);
                        egui::Grid::new("accueil-tour").num_columns(2).spacing(vec2(12.0, 10.0)).show(ui, |ui| {
                            for (icone, titre, texte) in fonctions() {
                                let (rect, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
                                icones::dessiner(ui.painter(), rect, icone, theme::accent());
                                ui.vertical(|ui| {
                                    ui.label(RichText::new(titre).strong());
                                    ui.label(theme::discret(texte));
                                });
                                ui.end_row();
                            }
                        });
                        ui.add_space(4.0);
                        ui.label(theme::discret(t!(
                            "Survole le petit onglet en haut de l'écran, ou clique l'icône près de l'horloge.",
                            "Hover the small tab at the top of the screen, or click the icon near the clock.",
                        )));
                    }
                }
                ui.add_space(10.0);
                ui.separator();
                ui.horizontal(|ui| {
                    if page > 0 && ui.button(t!("Précédent", "Back")).clicked() {
                        aller = Some(page - 1);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if page + 1 < PAGES {
                            if theme::bouton(ui, Icone::Valider, Some(t!("Suivant", "Next")), Genre::Principal).clicked() {
                                aller = Some(page + 1);
                            }
                            if ui.button(t!("Passer", "Skip")).clicked() {
                                fini = true;
                            }
                        } else if theme::bouton(ui, Icone::Valider, Some(t!("Terminer", "Finish")), Genre::Principal).clicked() {
                            fini = true;
                        }
                    });
                });
            });

        if let Some(actif) = changer_demarrage {
            self.changer_demarrage(actif);
        }
        if installer_raccourci {
            self.message_systeme = Some(match raccourci::installer(&self.raccourcis) {
                Ok(m) | Err(m) => m,
            });
        }
        if fini || !ouvert {
            self.accueil = None;
            self.accueil_vu = true;
        } else if aller.is_some() {
            self.accueil = aller;
        }
    }
}

/// Une ligne par fonction : icône, titre, explication.
fn fonctions() -> [(Icone, &'static str, &'static str); 7] {
    [
        (Icone::Zone, t!("Capture de zone", "Area screenshot"),
         t!("L'écran se fige, tu traces un rectangle (loupe au pixel près).", "The screen freezes, you draw a rectangle (pixel magnifier).")),
        (Icone::Fenetre, t!("Fenêtre, plein écran, minuteur", "Window, full screen, timer"),
         t!("Une fenêtre entière, tout l'écran, ou après 3, 5 ou 10 s.", "A whole window, the full screen, or after 3, 5 or 10 s.")),
        (Icone::Fleche, t!("Éditeur", "Editor"),
         t!("Flèches, formes, texte, bulles, étapes numérotées, surligneur, recadrage.", "Arrows, shapes, text, callouts, numbered steps, highlighter, crop.")),
        (Icone::Flou, t!("Flou et effets", "Blur and effects"),
         t!("Floute ce qui est privé ; ombre, coins arrondis, papier déchiré, filigrane.", "Blur private info; shadow, rounded corners, torn paper, watermark.")),
        (Icone::Video, t!("Vidéo", "Video"),
         t!("Enregistre une zone ou l'écran en MP4, avec compte à rebours.", "Record an area or the screen to MP4, with a countdown.")),
        (Icone::Gif, t!("Couper et exporter", "Trim and export"),
         t!("Coupe le début et la fin, exporte en MP4, WebM ou GIF.", "Trim the start and end, export to MP4, WebM or GIF.")),
        (Icone::Galerie, t!("Galerie", "Gallery"),
         t!("Toutes tes captures, retouchables plus tard ; copie auto dans le presse-papier.", "All your screenshots, editable later; copied to the clipboard automatically.")),
    ]
}
