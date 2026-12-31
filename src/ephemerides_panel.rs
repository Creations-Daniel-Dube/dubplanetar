// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-31        *
// ***************************************************
//! Panneau menu « Éphémérides » : tables 365 jours + popup événement.

use std::sync::Arc;

use chrono::{DateTime, Datelike, Local};

use crate::animation;
use crate::bodies::Body;
use crate::comet_catalog::CometStore;
use crate::ephemerides_event_window::{EphemeridesEventWindow, SelectedEvent};
use crate::ephemeris_capture_window::{
    self, launch_from_event, launch_from_lunar_star, launch_jupiter, CaptureLaunch,
};
use crate::ephemerides_gen::{
    self, CONJ_SEP_STORE_MAX_DEG, ConjunctionEvent, GenStatus, GenStore, LunarStarOccultationEvent,
    OccultationEvent,
};
use crate::geolocation::{GeoStatus, GeoStore, ObserverSite};
use crate::panel::Panel;
use crate::state::{self, LabeledStar, Observation, StepUnit};

const TITLE: egui::Color32 = egui::Color32::from_rgb(40, 220, 80);
const LABEL: egui::Color32 = egui::Color32::from_rgb(220, 228, 236);
const DIM: egui::Color32 = egui::Color32::from_rgb(150, 160, 175);
const WARN: egui::Color32 = egui::Color32::from_rgb(220, 180, 60);
const LINK: egui::Color32 = egui::Color32::from_rgb(120, 200, 255);
const CELL_BORDER: egui::Color32 = egui::Color32::from_rgb(40, 110, 255);

type CivilDay = (i32, u32, u32);

pub struct EphemeridesPanel {
    geo: GeoStore,
    tables_store: GenStore,
    comet_store: CometStore,
    started_gen: bool,
    event_window: EphemeridesEventWindow,
    last_geo: Option<ObserverSite>,
    /// Jour civil pour lequel les tables ont été calculées (gelé aussi après une popup événement).
    clock_day: Option<CivilDay>,
    /// Instant réellement utilisé comme début de la fenêtre de 365 jours (figé jusqu'au prochain calcul).
    tables_from: Option<DateTime<Local>>,
    /// Seuil max de séparation pour conjonctions Lune–planète (°).
    moon_conj_max_deg: f64,
    /// Seuil max de séparation pour conjonctions planète–planète (°).
    planet_conj_max_deg: f64,
}

impl EphemeridesPanel {
    pub fn new(comet_store: CometStore, geo: GeoStore) -> Self {
        Self {
            geo,
            tables_store: ephemerides_gen::new_store(),
            event_window: EphemeridesEventWindow::new(Arc::clone(&comet_store)),
            comet_store,
            started_gen: false,
            last_geo: None,
            clock_day: None,
            tables_from: None,
            moon_conj_max_deg: 5.0,
            planet_conj_max_deg: 5.0,
        }
    }

    fn sync_generation(&mut self, ctx: &egui::Context, when: DateTime<Local>) {
        let day = civil_day(when);
        let geo = self.geo.lock().ok().map(|g| g.clone());
        match geo {
            Some(GeoStatus::Loading) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(200));
            }
            Some(GeoStatus::Ready(site)) => {
                let geo_changed = self.last_geo.as_ref().is_none_or(|prev| {
                    (prev.lat_deg - site.lat_deg).abs() > 1e-4
                        || (prev.lon_deg - site.lon_deg).abs() > 1e-4
                });
                let date_changed = self.clock_day != Some(day);
                // Recalcul : 1er accès, changement de date, ou position observateur modifiée.
                // Pas de recalcul si l'heure/minute seule change, ni pendant la popup
                // événement (elle déplace l'horloge vers l'événement).
                let need_gen = !self.started_gen
                    || geo_changed
                    || (date_changed && !self.event_window.is_open());
                if need_gen {
                    self.last_geo = Some(site.clone());
                    self.started_gen = true;
                    self.clock_day = Some(day);
                    self.tables_from = Some(when);
                    self.tables_store = ephemerides_gen::new_store();
                    ephemerides_gen::start_generation(
                        Arc::clone(&self.tables_store),
                        site,
                        Arc::clone(&self.comet_store),
                        when,
                    );
                }
            }
            Some(GeoStatus::Failed(_)) | None => {}
        }

        if let Ok(guard) = self.tables_store.lock() {
            if matches!(*guard, GenStatus::Loading(_)) {
                ctx.request_repaint_after(std::time::Duration::from_millis(250));
            }
        }
    }
}

