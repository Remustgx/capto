//! Fenêtre Réglages (sortie de `dessiner_fenetre`, dans app.rs).

use super::*;

impl App {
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
            egui::Window::new("Réglages")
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
                            ui.label(RichText::new("Après une capture").strong());
                            ui.checkbox(&mut self.copie_auto, "Copier dans le presse-papier");
                            ui.checkbox(&mut self.sauvegarde_auto, "Enregistrer automatiquement");
                            ui.checkbox(&mut self.editeur_auto, "Ouvrir l'éditeur");
                            ui.add_space(6.0);
                            ui.label(RichText::new("Format des images").strong());
                            for f in sortie::FormatImage::TOUS {
                                ui.radio_value(&mut self.format_image, f, f.nom());
                            }
                            ui.add_space(6.0);
                            ui.label(RichText::new("Déclencheur").strong());
                            ui.checkbox(&mut self.son, "Son « clic-clac » d'appareil photo");
                            ui.checkbox(&mut self.flash, "Flash blanc à l'écran");
                            ui.horizontal(|ui| {
                                if ui.small_button("Essayer").clicked() {
                                    essayer_declencheur = true;
                                }
                                if ui
                                    .add_enabled(
                                        self.test_son.is_none(),
                                        egui::Button::new("Tester le son").small(),
                                    )
                                    .on_hover_text("Joue le clic-clac et dit quel lecteur a servi")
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
                            ui.label(RichText::new("Sur chaque nouvelle capture").strong());
                            ui.label(theme::discret(
                                "Posés comme des retouches : on peut les enlever dans l'éditeur.",
                            ));
                            let e = &mut self.effets_auto;
                            ui.checkbox(&mut e.ombre, "Ombre portée");
                            ui.checkbox(&mut e.coins, "Coins arrondis");
                            ui.checkbox(&mut e.bordure, "Bordure");
                            ui.checkbox(&mut e.dechire, "Papier déchiré");
                            ui.add_space(6.0);
                            ui.separator();
                            ui.label(RichText::new("Filigrane").strong());
                            let f = &mut self.filigrane;
                            ui.checkbox(&mut f.actif, "Signer chaque capture");
                            ui.checkbox(&mut f.videos, "Signer aussi les vidéos");
                            ui.add_enabled_ui(f.actif || f.videos, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label("Texte");
                                    ui.add(
                                        egui::TextEdit::singleline(&mut f.texte)
                                            .desired_width(200.0)
                                            .hint_text("© Mon nom"),
                                    );
                                });
                                egui::Grid::new("filigrane").num_columns(2).show(ui, |ui| {
                                    ui.label("Coin");
                                    egui::ComboBox::from_id_salt("filigrane-coin")
                                        .width(150.0)
                                        .selected_text(f.coin.nom())
                                        .show_ui(ui, |ui| {
                                            for c in reglages::Coin::TOUS {
                                                ui.selectable_value(&mut f.coin, c, c.nom());
                                            }
                                        });
                                    ui.end_row();
                                    ui.label("Taille");
                                    egui::ComboBox::from_id_salt("filigrane-taille")
                                        .width(150.0)
                                        .selected_text(f.taille.nom())
                                        .show_ui(ui, |ui| {
                                            for t in reglages::TailleFiligrane::TOUTES {
                                                ui.selectable_value(&mut f.taille, t, t.nom());
                                            }
                                        });
                                    ui.end_row();
                                    ui.label("Couleur");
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
                        ui.label(RichText::new("Vidéo").strong());
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut self.micro, "Enregistrer le son du micro");
                            let texte = if self.test_son.is_some() {
                                "Test en cours…"
                            } else {
                                "Tester le micro (3 s)"
                            };
                            if ui
                                .add_enabled(self.test_son.is_none(), egui::Button::new(texte).small())
                                .on_hover_text("Parle 3 secondes : Capto mesure le niveau puis te fait réécouter")
                                .clicked()
                            {
                                lancer_test_son = Some(true);
                            }
                        });
                        if let Some(m) = &self.message_son {
                            ui.label(theme::discret(m.as_str()));
                        }
                        if cfg!(target_os = "linux") {
                            ui.add_space(4.0);
                            ui.label(RichText::new("Webcam").strong());
                            let w = &mut self.webcam;
                            ui.checkbox(&mut w.actif, "Bulle webcam pendant l'enregistrement");
                            ui.add_enabled_ui(w.actif || self.apercu_webcam, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label("Caméra");
                                    let appareils = webcam::appareils();
                                    egui::ComboBox::from_id_salt("webcam-appareil")
                                        .width(130.0)
                                        .selected_text(w.appareil.as_str())
                                        .show_ui(ui, |ui| {
                                            if appareils.is_empty() {
                                                ui.label("Aucune caméra trouvée");
                                            }
                                            for a in appareils {
                                                let nom = a.clone();
                                                ui.selectable_value(&mut w.appareil, a, nom);
                                            }
                                        });
                                    ui.checkbox(&mut w.miroir, "Miroir");
                                });
                                ui.horizontal(|ui| {
                                    ui.label("Taille");
                                    ui.add(egui::Slider::new(&mut w.taille, 140..=400).suffix(" px"));
                                });
                            });
                            let libelle = if self.apercu_webcam {
                                "Fermer l'aperçu"
                            } else {
                                "Aperçu de la webcam"
                            };
                            if ui.small_button(libelle).clicked() {
                                basculer_apercu_webcam = true;
                            }
                            ui.label(theme::discret(
                                "La bulle se déplace à la souris ; elle apparaît dans la vidéo.",
                            ));
                        }
                        ui.horizontal(|ui| {
                            ui.label("Qualité");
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
                            ui.label("Images/s");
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
                        ui.label(theme::discret(format!(
                            "Vidéos dans {}",
                            video::dossier_videos().display()
                        )));
                        if cfg!(target_os = "linux")
                            && ui
                                .small_button("Oublier l'écran mémorisé")
                                .on_hover_text(
                                    "GNOME redemandera quel écran partager au prochain enregistrement",
                                )
                                .clicked()
                        {
                            self.statut = if video::oublier_ecran() {
                                "Écran oublié : GNOME redemandera au prochain enregistrement.".to_string()
                            } else {
                                "Aucun écran mémorisé.".to_string()
                            };
                        }
                        ui.add_space(6.0);
                        ui.label(RichText::new("Effets pendant l'enregistrement").strong());
                        let o = &mut self.options_effets;
                        ui.checkbox(&mut o.clics, "Animer les clics (gauche, droit, milieu)");
                        ui.checkbox(&mut o.halo, "Halo autour du curseur");
                        ui.checkbox(&mut o.touches, "Touches du clavier (en bas au centre)");
                        if o.touches {
                            ui.indent("texte-tape", |ui| {
                                ui.checkbox(&mut o.texte_tape, "Montrer aussi le texte tapé")
                                    .on_hover_text(
                                        "Désactivé : seuls les raccourcis (Ctrl+C…) et les touches \
                                         spéciales s'affichent, jamais un mot de passe.",
                                    );
                                if o.texte_tape {
                                    ui.label(
                                        RichText::new(
                                            "⚠ Tout ce que tu tapes, mots de passe compris, \
                                             serait visible dans la vidéo.",
                                        )
                                            .color(theme::accent_clair()),
                                    );
                                }
                            });
                        }
                        ui.checkbox(&mut o.roulette, "Roulette de la souris");
                        ui.checkbox(&mut o.comete, "Traînée de comète derrière le curseur");
                        ui.checkbox(&mut o.projecteur, "Projecteur (assombrit tout sauf le curseur)");
                        ui.checkbox(&mut o.compte_a_rebours, "Compte à rebours 3-2-1 avant de filmer");
                        ui.horizontal(|ui| {
                            ui.label("Couleur");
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
                            ui.label("Taille");
                            for t in effets::TailleEffets::TOUTES {
                                ui.selectable_value(&mut o.taille, t, t.nom());
                            }
                        });
                        let besoin_peripheriques = o.touches || o.roulette;
                        if let Some(etat) = self.etat_effets {
                            let vert = theme::VERT;
                            let orange = theme::accent_clair();
                            match etat.extension {
                                effets::EtatExtension::Prete => {
                                    ui.label(RichText::new("✔ Extension GNOME active").color(vert));
                                }
                                effets::EtatExtension::AReconnecter => {
                                    ui.label(
                                        RichText::new(
                                            "Extension installée : déconnecte-toi puis reconnecte-toi une fois.",
                                        )
                                        .color(orange),
                                    );
                                }
                                effets::EtatExtension::AMettreAJour => {
                                    ui.label(
                                        RichText::new(
                                            "Nouveaux effets (comète, projecteur, couleur, taille) : \
                                             déconnecte-toi puis reconnecte-toi une fois pour les charger.",
                                        )
                                        .color(orange),
                                    );
                                }
                                effets::EtatExtension::Absente => {
                                    ui.label(theme::discret(
                                        "Les animations passent par une petite extension GNOME.",
                                    ));
                                    if ui.button("Installer les effets").clicked() {
                                        installer_effets = true;
                                    }
                                }
                                effets::EtatExtension::Indisponible => {
                                    ui.label(theme::discret("Effets disponibles seulement sous GNOME."));
                                }
                            }
                            if besoin_peripheriques && !etat.peripheriques {
                                ui.label(
                                    RichText::new("Clavier et roulette : autorisation nécessaire.")
                                        .color(orange),
                                );
                                ui.label(theme::discret(
                                    "Capto doit pouvoir lire clavier et souris. Attention : \
                                     l'autorisation est permanente et vaut pour tout ton \
                                     compte, donc n'importe quel programme lancé par toi \
                                     pourra lire tes frappes, mots de passe compris. \
                                     « Retirer l'autorisation » l'annule.",
                                ));
                                if ui
                                    .button("Autoriser (mot de passe, sans déconnexion)")
                                    .clicked()
                                {
                                    autoriser_effets = true;
                                }
                            }
                        }
                        if let Some(etat) = self.etat_effets {
                            if etat.peripheriques {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("✔ Clavier et roulette accessibles")
                                            .color(theme::VERT),
                                    );
                                    if ui
                                        .small_button("Retirer l'autorisation")
                                        .on_hover_text("Capto ne pourra plus lire le clavier ni la souris")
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
                                .add_enabled(!en_test, egui::Button::new("Tester les effets (8 s)"))
                                .on_hover_text("Clique, tape, fais défiler : les effets s'affichent sans enregistrer")
                                .clicked()
                            {
                                tester_effets = true;
                            }
                            if ui.small_button("Vérifier l'état").clicked() {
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
                                "Afficher le widget en haut de l'écran",
                            );
                            if !self.widget_visible {
                                ui.label(theme::discret(
                                    "Caché : Capto reste actif. Utilise Impr. écran, tes \
                                     raccourcis ou le menu des applications pour l'ouvrir. \
                                     Pendant une vidéo, la barre Arrêter s'affiche quand même.",
                                ));
                            }
                            ui.add_space(6.0);
                            ui.separator();
                            ui.label(RichText::new("Couleur d'accent").strong());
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
                            ui.label(theme::discret(format!(
                                "Choisie : {}. Le widget, les boutons et les sélections suivent.",
                                self.accent.nom()
                            )));
                        }
                        OngletReglages::Systeme => {
                            ui.label(RichText::new("Widget").strong());
                            ui.checkbox(
                                &mut self.widget_visible,
                                "Afficher le widget en haut de l'écran",
                            );
                            ui.add_space(4.0);
                            ui.label(RichText::new("Diagnostic").strong());
                            let ips = self.compteur_images.2;
                            let (texte, couleur) = if ips > 20 {
                                (
                                    format!("Redessins : {ips} par seconde — Capto tourne en boucle"),
                                    Color32::from_rgb(230, 80, 70),
                                )
                            } else {
                                (
                                    format!("Redessins : {ips} par seconde — normal"),
                                    theme::VERT,
                                )
                            };
                            ui.label(RichText::new(texte).color(couleur));
                            ui.label(theme::discret(
                                "Au repos (souris immobile), ce nombre doit rester bas. \
                                 Il ne se met à jour que si Capto se redessine.",
                            ));
                            ui.add_space(6.0);
                            ui.separator();
                            ui.label(RichText::new("Démarrage").strong());
                            let mut demarrage = self.demarrage;
                            if ui
                                .checkbox(&mut demarrage, format!("Lancer {NOM} avec Ubuntu (en widget)"))
                                .changed()
                            {
                                changer_demarrage = Some(demarrage);
                            }
                            if let Some(m) = &self.message_systeme {
                                ui.label(theme::discret(m.as_str()));
                            }
                            ui.add_space(6.0);
                            ui.separator();
                            ui.label(RichText::new("Raccourcis clavier").strong());
                            let rc = &mut self.raccourcis;
                            egui::Grid::new("raccourcis").num_columns(2).show(ui, |ui| {
                                for (nom, valeur) in [
                                    ("Zone", &mut rc.zone),
                                    ("Écran entier", &mut rc.ecran),
                                    ("Fenêtre", &mut rc.fenetre),
                                    ("Vidéo (démarrer / arrêter)", &mut rc.video),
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
                                            "Autre touche, au format GNOME : <Ctrl>, <Shift>, <Alt>, <Super> puis la touche",
                                        );
                                    });
                                    ui.end_row();
                                }
                            });
                            if ui.button("Appliquer les raccourcis").clicked() {
                                installer_raccourci = true;
                            }
                            ui.add_space(6.0);
                            ui.separator();
                            ui.label(RichText::new("Dossier").strong());
                            ui.label(theme::discret(
                                sortie::dossier_captures().display().to_string(),
                            ));
                            if ui.button("Ouvrir le dossier des captures").clicked() {
                                sortie::ouvrir_dossier(&sortie::dossier_captures());
                            }
                            ui.add_space(6.0);
                            ui.separator();
                            ui.label(theme::discret(
                                "Fermer cette fenêtre garde le widget en haut de l'écran.",
                            ));
                            if ui.button(format!("Quitter {NOM}")).clicked() {
                                quitter = true;
                            }
                            ui.add_space(6.0);
                            ui.label(theme::discret(format!(
                                "{NOM} {} · réglages gardés automatiquement",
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
            self.message_effets =
                Some("Essai en cours : clique, tape quelques lettres, fais défiler…".to_string());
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
                self.statut = "Son et flash sont tous les deux coupés.".to_string();
            }
        }
        if let Some(actif) = changer_demarrage {
            match bureau::definir_demarrage(actif) {
                Ok(()) => {
                    self.demarrage = actif;
                    self.message_systeme = Some(if actif {
                        format!("{NOM} se lancera à la prochaine ouverture de session.")
                    } else {
                        format!("{NOM} ne se lancera plus tout seul.")
                    });
                }
                Err(e) => self.message_systeme = Some(e),
            }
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
                "Parle maintenant (3 secondes)…".to_string()
            } else {
                "Lecture du clic-clac…".to_string()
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
