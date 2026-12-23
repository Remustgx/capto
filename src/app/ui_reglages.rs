//! Fenêtre Réglages (sortie de `dessiner_fenetre`, dans app.rs).

use super::*;

impl App {
    /// Active ou coupe le lancement au démarrage (Réglages et accueil).
    pub(super) fn changer_demarrage(&mut self, actif: bool) {
        match bureau::definir_demarrage(actif) {
            Ok(()) => {
                self.demarrage = actif;
                self.message_systeme = Some(if actif {
                    tf!(
                        "{NOM} se lancera à la prochaine ouverture de session.",
                        "{NOM} will start at your next login.",
                    )
                } else {
                    tf!(
                        "{NOM} ne se lancera plus tout seul.",
                        "{NOM} will no longer start automatically.",
                    )
                });
            }
            Err(e) => self.message_systeme = Some(e),
        }
    }

    /// Dessine la fenêtre Réglages si elle est ouverte, puis exécute ce qu'on y a cliqué.
    pub(super) fn dessiner_reglages(&mut self, ctx: &egui::Context) {
        // Les boutons notent l'action ; on l'exécute après avoir dessiné.
        let mut quitter = false;
        let mut installer_effets = false;
        let mut autoriser_effets = false;
        let mut verifier_effets = false;
        let mut tester_effets = false;
        let mut installer_raccourci = false;
        let mut basculer_apercu_webcam = false;
        let mut retirer_autorisation = false;
        // Some(true) = tester le micro, Some(false) = tester le clic-clac.
        let mut lancer_test_son: Option<bool> = None;
        let mut essayer_declencheur = false;
        let mut changer_demarrage: Option<bool> = None;

        // ── Réglages ──
        if self.reglages_ouverts {
            let mut ouvert = true;
            egui::Window::new(t!("Réglages", "Settings"))
                .open(&mut ouvert)
                .default_width(380.0)
                .collapsible(false)
                .resizable(false)
                .vscroll(true)
                .max_height(560.0)
                .anchor(Align2::RIGHT_TOP, vec2(-16.0, 70.0))
                .show(ctx, |ui| {
                    // Onglets
                    ui.horizontal_wrapped(|ui| {
                        for o in OngletReglages::TOUS {
                            ui.selectable_value(&mut self.onglet_reglages, o, o.nom());
                        }
                    });
                    ui.separator();
                    ui.add_space(4.0);
                    match self.onglet_reglages {
                        OngletReglages::Capture => {
                            ui.label(RichText::new(t!("Après une capture", "After a screenshot")).strong());
                            ui.checkbox(&mut self.copie_auto, t!("Copier dans le presse-papier", "Copy to clipboard"));
                            ui.checkbox(&mut self.sauvegarde_auto, t!("Enregistrer automatiquement", "Save automatically"));
                            ui.checkbox(&mut self.editeur_auto, t!("Ouvrir l'éditeur", "Open the editor"));
                            ui.add_space(6.0);
                            ui.label(RichText::new(t!("Format des images", "Image format")).strong());
                            for f in sortie::FormatImage::TOUS {
                                ui.radio_value(&mut self.format_image, f, f.nom());
                            }
                            ui.add_space(6.0);
                            ui.label(RichText::new(t!("Déclencheur", "Shutter")).strong());
                            ui.checkbox(&mut self.son, t!("Son « clic-clac » d'appareil photo", "Camera shutter sound"));
                            ui.checkbox(&mut self.flash, t!("Flash blanc à l'écran", "White screen flash"));
                            ui.horizontal(|ui| {
                                if ui.small_button(t!("Essayer", "Try it")).clicked() {
                                    essayer_declencheur = true;
                                }
                                if ui
                                    .add_enabled(
                                        self.test_son.is_none(),
                                        egui::Button::new(t!("Tester le son", "Test sound")).small(),
                                    )
                                    .on_hover_text(t!("Joue le clic-clac et dit quel lecteur a servi", "Plays the shutter sound and shows which player was used"))
                                    .clicked()
                                {
                                    lancer_test_son = Some(false);
                                }
                            });
                            if let Some(m) = &self.message_son {
                                ui.label(theme::discret(m.as_str()));
                            }
                        }
                        OngletReglages::Effets => {
                            ui.label(RichText::new(t!("Sur chaque nouvelle capture", "On every new screenshot")).strong());
                            ui.label(theme::discret(
                                t!(
                                "Posés comme des retouches : on peut les enlever dans l'éditeur.",
                                "Added as edits: you can remove them in the editor.",
                            ),
                            ));
                            let e = &mut self.effets_auto;
                            ui.checkbox(&mut e.ombre, t!("Ombre portée", "Drop shadow"));
                            ui.checkbox(&mut e.coins, t!("Coins arrondis", "Rounded corners"));
                            ui.checkbox(&mut e.bordure, t!("Bordure", "Border"));
                            ui.checkbox(&mut e.dechire, t!("Papier déchiré", "Torn paper"));
                            ui.add_space(6.0);
                            ui.separator();
                            ui.label(RichText::new(t!("Filigrane", "Watermark")).strong());
                            let f = &mut self.filigrane;
                            ui.checkbox(&mut f.actif, t!("Signer chaque capture", "Sign every screenshot"));
                            ui.checkbox(&mut f.videos, t!("Signer aussi les vidéos", "Sign videos too"));
                            ui.add_enabled_ui(f.actif || f.videos, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(t!("Texte", "Text"));
                                    ui.add(
                                        egui::TextEdit::singleline(&mut f.texte)
                                            .desired_width(200.0)
                                            .hint_text(t!("© Mon nom", "© My name")),
                                    );
                                });
                                egui::Grid::new("filigrane").num_columns(2).show(ui, |ui| {
                                    ui.label(t!("Coin", "Corner"));
                                    egui::ComboBox::from_id_salt("filigrane-coin")
                                        .width(150.0)
                                        .selected_text(f.coin.nom())
                                        .show_ui(ui, |ui| {
                                            for c in reglages::Coin::TOUS {
                                                ui.selectable_value(&mut f.coin, c, c.nom());
                                            }
                                        });
                                    ui.end_row();
                                    ui.label(t!("Taille", "Size"));
                                    egui::ComboBox::from_id_salt("filigrane-taille")
                                        .width(150.0)
                                        .selected_text(f.taille.nom())
                                        .show_ui(ui, |ui| {
                                            for t in reglages::TailleFiligrane::TOUTES {
                                                ui.selectable_value(&mut f.taille, t, t.nom());
                                            }
                                        });
                                    ui.end_row();
                                    ui.label(t!("Couleur", "Color"));
                                    egui::ComboBox::from_id_salt("filigrane-couleur")
                                        .width(150.0)
                                        .selected_text(f.couleur.nom())
                                        .show_ui(ui, |ui| {
                                            for c in reglages::CouleurFiligrane::TOUTES {
                                                ui.selectable_value(&mut f.couleur, c, c.nom());
                                            }
                                        });
                                    ui.end_row();
                                });
                            });
                        }
                        OngletReglages::Video => {
                        ui.label(RichText::new(t!("Vidéo", "Video")).strong());
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut self.micro, t!("Enregistrer le son du micro", "Record microphone audio"));
                            let texte = if self.test_son.is_some() {
                                t!("Test en cours…", "Testing…")
                            } else {
                                t!("Tester le micro (3 s)", "Test microphone (3 s)")
                            };
                            if ui
                                .add_enabled(self.test_son.is_none(), egui::Button::new(texte).small())
                                .on_hover_text(t!(
                                    "Parle 3 secondes : Capto mesure le niveau puis te fait réécouter",
                                    "Speak for 3 seconds: Capto measures the level, then plays it back",
                                ))
                                .clicked()
                            {
                                lancer_test_son = Some(true);
                            }
                        });
                        if let Some(m) = &self.message_son {
                            ui.label(theme::discret(m.as_str()));
                        }
                        {
                            ui.add_space(4.0);
                            ui.label(RichText::new("Webcam").strong());
                            let w = &mut self.webcam;
                            ui.checkbox(&mut w.actif, t!("Bulle webcam pendant l'enregistrement", "Webcam bubble while recording"));
                            ui.add_enabled_ui(w.actif || self.apercu_webcam, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(t!("Caméra", "Camera"));
                                    let appareils = webcam::appareils();
                                    // Choix absent (autre ordinateur, caméra débranchée) : la première.
                                    if !appareils.contains(&w.appareil) {
                                        if let Some(a) = appareils.first() {
                                            w.appareil = a.clone();
                                        }
                                    }
                                    egui::ComboBox::from_id_salt("webcam-appareil")
                                        .width(130.0)
                                        .selected_text(w.appareil.as_str())
                                        .show_ui(ui, |ui| {
                                            if appareils.is_empty() {
                                                ui.label(t!("Aucune caméra trouvée", "No camera found"));
                                            }
                                            for a in appareils {
                                                let nom = a.clone();
                                                ui.selectable_value(&mut w.appareil, a, nom);
                                            }
                                        });
                                    ui.checkbox(&mut w.miroir, t!("Miroir", "Mirror"));
                                });
                                ui.horizontal(|ui| {
                                    ui.label(t!("Taille", "Size"));
                                    ui.add(egui::Slider::new(&mut w.taille, 140..=400).suffix(" px"));
                                });
                            });
                            let libelle = if self.apercu_webcam {
                                t!("Fermer l'aperçu", "Close preview")
                            } else {
                                t!("Aperçu de la webcam", "Webcam preview")
                            };
                            if ui.small_button(libelle).clicked() {
                                basculer_apercu_webcam = true;
                            }
                            ui.label(theme::discret(
                                t!(
                                "La bulle se déplace à la souris ; elle apparaît dans la vidéo.",
                                "Drag the bubble with the mouse; it appears in the video.",
                            ),
                            ));
                        }
                        ui.horizontal(|ui| {
                            ui.label(t!("Qualité", "Quality"));
                            egui::ComboBox::from_id_salt("qualite-enregistrement")
                                .width(90.0)
                                .selected_text(self.qualite_enregistrement.nom())
                                .show_ui(ui, |ui| {
                                    for q in Qualite::TOUTES {
                                        ui.selectable_value(
                                            &mut self.qualite_enregistrement,
                                            q,
                                            q.nom(),
                                        );
                                    }
                                });
                            ui.label(t!("Images/s", "FPS"));
                            egui::ComboBox::from_id_salt("ips-enregistrement")
                                .width(60.0)
                                .selected_text(self.ips_enregistrement.to_string())
                                .show_ui(ui, |ui| {
                                    for n in [60, 30, 24, 15] {
                                        ui.selectable_value(
                                            &mut self.ips_enregistrement,
                                            n,
                                            n.to_string(),
                                        );
                                    }
                                });
                        });
                        ui.label(theme::discret(tf!(
                            "Vidéos dans {}",
                            "Videos in {}",
                            video::dossier_videos().display()
                        )));
                        if cfg!(target_os = "linux")
                            && ui
                                .small_button(t!("Oublier l'écran mémorisé", "Forget saved screen"))
                                .on_hover_text(
                                    t!(
                                    "Le choix de l'écran à partager sera redemandé au prochain enregistrement",
                                    "You'll be asked again which screen to share next time you record",
                                ),
                                )
                                .clicked()
                        {
                            self.statut = if video::oublier_ecran() {
                                t!(
                                    "Écran oublié : il sera redemandé au prochain enregistrement.",
                                    "Screen forgotten: you'll be asked again next time you record.",
                                )
                                .to_string()
                            } else {
                                t!("Aucun écran mémorisé.", "No saved screen.").to_string()
                            };
                        }
                        ui.add_space(6.0);
                        ui.label(RichText::new(t!("Effets pendant l'enregistrement", "Effects while recording")).strong());
                        let o = &mut self.options_effets;
                        ui.checkbox(&mut o.clics, t!("Animer les clics (gauche, droit, milieu)", "Animate clicks (left, right, middle)"));
                        ui.checkbox(&mut o.halo, t!("Halo autour du curseur", "Halo around the cursor"));
                        ui.checkbox(&mut o.touches, t!("Touches du clavier (en bas au centre)", "Keystrokes (bottom center)"));
                        if o.touches {
                            ui.indent("texte-tape", |ui| {
                                ui.checkbox(&mut o.texte_tape, t!("Montrer aussi le texte tapé", "Also show typed text"))
                                    .on_hover_text(
                                        t!(
                                            "Désactivé : seuls les raccourcis (Ctrl+C…) et les touches \
                                             spéciales s'affichent, jamais un mot de passe.",
                                            "Off: only shortcuts (Ctrl+C…) and special keys are shown, never a password.",
                                        ),
                                    );
                                if o.texte_tape {
                                    ui.label(
                                        RichText::new(
                                            t!(
                                                "⚠ Tout ce que tu tapes, mots de passe compris, \
                                                 serait visible dans la vidéo.",
                                                "⚠ Everything you type, passwords included, would be visible in the video.",
                                            ),
                                        )
                                            .color(theme::accent_clair()),
                                    );
                                }
                            });
                        }
                        ui.checkbox(&mut o.roulette, t!("Roulette de la souris", "Mouse wheel"));
                        ui.checkbox(&mut o.comete, t!("Traînée de comète derrière le curseur", "Comet trail behind the cursor"));
                        ui.checkbox(&mut o.projecteur, t!("Projecteur (assombrit tout sauf le curseur)", "Spotlight (dims everything but the cursor)"));
                        ui.checkbox(&mut o.compte_a_rebours, t!("Compte à rebours 3-2-1 avant de filmer", "3-2-1 countdown before recording"));
                        ui.horizontal(|ui| {
                            ui.label(t!("Couleur", "Color"));
                            for a in theme::Accent::TOUS {
                                let (rect, rep) =
                                    ui.allocate_exact_size(vec2(22.0, 22.0), Sense::click());
                                let p = ui.painter();
                                if o.couleur == a {
                                    p.circle_stroke(rect.center(), 10.0, Stroke::new(1.5_f32, theme::TEXTE));
                                }
                                p.circle_filled(rect.center(), 7.0, a.couleur());
                                if rep.on_hover_text(a.nom()).clicked() {
                                    o.couleur = a;
                                }
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label(t!("Taille", "Size"));
                            for t in effets::TailleEffets::TOUTES {
                                ui.selectable_value(&mut o.taille, t, t.nom());
                            }
                        });
                        let besoin_peripheriques = o.touches || o.roulette;
                        if let Some(etat) = self.etat_effets.filter(|_| cfg!(target_os = "linux")) {
                            let vert = theme::VERT;
                            let orange = theme::accent_clair();
                            match etat.extension {
                                effets::EtatExtension::Prete => {
                                    ui.label(RichText::new(t!("✔ Extension GNOME active", "✔ GNOME extension active")).color(vert));
                                }
                                effets::EtatExtension::AReconnecter => {
                                    ui.label(
                                        RichText::new(
                                            t!(
                                                "Extension installée : déconnecte-toi puis reconnecte-toi une fois.",
                                                "Extension installed: log out and back in once.",
                                            ),
                                        )
                                        .color(orange),
                                    );
                                }
                                effets::EtatExtension::AMettreAJour => {
                                    ui.label(
                                        RichText::new(
                                            t!(
                                                "Nouveaux effets (comète, projecteur, couleur, taille) : \
                                                 déconnecte-toi puis reconnecte-toi une fois pour les charger.",
                                                "New effects (comet, spotlight, color, size): log out and back in once to load them.",
                                            ),
                                        )
                                        .color(orange),
                                    );
                                }
                                effets::EtatExtension::Absente => {
                                    ui.label(theme::discret(
                                        t!(
                                        "Les animations passent par une petite extension GNOME.",
                                        "Animations use a small GNOME extension.",
                                    ),
                                    ));
                                    if ui.button(t!("Installer les effets", "Install effects")).clicked() {
                                        installer_effets = true;
                                    }
                                }
                                effets::EtatExtension::Indisponible => {
                                    ui.label(theme::discret(t!("Effets disponibles seulement sous GNOME.", "Effects are only available on GNOME.")));
                                }
                            }
                            if besoin_peripheriques && !etat.peripheriques {
                                ui.label(
                                    RichText::new(t!("Clavier et roulette : autorisation nécessaire.", "Keyboard and wheel: permission needed."))
                                        .color(orange),
                                );
                                ui.label(theme::discret(
                                    t!(
                                    "Capto doit pouvoir lire clavier et souris. Attention : \
                                     l'autorisation est permanente et vaut pour tout ton \
                                     compte, donc n'importe quel programme lancé par toi \
                                     pourra lire tes frappes, mots de passe compris. \
                                     « Retirer l'autorisation » l'annule.",
                                    "Capto needs to read the keyboard and mouse. Warning: \
                                     the permission is permanent and applies to your whole \
                                     account, so any program you run will be able to read \
                                     your keystrokes, passwords included. \
                                     “Remove permission” undoes it.",
                                ),
                                ));
                                if ui
                                    .button(t!(
                                        "Autoriser (mot de passe, sans déconnexion)",
                                        "Allow (password, no logout)",
                                    ))
                                    .clicked()
                                {
                                    autoriser_effets = true;
                                }
                            }
                        }
                        if let Some(etat) = self.etat_effets.filter(|_| cfg!(target_os = "linux")) {
                            if etat.peripheriques {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(t!("✔ Clavier et roulette accessibles", "✔ Keyboard and wheel accessible"))
                                            .color(theme::VERT),
                                    );
                                    if ui
                                        .small_button(t!("Retirer l'autorisation", "Remove permission"))
                                        .on_hover_text(t!(
                                            "Capto ne pourra plus lire le clavier ni la souris",
                                            "Capto will no longer be able to read the keyboard or mouse",
                                        ))
                                        .clicked()
                                    {
                                        retirer_autorisation = true;
                                    }
                                });
                            }
                        }
                        ui.horizontal(|ui| {
                            let en_test = self.test_effets.is_some();
                            if ui
                                .add_enabled(!en_test, egui::Button::new(t!("Tester les effets (8 s)", "Test effects (8 s)")))
                                .on_hover_text(t!(
                                    "Clique, tape, fais défiler : les effets s'affichent sans enregistrer",
                                    "Click, type, scroll: effects show without recording",
                                ))
                                .clicked()
                            {
                                tester_effets = true;
                            }
                            if cfg!(target_os = "linux") && ui.small_button(t!("Vérifier l'état", "Check status")).clicked() {
                                verifier_effets = true;
                            }
                        });
                        if let Some(m) = &self.message_effets {
                            ui.label(theme::discret(m.as_str()));
                        }
                        }
                        OngletReglages::Apparence => {
                            ui.label(RichText::new(t!("Langue", "Language")).strong());
                            for l in crate::langue::Langue::TOUTES {
                                ui.radio_value(&mut self.langue, l, l.nom());
                            }
                            ui.add_space(6.0);
                            ui.separator();
                            ui.label(RichText::new("Widget").strong());
                            ui.checkbox(
                                &mut self.widget_visible,
                                t!(
                                    "Afficher le widget en haut de l'écran",
                                    "Show the widget at the top of the screen",
                                ),
                            );
                            if !self.widget_visible {
                                ui.label(theme::discret(
                                    t!(
                                    "Caché : Capto reste dans l'icône de la barre du système \
                                     (en haut à droite sous Ubuntu, près de l'horloge sous \
                                     Windows), et Impr. écran marche toujours.",
                                    "Hidden: Capto stays in the system tray icon (top right \
                                     on Ubuntu, next to the clock on Windows), and Print \
                                     Screen still works.",
                                ),
                                ));
                            }
                            ui.add_space(6.0);
                            ui.separator();
                            ui.label(RichText::new(t!("Couleur d'accent", "Accent color")).strong());
                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                for a in theme::Accent::TOUS {
                                    let (rect, rep) =
                                        ui.allocate_exact_size(vec2(34.0, 34.0), Sense::click());
                                    let p = ui.painter();
                                    if self.accent == a {
                                        p.circle_stroke(
                                            rect.center(),
                                            15.5,
                                            Stroke::new(2.0_f32, theme::TEXTE),
                                        );
                                    }
                                    let rayon = if rep.hovered() { 12.5 } else { 11.5 };
                                    p.circle_filled(rect.center(), rayon, a.couleur());
                                    if rep.on_hover_text(a.nom()).clicked() {
                                        self.accent = a;
                                    }
                                }
                            });
                            ui.add_space(4.0);
                            ui.label(theme::discret(tf!(
                                "Choisie : {}. Le widget, les boutons et les sélections suivent.",
                                "Selected: {}. The widget, buttons and selections follow it.",
                                self.accent.nom()
                            )));
                        }
                        OngletReglages::Systeme => {
                            ui.label(RichText::new("Widget").strong());
                            ui.checkbox(
                                &mut self.widget_visible,
                                t!(
                                    "Afficher le widget en haut de l'écran",
                                    "Show the widget at the top of the screen",
                                ),
                            );
                            ui.add_space(4.0);
                            ui.label(RichText::new("Diagnostic").strong());
                            let ips = self.compteur_images.2;
                            let (texte, couleur) = if ips > 20 {
                                (
                                    tf!(
                                        "Redessins : {ips} par seconde — Capto tourne en boucle",
                                        "Redraws: {ips} per second — Capto is looping",
                                    ),
                                    Color32::from_rgb(230, 80, 70),
                                )
                            } else {
                                (
                                    tf!(
                                        "Redessins : {ips} par seconde — normal",
                                        "Redraws: {ips} per second — normal",
                                    ),
                                    theme::VERT,
                                )
                            };
                            ui.label(RichText::new(texte).color(couleur));
                            ui.label(theme::discret(
                                t!(
                                "Au repos (souris immobile), ce nombre doit rester bas. \
                                 Il ne se met à jour que si Capto se redessine.",
                                "At rest (mouse still), this number should stay low. \
                                 It only updates when Capto redraws.",
                            ),
                            ));
                            ui.add_space(6.0);
                            ui.separator();
                            ui.label(RichText::new(t!("Démarrage", "Startup")).strong());
                            let mut demarrage = self.demarrage;
                            if ui
                                .checkbox(&mut demarrage, tf!("Lancer {NOM} au démarrage de l'ordinateur", "Start {NOM} when the computer starts"))
                                .changed()
                            {
                                changer_demarrage = Some(demarrage);
                            }
                            if let Some(m) = &self.message_systeme {
                                ui.label(theme::discret(m.as_str()));
                            }
                            ui.checkbox(
                                &mut self.envoi_plantages,
                                t!(
                                    "Envoyer automatiquement les rapports de plantage",
                                    "Automatically send crash reports"
                                ),
                            )
                            .on_hover_text(t!(
                                "Le rapport contient la version de Capto, le système et le message d'erreur.",
                                "The report holds the Capto version, the system and the error message."
                            ));
                            ui.add_space(6.0);
                            ui.separator();
                            ui.label(RichText::new(t!("Raccourcis clavier", "Keyboard shortcuts")).strong());
                            let rc = &mut self.raccourcis;
                            egui::Grid::new("raccourcis").num_columns(2).show(ui, |ui| {
                                for (nom, valeur) in [
                                    (t!("Zone", "Area"), &mut rc.zone),
                                    (t!("Fenêtre", "Window"), &mut rc.fenetre),
                                    (t!("Vidéo (démarrer / arrêter)", "Video (start / stop)"), &mut rc.video),
                                ] {
                                    ui.label(nom);
                                    ui.horizontal(|ui| {
                                        egui::ComboBox::from_id_salt(("raccourci", nom))
                                            .width(130.0)
                                            .selected_text(reglages::nom_raccourci(valeur))
                                            .show_ui(ui, |ui| {
                                                for p in reglages::RACCOURCIS_PROPOSES {
                                                    ui.selectable_value(
                                                        valeur,
                                                        p.to_string(),
                                                        reglages::nom_raccourci(p),
                                                    );
                                                }
                                            });
                                        ui.add(
                                            egui::TextEdit::singleline(valeur)
                                                .desired_width(110.0)
                                                .hint_text("<Ctrl><Alt>k"),
                                        )
                                        .on_hover_text(
                                            t!(
                                            "Autre touche : <Ctrl>, <Shift>, <Alt>, <Super> puis la touche",
                                            "Other key: <Ctrl>, <Shift>, <Alt>, <Super> then the key",
                                        ),
                                        );
                                    });
                                    ui.end_row();
                                }
                            });
                            if ui.button(t!("Appliquer les raccourcis", "Apply shortcuts")).clicked() {
                                installer_raccourci = true;
                            }
                            ui.add_space(6.0);
                            ui.separator();
                            ui.label(RichText::new(t!("Dossier", "Folder")).strong());
                            ui.label(theme::discret(
                                sortie::dossier_captures().display().to_string(),
                            ));
                            if ui.button(t!("Ouvrir le dossier des captures", "Open screenshots folder")).clicked() {
                                sortie::ouvrir_dossier(&sortie::dossier_captures());
                            }
                            ui.add_space(6.0);
                            ui.separator();
                            if ui.button(t!("Revoir l'accueil", "Show the welcome tour again")).clicked() {
                                self.accueil = Some(0);
                            }
                            ui.add_space(6.0);
                            ui.label(theme::discret(
                                t!(
                                    "Fermer cette fenêtre garde Capto dans la barre du système.",
                                    "Closing this window keeps Capto in the system tray.",
                                ),
                            ));
                            if ui.button(tf!("Quitter {NOM}", "Quit {NOM}")).clicked() {
                                quitter = true;
                            }
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                if matches!(self.maj, super::EtatMaj::Verification(..)) {
                                    ui.spinner();
                                    ui.label(theme::discret(t!("Recherche d'une mise à jour…", "Checking for updates…")));
                                } else if !matches!(self.maj, super::EtatMaj::Installation { .. } | super::EtatMaj::Installee(_))
                                    && ui.button(t!("Vérifier les mises à jour", "Check for updates")).clicked()
                                {
                                    self.maj = super::EtatMaj::verifier(ctx, true);
                                }
                            });
                            ui.label(theme::discret(tf!(
                                "{NOM} {} · réglages gardés automatiquement",
                                "{NOM} {} · settings saved automatically",
                                env!("CARGO_PKG_VERSION")
                            )));
                        }
                    }
                });
            if !ouvert {
                self.reglages_ouverts = false;
            }
        }

        if installer_effets {
            self.message_effets = Some(match effets::installer_extension() {
                Ok(m) | Err(m) => m,
            });
            verifier_effets = true;
        }
        if retirer_autorisation {
            self.message_effets = Some(match effets::retirer_autorisation() {
                Ok(m) | Err(m) => m,
            });
            verifier_effets = true;
        }
        if autoriser_effets {
            self.message_effets = Some(match effets::autoriser_peripheriques() {
                Ok(m) | Err(m) => m,
            });
            verifier_effets = true;
        }
        if verifier_effets {
            self.etat_effets = Some(effets::etat());
        }
        if tester_effets && self.test_effets.is_none() {
            self.test_effets = Some((
                effets::Session::demarrer(self.options_effets),
                Instant::now(),
            ));
            self.message_effets = Some(
                t!(
                    "Essai en cours : clique, tape quelques lettres, fais défiler…",
                    "Testing: click, type a few letters, scroll…",
                )
                .to_string(),
            );
        }
        if quitter {
            ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Close);
        }
        if essayer_declencheur {
            if self.son {
                son::jouer_declencheur();
            }
            if self.flash {
                self.flash_debut = Some(Instant::now());
            }
            if !self.son && !self.flash {
                self.statut = t!(
                    "Son et flash sont tous les deux coupés.",
                    "Sound and flash are both off.",
                )
                .to_string();
            }
        }
        if let Some(actif) = changer_demarrage {
            self.changer_demarrage(actif);
        }
        if installer_raccourci {
            let m = match raccourci::installer(&self.raccourcis) {
                Ok(m) | Err(m) => m,
            };
            self.statut = m.clone();
            self.message_systeme = Some(m);
        }
        if let Some(micro) = lancer_test_son {
            let (tx, rx) = mpsc::channel();
            let ctx2 = ctx.clone();
            std::thread::spawn(move || {
                let r = if micro {
                    son::tester_micro()
                } else {
                    son::tester_declencheur()
                };
                let _ = tx.send(r);
                ctx2.request_repaint_of(egui::ViewportId::ROOT);
            });
            self.test_son = Some(rx);
            self.message_son = Some(if micro {
                t!("Parle maintenant (3 secondes)…", "Speak now (3 seconds)…").to_string()
            } else {
                t!("Lecture du clic-clac…", "Playing shutter sound…").to_string()
            });
        }
        if basculer_apercu_webcam {
            if self.apercu_webcam {
                self.apercu_webcam = false;
                if self.enregistrement.is_none() {
                    self.bulle = None;
                }
            } else {
                self.apercu_webcam = true;
                self.bulle = None;
                self.ouvrir_bulle(ctx);
            }
        }
    }
}