fn civil_day(when: DateTime<Local>) -> CivilDay {
    (when.year(), when.month(), when.day())
}

impl Panel for EphemeridesPanel {
    fn id(&self) -> &'static str {
        "ephemerides"
    }

    fn label(&self) -> &'static str {
        "Éphémérides"
    }

    fn ui(&mut self, ui: &mut egui::Ui, observation: &mut Observation) {
        self.sync_generation(ui.ctx(), observation.when);

        ui.horizontal(|ui| {
            ui.heading(egui::RichText::new("Éphémérides").color(TITLE));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                animation::date_controls(ui, observation);
            });
        });
        let window_hint = match self.tables_from {
            Some(from) => format!(
                "365 jours depuis l'horloge ({}) · visibles depuis vos coordonnées · clic sur une date pour animer",
                state::format_local(from)
            ),
            None => "365 jours depuis l'horloge commune · visibles depuis vos coordonnées · clic sur une date pour animer"
                .to_string(),
        };
        ui.label(egui::RichText::new(window_hint).color(DIM).size(13.0));
        ui.label(
            egui::RichText::new("Clic droit sur une date : Enr.Vidéo/Photo.")
                .color(DIM)
                .size(13.0),
        );
        ui.add_space(8.0);

        show_geo(ui, &self.geo);
        ui.add_space(18.0);
        ui.separator();
        ui.add_space(12.0);

        let tables_status = self.tables_store.lock().ok().map(|g| g.clone());
        let mut open_event: Option<SelectedEvent> = None;

        match tables_status {
            Some(GenStatus::WaitingCoords) => {
                ui.label(
                    egui::RichText::new("En attente des coordonnées…")
                        .color(WARN)
                        .size(14.0),
                );
            }
            Some(GenStatus::Loading(step)) => {
                ui.label(
                    egui::RichText::new(format!("Calcul en cours : {step}"))
                        .color(WARN)
                        .size(14.0),
                );
                ui.label(
                    egui::RichText::new(
                        "Les autres fenêtres restent utilisables (calcul en arrière-plan).",
                    )
                    .color(DIM)
                    .size(12.0),
                );
            }
            Some(GenStatus::Failed(err)) => {
                ui.label(
                    egui::RichText::new(format!("Échec du calcul : {err}"))
                        .color(egui::Color32::from_rgb(220, 80, 80))
                        .size(14.0),
                );
            }
            Some(GenStatus::Ready(tables)) => {
                let full_h = ui.available_height();
                let full_w = ui.available_width();
                let gap = 12.0;
                let row_h = ((full_h - 2.0 * gap) / 3.0).max(80.0);
                let half_w = ((full_w - gap) / 2.0).max(1.0);
                let third_w = ((full_w - 2.0 * gap) / 3.0).max(1.0);

                // Rangée 1 : éclipses lunaires | éclipses solaires
                ui.horizontal(|ui| {
                    ui.set_min_height(row_h);
                    eph_table_cell(ui, half_w, row_h, "Éclipses lunaires", "eph-lunar", |ui, scroll| {
                        scroll.show(ui, |ui| {
                            if tables.lunar.is_empty() {
                                empty_row(
                                    ui,
                                    "Aucune éclipse lunaire visible depuis votre site.",
                                );
                            } else {
                                egui::Grid::new("lunar-eclipses")
                                    .striped(true)
                                    .num_columns(5)
                                    .spacing([12.0, 6.0])
                                    .show(ui, |ui| {
                                        header_cell(ui, "Date / heure max");
                                        header_cell(ui, "Type");
                                        header_cell(ui, "Magnitude");
                                        header_cell(ui, "Pénombre");
                                        header_cell(ui, "Infos");
                                        ui.end_row();
                                        for ev in &tables.lunar {
                                            if event_date(
                                                ui,
                                                &state::format_local(ev.max_local),
                                                launch_from_event(&SelectedEvent::Lunar(ev.clone())),
                                            ) {
                                                open_event =
                                                    Some(SelectedEvent::Lunar(ev.clone()));
                                            }
                                            ui.label(
                                                egui::RichText::new(ev.kind).color(LABEL),
                                            );
                                            ui.label(
                                                egui::RichText::new(format!(
                                                    "{:.2}",
                                                    ev.magnitude
                                                ))
                                                .color(LABEL),
                                            );
                                            ui.label(
                                                egui::RichText::new(format!(
                                                    "{:.2}",
                                                    ev.penumbral_mag
                                                ))
                                                .color(LABEL),
                                            );
                                            ui.label(
                                                egui::RichText::new(&ev.notes)
                                                    .color(DIM)
                                                    .size(12.0),
                                            );
                                            ui.end_row();
                                        }
                                    });
                            }
                        });
                    });
                    ui.add_space(gap);
                    eph_table_cell(ui, half_w, row_h, "Éclipses solaires", "eph-solar", |ui, scroll| {
                        scroll.show(ui, |ui| {
                            if tables.solar.is_empty() {
                                empty_row(
                                    ui,
                                    "Aucune éclipse solaire visible (Soleil couvert) depuis votre site.",
                                );
                            } else {
                                egui::Grid::new("solar-eclipses")
                                    .striped(true)
                                    .num_columns(5)
                                    .spacing([12.0, 6.0])
                                    .show(ui, |ui| {
                                        header_cell(ui, "Date / heure max");
                                        header_cell(ui, "Type");
                                        header_cell(ui, "% Soleil");
                                        header_cell(ui, "Alt. Soleil");
                                        header_cell(ui, "Infos");
                                        ui.end_row();
                                        for ev in &tables.solar {
                                            if event_date(
                                                ui,
                                                &state::format_local(ev.max_local),
                                                launch_from_event(&SelectedEvent::Solar(ev.clone())),
                                            ) {
                                                open_event =
                                                    Some(SelectedEvent::Solar(ev.clone()));
                                            }
                                            ui.label(
                                                egui::RichText::new(ev.kind).color(LABEL),
                                            );
                                            ui.label(
                                                egui::RichText::new(format!(
                                                    "{:.0} %",
                                                    ev.obscuration_pct
                                                ))
                                                .color(LABEL),
                                            );
                                            ui.label(
                                                egui::RichText::new(format!(
                                                    "{:.0}°",
                                                    ev.sun_alt_deg
                                                ))
                                                .color(LABEL),
                                            );
                                            ui.label(
                                                egui::RichText::new(&ev.notes)
                                                    .color(DIM)
                                                    .size(12.0),
                                            );
                                            ui.end_row();
                                        }
                                    });
                            }
                        });
                    });
                });

                ui.add_space(gap);

                // Rangée 2 : conjonctions planète–planète | occultations | comètes
                ui.horizontal(|ui| {
                    ui.set_min_height(row_h);
                    eph_table_cell(
                        ui,
                        third_w,
                        row_h,
                        "Conjonctions Planète – Planète",
                        "eph-planet-conj",
                        |ui, scroll| {
                            sep_threshold_row(
                                ui,
                                "planete-planete",
                                &mut self.planet_conj_max_deg,
                            );
                            scroll.show(ui, |ui| {
                                show_conjunction_table(
                                    ui,
                                    "planet-planet-conj",
                                    &tables.planet_conjunctions,
                                    self.planet_conj_max_deg,
                                    "Aucune conjonction planète–planète (objets au-dessus de l'horizon) pour ce seuil.",
                                    &mut open_event,
                                );
                            });
                        },
                    );
                    ui.add_space(gap);
                    eph_table_cell(
                        ui,
                        third_w,
                        row_h,
                        "Occultations (Lune–Planète / Planète–Planète)",
                        "eph-occultations",
                        |ui, scroll| {
                            scroll.show(ui, |ui| {
                                show_occultation_table(
                                    ui,
                                    &tables.occultations,
                                    &mut open_event,
                                );
                            });
                        },
                    );
                    ui.add_space(gap);
                    eph_table_cell(
                        ui,
                        third_w,
                        row_h,
                        "Comètes proches du périhélie (mag ≤ 5)",
                        "eph-comets",
                        |ui, scroll| {
                            scroll.show(ui, |ui| {
                                if tables.comets.is_empty() {
                                    empty_row(
                                        ui,
                                        "Aucune comète avec mag. prévue ≤ 5 au périhélie sur 365 jours.",
                                    );
                                } else {
                                    egui::Grid::new("bright-comets")
                                        .striped(true)
                                        .num_columns(4)
                                        .spacing([12.0, 6.0])
                                        .show(ui, |ui| {
                                            header_cell(ui, "Périhélie");
                                            header_cell(ui, "Nom");
                                            header_cell(ui, "Mag. max");
                                            header_cell(ui, "Ciel");
                                            ui.end_row();
                                            for ev in &tables.comets {
                                                if event_date(
                                                    ui,
                                                    &state::format_local(ev.perihelion_local),
                                                    launch_from_event(&SelectedEvent::Comet(
                                                        ev.clone(),
                                                    )),
                                                ) {
                                                    open_event =
                                                        Some(SelectedEvent::Comet(ev.clone()));
                                                }
                                                ui.label(
                                                    egui::RichText::new(ev.comet.label())
                                                        .color(LABEL),
                                                );
                                                ui.label(
                                                    egui::RichText::new(format!(
                                                        "{:.1}",
                                                        ev.max_mag
                                                    ))
                                                    .color(LABEL),
                                                );
                                                ui.label(
                                                    egui::RichText::new(ev.sky).color(LABEL),
                                                );
                                                ui.end_row();
                                            }
                                        });
                                }
                            });
                        },
                    );
                });

                ui.add_space(gap);

                // Rangée 3 : conjonctions Lune–planète | occultations Lune–étoiles | ombres Jupiter
                ui.horizontal(|ui| {
                    ui.set_min_height(row_h);
                    eph_table_cell(
                        ui,
                        third_w,
                        row_h,
                        "Conjonctions Lune – Planète",
                        "eph-moon-conj",
                        |ui, scroll| {
                            sep_threshold_row(
                                ui,
                                "lune-planete",
                                &mut self.moon_conj_max_deg,
                            );
                            scroll.show(ui, |ui| {
                                show_conjunction_table(
                                    ui,
                                    "moon-planet-conj",
                                    &tables.moon_conjunctions,
                                    self.moon_conj_max_deg,
                                    "Aucune conjonction Lune–planète (objets au-dessus de l'horizon) pour ce seuil.",
                                    &mut open_event,
                                );
                            });
                        },
                    );
                    ui.add_space(gap);
                    eph_table_cell(
                        ui,
                        third_w,
                        row_h,
                        "Occultations Lune – Étoiles (mag ≤ 4)",
                        "eph-lunar-star",
                        |ui, scroll| {
                            scroll.show(ui, |ui| {
                                show_lunar_star_occultation_table(
                                    ui,
                                    &tables.lunar_star_occultations,
                                    observation,
                                );
                            });
                        },
                    );
                    ui.add_space(gap);
                    eph_table_cell(
                        ui,
                        third_w,
                        row_h,
                        "Ombres de satellites sur Jupiter",
                        "eph-jupiter-shadows",
                        |ui, scroll| {
                            scroll.show(ui, |ui| {
                                if tables.jupiter.is_empty() {
                                    empty_row(
                                        ui,
                                        "Aucun passage d'ombre détecté sur 365 jours.",
                                    );
                                } else {
                                    egui::Grid::new("jupiter-shadows")
                                        .striped(true)
                                        .num_columns(3)
                                        .spacing([12.0, 6.0])
                                        .show(ui, |ui| {
                                            header_cell(ui, "Début");
                                            header_cell(ui, "Fin");
                                            header_cell(ui, "Satellite");
                                            ui.end_row();
                                            for ev in &tables.jupiter {
                                                if event_date(
                                                    ui,
                                                    &state::format_local(ev.start_local),
                                                    launch_jupiter(ev.moon_name, ev.start_local),
                                                ) {
                                                    open_event = Some(SelectedEvent::Jupiter(
                                                        ev.clone(),
                                                    ));
                                                }
                                                if event_date(
                                                    ui,
                                                    &state::format_local(ev.end_local),
                                                    launch_jupiter(ev.moon_name, ev.end_local),
                                                ) {
                                                    open_event = Some(SelectedEvent::Jupiter(
                                                        ev.clone(),
                                                    ));
                                                }
                                                ui.label(
                                                    egui::RichText::new(ev.moon_name)
                                                        .color(LABEL),
                                                );
                                                ui.end_row();
                                            }
                                        });
                                }
                            });
                        },
                    );
                });
            }
            None => {
                ui.label(egui::RichText::new("État indisponible.").color(DIM));
            }
        }

        let event_was_open = self.event_window.is_open();
        if let Some(event) = open_event {
            self.event_window.open(observation, event);
        }
        let site = self.last_geo.clone();
        self.event_window.ui(ui.ctx(), observation, site.as_ref());
        // Après fermeture d'un événement : figer le jour d'horloge sans recalculer les tables.
        if event_was_open && !self.event_window.is_open() {
            self.clock_day = Some(civil_day(observation.when));
        }
    }
}

