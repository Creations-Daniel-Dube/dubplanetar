// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-05        *
// ***************************************************

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod animation;
mod bodies;
mod comet_catalog;
mod comet_ephemeris;
mod comet_render;
mod comet_taxonomy;
mod comet_view_window;
mod disk;
mod ephemerides_event_window;
mod ephemerides_gen;
mod ephemerides_panel;
mod ephemeris;
mod geolocation;
mod jgrs;
mod moon_panel;
mod panel;
mod planet_view_window;
mod planets_panel;
mod raster_pump;
mod satellite_window;
mod satellites;
mod solar_system_panel;
mod soleil_panel;
mod state;
mod sun_image;
mod vision;

use egui::Color32;
use ephemerides_panel::EphemeridesPanel;
use moon_panel::MoonPanel;
use panel::Panel;
use planets_panel::PlanetsPanel;
use solar_system_panel::SolarSystemPanel;
use soleil_panel::SoleilPanel;
use state::{Observation, Viewpoint};
use std::sync::Arc;

const TITLE: &str = concat!("dubPlanetar v", env!("CARGO_PKG_VERSION"));

fn main() -> eframe::Result {
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1780.0, 890.0])
        .with_min_inner_size([1780.0, 890.0])
        .with_title(TITLE);
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../images/dubPlanetar.png"))
    {
        viewport = viewport.with_icon(Arc::new(icon));
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "dubPlanetar",
        options,
        Box::new(|cc| Ok(Box::new(DubPlanetar::new(cc)))),
    )
}

struct DubPlanetar {
    observation: Observation,
    panels: Vec<Box<dyn Panel>>,
    current: usize,
}

impl DubPlanetar {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = Color32::from_rgb(8, 12, 32);
        visuals.window_fill = Color32::from_rgb(0, 0, 40);
        cc.egui_ctx.set_visuals(visuals);
        let comet_store = comet_catalog::new_store();
        comet_catalog::start_background_load(Arc::clone(&comet_store));
        Self {
            observation: Observation::new(),
            // Un onglet de plus : implémenter `Panel` et l'ajouter ici.
            panels: vec![
                Box::new(SolarSystemPanel::new(Arc::clone(&comet_store))),
                Box::new(PlanetsPanel::default()),
                Box::new(MoonPanel::default()),
                Box::new(SoleilPanel::default()),
                Box::new(EphemeridesPanel::new(comet_store)),
            ],
            current: 0,
        }
    }
}

impl eframe::App for DubPlanetar {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let jd = ephemeris::julian_day_utc(self.observation.when.with_timezone(&chrono::Utc));
        if jgrs::prime(jd) {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(100));
        }
        let entries: Vec<(&'static str, &'static str)> = self
            .panels
            .iter()
            .map(|panel| (panel.id(), panel.label()))
            .collect();
        let mut current = self.current;
        egui::Panel::left("menu")
            .exact_size(248.0)
            .resizable(false)
            .show(ui, |ui| menu(ui, &entries, &mut current));
        self.current = current;

        self.observation.waiting_for_image = false;
        let lock_view = self.panels[self.current].locks_shared_view();
        if lock_view {
            self.observation.real_vision = false;
            self.observation.viewpoint = Viewpoint::Earth;
        }
        let id = self.panels[self.current].id();
        let sky = if id == "solar-system"
            || lock_view
            || (self.observation.real_vision && matches!(id, "planets-scale" | "moon" | "soleil"))
        {
            Color32::BLACK
        } else {
            Color32::from_rgb(0, 0, 52)
        };
        egui::CentralPanel::default()
            .frame(egui::Frame::central_panel(ui.style()).fill(sky))
            .show(ui, |ui| {
                ui.add_space(6.0);
                ui.add_enabled_ui(!lock_view, |ui| {
                    ui.checkbox(
                        &mut self.observation.real_vision,
                        "Vision réelle des objets",
                    );
                });
                ui.add_space(2.0);
                self.panels[self.current].ui(ui, &mut self.observation);
            });
        animation::tick(ui.ctx(), &mut self.observation);
    }
}

fn menu(ui: &mut egui::Ui, entries: &[(&'static str, &'static str)], current: &mut usize) {
    ui.add_space(10.0);
    ui.heading("Menu");
    ui.add_space(10.0);
    for (index, (id, label)) in entries.iter().enumerate() {
        ui.push_id(id, |ui| {
            let width = ui.available_width();
            if ui
                .add_sized(
                    egui::vec2(width, 32.0),
                    egui::Button::selectable(*current == index, *label),
                )
                .clicked()
            {
                *current = index;
            }
        });
        ui.add_space(4.0);
    }
}