fn show_geo(ui: &mut egui::Ui, geo: &GeoStore) {
    let status = geo.lock().ok().map(|g| g.clone());
    match status {
        Some(GeoStatus::Loading) => {
            ui.label(
                egui::RichText::new("Coordonnées : recherche IP en cours…")
                    .color(WARN)
                    .size(14.0),
            );
        }
        Some(GeoStatus::Ready(site)) => {
            let place = if site.city.is_empty() {
                site.country.clone()
            } else if site.country.is_empty() {
                site.city.clone()
            } else {
                format!("{}, {}", site.city, site.country)
            };
            ui.label(
                egui::RichText::new(format!(
                    "Observateur : {place}  ·  lat {:+.4}°  ·  lon {:+.4}°  ·  source {}",
                    site.lat_deg, site.lon_deg, site.source
                ))
                .color(LABEL)
                .size(14.0),
            );
        }
        Some(GeoStatus::Failed(err)) => {
            ui.label(
                egui::RichText::new(format!(
                    "Coordonnées introuvables ({err}). Les tables resteront vides."
                ))
                .color(egui::Color32::from_rgb(220, 80, 80))
                .size(14.0),
            );
        }
        None => {}
    }
}

/// Remplit la hauteur restante de la case avec un ScrollArea vertical indépendant.
struct EphScroll<'a> {
    id_salt: &'a str,
}

impl EphScroll<'_> {
    fn show(self, ui: &mut egui::Ui, body: impl FnOnce(&mut egui::Ui)) {
        let body_h = ui.available_height().max(24.0);
        egui::ScrollArea::vertical()
            .id_salt(self.id_salt)
            .max_height(body_h)
            .min_scrolled_height(body_h)
            .auto_shrink([false, false])
            .show(ui, body);
    }
}

/// Case de grille : cadre bleu, titre hors scroll ; le contenu appelle `scroll.show` après tout en-tête fixe.
fn eph_table_cell(
    ui: &mut egui::Ui,
    width: f32,
    height: f32,
    title: &str,
    id_salt: &str,
    content: impl FnOnce(&mut egui::Ui, EphScroll<'_>),
) {
    ui.allocate_ui_with_layout(
        egui::vec2(width, height),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            egui::Frame::NONE
                .stroke(egui::Stroke::new(1.0, CELL_BORDER))
                .inner_margin(egui::Margin::same(8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.set_min_height(ui.available_height());
                    ui.set_max_height(ui.available_height());
                    section_title(ui, title);
                    content(ui, EphScroll { id_salt });
                });
        },
    );
}

fn section_title(ui: &mut egui::Ui, text: &str) {
    ui.label(egui::RichText::new(text).color(TITLE).size(17.0).strong());
    ui.add_space(4.0);
}

fn header_cell(ui: &mut egui::Ui, text: &str) {
    ui.label(egui::RichText::new(text).color(DIM).size(12.0).strong());
}

fn empty_row(ui: &mut egui::Ui, text: &str) {
    ui.label(egui::RichText::new(text).color(DIM).size(13.0));
}

fn date_cell(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.add(
        egui::Label::new(egui::RichText::new(text).color(LINK).size(13.0).underline())
            .sense(egui::Sense::click()),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn event_date(ui: &mut egui::Ui, text: &str, launch: CaptureLaunch) -> bool {
    let response = date_cell(ui, text);
    let clicked = response.clicked();
    response.context_menu(|ui| {
        if ui.button("Enr.Vidéo/Photo").clicked() {
            ephemeris_capture_window::request_launch(launch);
            ui.close();
        }
    });
    clicked
}

fn sep_threshold_row(ui: &mut egui::Ui, id_salt: &str, max_deg: &mut f64) {
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("Séparation max :")
                .color(DIM)
                .size(13.0),
        );
        for preset in [1.0_f64, 5.0, 10.0] {
            let selected = (*max_deg - preset).abs() < 1e-6;
            if ui
                .selectable_label(selected, format!("{preset:.0}°"))
                .clicked()
            {
                *max_deg = preset;
            }
        }
        ui.add_space(8.0);
        ui.label(egui::RichText::new("ou").color(DIM).size(12.0));
        ui.push_id(id_salt, |ui| {
            ui.add(
                egui::DragValue::new(max_deg)
                    .speed(0.1)
                    .range(0.5..=CONJ_SEP_STORE_MAX_DEG)
                    .suffix(" °")
                    .fixed_decimals(1),
            );
        });
    });
    ui.add_space(6.0);
}

fn show_conjunction_table(
    ui: &mut egui::Ui,
    grid_id: &str,
    events: &[ConjunctionEvent],
    max_sep_deg: f64,
    empty_msg: &str,
    open_event: &mut Option<SelectedEvent>,
) {
    let filtered: Vec<&ConjunctionEvent> = events
        .iter()
        .filter(|ev| ev.sep_deg <= max_sep_deg + 1e-9)
        .collect();
    if filtered.is_empty() {
        empty_row(ui, empty_msg);
        return;
    }
    egui::Grid::new(grid_id)
        .striped(true)
        .num_columns(5)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            header_cell(ui, "Date / heure");
            header_cell(ui, "Objets");
            header_cell(ui, "Séparation");
            header_cell(ui, "Alt. A");
            header_cell(ui, "Alt. B");
            ui.end_row();
            for ev in filtered {
                if event_date(
                    ui,
                    &state::format_local(ev.max_local),
                    launch_from_event(&SelectedEvent::Conjunction(ev.clone())),
                ) {
                    *open_event = Some(SelectedEvent::Conjunction(ev.clone()));
                }
                ui.label(
                    egui::RichText::new(format!(
                        "{} – {}",
                        body_name(ev.body_a),
                        body_name(ev.body_b)
                    ))
                    .color(LABEL),
                );
                ui.label(egui::RichText::new(format_sep_deg(ev.sep_deg)).color(LABEL));
                ui.label(egui::RichText::new(format!("{:.0}°", ev.alt_a_deg)).color(LABEL));
                ui.label(egui::RichText::new(format!("{:.0}°", ev.alt_b_deg)).color(LABEL));
                ui.end_row();
            }
        });
}

fn show_occultation_table(
    ui: &mut egui::Ui,
    events: &[OccultationEvent],
    open_event: &mut Option<SelectedEvent>,
) {
    if events.is_empty() {
        empty_row(
            ui,
            "Aucune occultation visible (objets au-dessus de l'horizon) sur 365 jours.",
        );
        return;
    }
    egui::Grid::new("occultations")
        .striped(true)
        .num_columns(5)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            header_cell(ui, "Date / heure");
            header_cell(ui, "Type");
            header_cell(ui, "Objets");
            header_cell(ui, "Séparation");
            header_cell(ui, "Altitudes");
            ui.end_row();
            for ev in events {
                if event_date(
                    ui,
                    &state::format_local(ev.max_local),
                    launch_from_event(&SelectedEvent::Occultation(ev.clone())),
                ) {
                    *open_event = Some(SelectedEvent::Occultation(ev.clone()));
                }
                ui.label(egui::RichText::new(ev.kind).color(LABEL));
                ui.label(
                    egui::RichText::new(format!(
                        "{} – {}",
                        body_name(ev.body_a),
                        body_name(ev.body_b)
                    ))
                    .color(LABEL),
                );
                ui.label(egui::RichText::new(format!("{:.1}\"", ev.sep_arcsec)).color(LABEL));
                ui.label(
                    egui::RichText::new(format!("{:.0}° / {:.0}°", ev.alt_a_deg, ev.alt_b_deg))
                        .color(LABEL),
                );
                ui.end_row();
            }
        });
}

fn show_lunar_star_occultation_table(
    ui: &mut egui::Ui,
    events: &[LunarStarOccultationEvent],
    observation: &mut Observation,
) {
    if events.is_empty() {
        empty_row(
            ui,
            "Aucune occultation d'étoile mag ≤ 4 visible depuis votre site sur 365 jours.",
        );
        return;
    }
    egui::Grid::new("lunar-star-occultations")
        .striped(true)
        .num_columns(5)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            header_cell(ui, "Immersion");
            header_cell(ui, "Étoile");
            header_cell(ui, "Mag.");
            header_cell(ui, "Sép. min");
            header_cell(ui, "Alt. Lune / étoile");
            ui.end_row();
            for ev in events {
                let star_label = ev
                    .star_hip
                    .and_then(|hip| {
                        crate::star_catalog::stars()
                            .iter()
                            .find(|s| s.hip == Some(hip))
                            .map(|s| s.display_name())
                    })
                    .unwrap_or_else(|| match ev.star_hip {
                        Some(hip) => format!("HIP {hip}"),
                        None => "—".to_string(),
                    });
                if event_date(
                    ui,
                    &state::format_local(ev.immersion_local),
                    launch_from_lunar_star(ev, &star_label),
                ) {
                    observation.playback = state::Playback::Stopped;
                    observation.next_step = None;
                    observation.step_unit = StepUnit::Seconds;
                    observation.step_amount = 30;
                    // 5 min avant l'immersion : étoile encore hors limbe, facile à vérifier.
                    let view_at = ev.immersion_local - chrono::Duration::minutes(5);
                    observation.when = state::truncate_second(view_at);
                    observation.pending_panel = Some("moon");
                    observation.labeled_star = Some(LabeledStar {
                        label: star_label.clone(),
                        ra: ev.star_ra,
                        dec: ev.star_dec,
                        mag: ev.star_mag,
                        bv: ev.star_bv,
                    });
                }
                ui.label(egui::RichText::new(star_label).color(LABEL));
                ui.label(egui::RichText::new(format!("{:.1}", ev.star_mag)).color(LABEL));
                ui.label(egui::RichText::new(format!("{:.1}\"", ev.sep_arcsec)).color(LABEL));
                ui.label(
                    egui::RichText::new(format!(
                        "{:.0}° / {:.0}°",
                        ev.alt_moon_deg, ev.alt_star_deg
                    ))
                    .color(LABEL),
                );
                ui.end_row();
            }
        });
}

fn body_name(body: Body) -> &'static str {
    body.name_fr()
}

fn format_sep_deg(sep_deg: f64) -> String {
    if sep_deg < 1.0 {
        format!("{:.0}\"", sep_deg * 3600.0)
    } else {
        format!("{:.2}°", sep_deg)
    }
}
