// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-31        *
// ***************************************************

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod animation;
mod aurora_fetch;
mod aurora_panel;
mod bodies;
mod comet_catalog;
mod comet_ephemeris;
mod comet_render;
mod comet_taxonomy;
mod comet_view_window;
mod disk;
mod earth_moon_gpu;
mod earth_moon_panel;
mod capture_gpu;
mod capture_sky;
mod capture_video;
mod ephemerides_event_window;
mod ephemerides_gen;
mod ephemerides_panel;
mod ephemeris_capture_window;
mod ephemeris;
mod geolocation;
mod gpu;
mod halo;
mod jgrs;
mod moon_paint;
mod moon_panel;
mod panel;
mod parametres_visuels;
mod planet_view_window;
mod planets_panel;
mod raster_pump;
mod sat_catalog;
mod sat_propagate;
mod satellite_window;
mod satellites;
mod solar_system_gpu;
mod solar_system_panel;
mod soleil_panel;
mod star_catalog;
mod star_draw;
mod star_info;
mod state;
mod sun_image;
mod telescope_optics;
mod telescope_panel;
mod view_keys;
mod vision;

use aurora_panel::AuroraPanel;
use earth_moon_panel::EarthMoonPanel;
use egui::Color32;
use comet_catalog::CometStore;
use ephemerides_panel::EphemeridesPanel;
use ephemeris_capture_window::CaptureWindow;
use geolocation::{GeoStatus, GeoStore};
use moon_panel::MoonPanel;
use panel::Panel;
use planets_panel::PlanetsPanel;
use solar_system_panel::SolarSystemPanel;
use soleil_panel::SoleilPanel;
use state::{Observation, Viewpoint};
use std::sync::{Arc, Mutex};
use telescope_panel::TelescopePanel;

const TITLE: &str = concat!("dubPlanetar v", env!("CARGO_PKG_VERSION"));
/// Manuel illustré publié par GitHub Pages depuis la branche `main`.
const MANUAL_URL: &str = "https://creations-daniel-dube.github.io/dubplanetar/documentation/";
const FOOTER_DIM: Color32 = Color32::from_rgb(150, 160, 175);
const FOOTER_LABEL: Color32 = Color32::from_rgb(220, 228, 236);
const FOOTER_TITLE: Color32 = Color32::from_rgb(40, 220, 80);
const FOOTER_PLACE: Color32 = Color32::from_rgb(255, 190, 40);
const FOOTER_COORDS: Color32 = Color32::from_rgb(255, 255, 255);
const FOOTER_WARN: Color32 = Color32::from_rgb(220, 180, 60);
const MAP_ZOOM_MIN: f32 = 1.0;
const MAP_ZOOM_MAX: f32 = 16.0;
/// Plafond GPU / mémoire si une source trop large est fournie.
const MAP_MAX_WIDTH: u32 = 8192;

enum MapLoadStatus {
    Idle,
    Loading,
    Ready(egui::ColorImage),
    Failed(String),
}

type MapLoadStore = Arc<Mutex<MapLoadStatus>>;

fn main() -> eframe::Result {
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1780.0, 890.0])
        .with_min_inner_size([1780.0, 890.0])
        .with_maximized(true)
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
    geo: GeoStore,
    location_window_open: bool,
    manual_open_failed: bool,
    awaiting_ip: bool,
    draft_lat: f64,
    draft_lon: f64,
    map_zoom: f32,
    /// Centre de la vue en coordonnées UV de la carte (0…1).
    map_pan: egui::Vec2,
    map_texture: Option<egui::TextureHandle>,
    map_load: MapLoadStore,
    comet_store: CometStore,
    capture: CaptureWindow,
}

impl DubPlanetar {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = Color32::BLACK;
        visuals.window_fill = Color32::BLACK;
        visuals.extreme_bg_color = Color32::BLACK;
        visuals.faint_bg_color = Color32::from_rgb(16, 16, 16);
        // Curseur « main » au survol des boutons (menu, animation, etc.).
        visuals.interact_cursor = Some(egui::CursorIcon::PointingHand);
        cc.egui_ctx.set_visuals(visuals);
        let comet_store = comet_catalog::new_store();
        comet_catalog::start_background_load(Arc::clone(&comet_store));
        let geo = geolocation::new_store();
        geolocation::start_background_lookup(Arc::clone(&geo));
        star_catalog::preload();
        Self {
            observation: Observation::new(),
            // Un onglet de plus : implémenter `Panel` et l'ajouter ici.
            panels: vec![
                Box::new(SolarSystemPanel::new(
                    Arc::clone(&comet_store),
                    cc.wgpu_render_state.clone(),
                )),
                Box::new(EarthMoonPanel::new(cc.wgpu_render_state.clone())),
                Box::new(PlanetsPanel::new(Arc::clone(&comet_store))),
                Box::new(MoonPanel::new(Arc::clone(&geo))),
                Box::new(SoleilPanel::default()),
                Box::new(TelescopePanel::new(Arc::clone(&geo))),
                Box::new(EphemeridesPanel::new(
                    Arc::clone(&comet_store),
                    Arc::clone(&geo),
                )),
                Box::new(AuroraPanel::new(Arc::clone(&geo))),
            ],
            current: 0,
            geo,
            comet_store,
            capture: CaptureWindow::new(cc.wgpu_render_state.clone()),
            location_window_open: false,
            manual_open_failed: false,
            awaiting_ip: false,
            draft_lat: 0.0,
            draft_lon: 0.0,
            map_zoom: 1.0,
            map_pan: egui::vec2(0.5, 0.5),
            map_texture: None,
            map_load: Arc::new(Mutex::new(MapLoadStatus::Idle)),
        }
    }

    fn ensure_map_texture(&mut self, ctx: &egui::Context) {
        if self.map_texture.is_some() {
            return;
        }

        let ready = {
            let Ok(mut guard) = self.map_load.lock() else {
                return;
            };
            match &*guard {
                MapLoadStatus::Ready(_) => {
                    match std::mem::replace(&mut *guard, MapLoadStatus::Idle) {
                        MapLoadStatus::Ready(image) => Some(image),
                        other => {
                            *guard = other;
                            None
                        }
                    }
                }
                MapLoadStatus::Idle => {
                    *guard = MapLoadStatus::Loading;
                    drop(guard);
                    start_map_load(Arc::clone(&self.map_load), ctx.clone());
                    None
                }
                MapLoadStatus::Loading => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(200));
                    None
                }
                MapLoadStatus::Failed(_) => None,
            }
        };

        if let Some(image) = ready {
            self.map_texture =
                Some(ctx.load_texture("observer-earth-map", image, egui::TextureOptions::LINEAR));
        }
    }

    fn map_status_label(&self) -> String {
        if self.map_texture.is_some() {
            return String::new();
        }
        match self.map_load.lock().ok().as_deref() {
            Some(MapLoadStatus::Failed(err)) => {
                format!("Carte Terre indisponible ({err})")
            }
            _ => "Chargement de la carte…".into(),
        }
    }

    fn seed_draft_from_geo(&mut self) {
        if let Ok(guard) = self.geo.lock() {
            if let GeoStatus::Ready(site) = &*guard {
                self.draft_lat = site.lat_deg;
                self.draft_lon = site.lon_deg;
            }
        }
    }

    fn show_location_window(&mut self, ctx: &egui::Context) {
        if !self.location_window_open {
            return;
        }
        self.ensure_map_texture(ctx);
        let map_label = self.map_status_label();
        let map_busy = self.map_texture.is_none();

        let mut open = self.location_window_open;
        let mut apply = false;
        let mut refresh_ip = false;
        let mut close_escape = false;
        let mut draft_lat = self.draft_lat;
        let mut draft_lon = self.draft_lon;
        let mut zoom = self.map_zoom;
        let mut pan = self.map_pan;
        let map = self.map_texture.clone();

        egui::Window::new("Emplacement")
            .id(egui::Id::unique("observer-location-window"))
            .open(&mut open)
            .default_size([720.0, 560.0])
            .min_size([520.0, 420.0])
            .resizable(true)
            .collapsible(false)
            .show(ctx, |ui| {
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    close_escape = true;
                }

                ui.label(
                    egui::RichText::new(
                        "Molette ou W/S : zoom · glisser ou A/D : déplacer · clic : position · ou lat / lon.",
                    )
                    .color(FOOTER_DIM)
                    .size(13.0),
                );
                ui.add_space(6.0);

                ui.horizontal(|ui| {
                    if ui.button("−").clicked() {
                        zoom = (zoom / 1.4).max(MAP_ZOOM_MIN);
                        pan = clamp_map_pan(pan, zoom);
                    }
                    if ui.button("+").clicked() {
                        zoom = (zoom * 1.4).min(MAP_ZOOM_MAX);
                        pan = clamp_map_pan(pan, zoom);
                    }
                    if ui
                        .add_enabled(zoom > MAP_ZOOM_MIN + 0.01, egui::Button::new("Vue entière"))
                        .clicked()
                    {
                        zoom = MAP_ZOOM_MIN;
                        pan = egui::vec2(0.5, 0.5);
                    }
                    ui.label(
                        egui::RichText::new(format!("×{zoom:.1}"))
                            .color(FOOTER_DIM)
                            .size(12.0),
                    );
                });
                ui.add_space(6.0);

                // Carte 2:1 qui grossit avec la fenêtre (place réservée aux contrôles).
                let avail = ui.available_size();
                let controls_h = 110.0;
                let max_h = (avail.y - controls_h).max(160.0);
                let map_w = avail.x.min(max_h * 2.0).max(280.0);
                let map_h = map_w * 0.5;
                let map_size = egui::vec2(map_w, map_h);
                let (rect, response) =
                    ui.allocate_exact_size(map_size, egui::Sense::click_and_drag());

                let uv = map_view_uv(pan, zoom);

                if response.hovered() {
                    let (wheel, scroll) = ui.input(|i| (i.zoom_delta(), i.smooth_scroll_delta.y));
                    let mut factor = 1.0_f32;
                    if (wheel - 1.0).abs() > 0.001 {
                        factor *= wheel;
                    }
                    if scroll.abs() > 0.0 {
                        factor *= (1.0 + scroll * 0.001_2).clamp(0.75, 1.3);
                    }
                    if (factor - 1.0).abs() > 0.001 {
                        if let Some(pos) = response.hover_pos() {
                            let before = screen_to_map_uv(pos, rect, uv);
                            zoom = (zoom * factor).clamp(MAP_ZOOM_MIN, MAP_ZOOM_MAX);
                            let after_uv = map_view_uv(pan, zoom);
                            let after = screen_to_map_uv(pos, rect, after_uv);
                            pan += egui::vec2(before.x - after.x, before.y - after.y);
                            pan = clamp_map_pan(pan, zoom);
                        } else {
                            zoom = (zoom * factor).clamp(MAP_ZOOM_MIN, MAP_ZOOM_MAX);
                            pan = clamp_map_pan(pan, zoom);
                        }
                    }
                }

                if response.dragged() {
                    let delta = response.drag_delta();
                    let view = map_view_uv(pan, zoom);
                    pan -= egui::vec2(
                        delta.x / rect.width() * view.width(),
                        delta.y / rect.height() * view.height(),
                    );
                    pan = clamp_map_pan(pan, zoom);
                }

                let keys = view_keys::read_unblocked(ui);
                if keys.any() {
                    let factor = keys.zoom_factor() as f32;
                    if (factor - 1.0).abs() > 0.000_001 {
                        zoom = (zoom * factor).clamp(MAP_ZOOM_MIN, MAP_ZOOM_MAX);
                    }
                    let view = map_view_uv(pan, zoom);
                    let delta = keys.pan_px_at(f64::from(zoom));
                    pan -= egui::vec2(
                        delta.x / rect.width() * view.width(),
                        delta.y / rect.height() * view.height(),
                    );
                    pan = clamp_map_pan(pan, zoom);
                }

                let uv = map_view_uv(pan, zoom);

                if let Some(tex) = &map {
                    egui::Image::new(tex)
                        .uv(uv)
                        .fit_to_exact_size(map_size)
                        .paint_at(ui, rect);
                } else if map_busy {
                    ui.painter()
                        .rect_filled(rect, 0.0, Color32::from_rgb(20, 40, 70));
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        &map_label,
                        egui::FontId::proportional(14.0),
                        FOOTER_WARN,
                    );
                }
                ui.painter().rect_stroke(
                    rect,
                    0.0,
                    egui::Stroke::new(1.0, Color32::from_rgb(60, 80, 110)),
                    egui::StrokeKind::Outside,
                );

                if response.hovered() {
                    if response.dragged() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                    } else {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                }

                if response.clicked() {
                    if let Some(pos) = response.interact_pointer_pos() {
                        let map_uv = screen_to_map_uv(pos, rect, uv);
                        let (lat, lon) = map_uv_to_lat_lon(map_uv);
                        draft_lat = lat;
                        draft_lon = lon;
                    }
                }

                let marker = lon_lat_to_uv(draft_lon, draft_lat);
                if uv.contains(egui::pos2(marker.0 as f32, marker.1 as f32)) {
                    let marker_pos = map_uv_to_screen(
                        egui::pos2(marker.0 as f32, marker.1 as f32),
                        rect,
                        uv,
                    );
                    ui.painter()
                        .circle_filled(marker_pos, 6.0, Color32::from_rgb(255, 70, 70));
                    ui.painter().circle_stroke(
                        marker_pos,
                        6.0,
                        egui::Stroke::new(1.5, Color32::WHITE),
                    );
                }

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Latitude").color(FOOTER_LABEL));
                    ui.add(
                        egui::DragValue::new(&mut draft_lat)
                            .speed(0.05)
                            .range(-90.0..=90.0)
                            .suffix("°")
                            .fixed_decimals(4),
                    );
                    ui.add_space(12.0);
                    ui.label(egui::RichText::new("Longitude").color(FOOTER_LABEL));
                    ui.add(
                        egui::DragValue::new(&mut draft_lon)
                            .speed(0.05)
                            .range(-180.0..=180.0)
                            .suffix("°")
                            .fixed_decimals(4),
                    );
                });

                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if ui.button("Appliquer").clicked() {
                        apply = true;
                    }
                    if ui.button("Géolocalisation IP").clicked() {
                        refresh_ip = true;
                    }
                });
            });

        self.draft_lat = draft_lat;
        self.draft_lon = draft_lon;
        self.map_zoom = zoom;
        self.map_pan = pan;

        if apply {
            let _ = geolocation::set_manual_site(&self.geo, self.draft_lat, self.draft_lon);
            self.awaiting_ip = false;
            open = false;
        }
        if refresh_ip {
            self.awaiting_ip = true;
            geolocation::refresh_ip_lookup(&self.geo);
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
        if close_escape {
            open = false;
        }
        self.location_window_open = open;
        if open && matches!(self.geo.lock().ok().as_deref(), Some(GeoStatus::Loading)) {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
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
        let mut open_location = false;
        let mut manual_open_failed = self.manual_open_failed;
        egui::Panel::left("menu")
            .exact_size(248.0)
            .resizable(false)
            .show(ui, |ui| {
                menu(
                    ui,
                    &entries,
                    &mut current,
                    &self.geo,
                    &mut open_location,
                    &mut manual_open_failed,
                );
            });
        if current != self.current {
            crate::star_info::dismiss(&mut self.observation);
        }
        self.current = current;
        self.manual_open_failed = manual_open_failed;
        if open_location {
            self.seed_draft_from_geo();
            self.location_window_open = true;
        }

        view_keys::set_blocked(ui.ctx(), self.location_window_open);
        self.observation.waiting_for_image = false;
        if self.panels[self.current].locks_shared_view() {
            self.observation.viewpoint = Viewpoint::Earth;
        }
        let id = self.panels[self.current].id();
        let sky = if id == "aurores" {
            Color32::from_rgb(48, 8, 10)
        } else {
            Color32::BLACK
        };
        egui::CentralPanel::default()
            .frame(egui::Frame::central_panel(ui.style()).fill(sky))
            .show(ui, |ui| {
                ui.add_space(6.0);
                self.panels[self.current].ui(ui, &mut self.observation);
            });

        if let Some(id) = self.observation.pending_panel.take() {
            if let Some(idx) = self.panels.iter().position(|p| p.id() == id) {
                if idx != self.current {
                    crate::star_info::dismiss(&mut self.observation);
                }
                self.current = idx;
            }
        }

        if self.awaiting_ip {
            match self.geo.lock().ok().as_deref() {
                Some(GeoStatus::Ready(site)) => {
                    self.draft_lat = site.lat_deg;
                    self.draft_lon = site.lon_deg;
                    self.awaiting_ip = false;
                }
                Some(GeoStatus::Failed(_)) => {
                    self.awaiting_ip = false;
                }
                _ => {}
            }
        }
        self.show_location_window(ui.ctx());
        animation::tick(ui.ctx(), &mut self.observation);
        if let Some(launch) = ephemeris_capture_window::take_launch() {
            let site = match self.geo.lock().ok().as_deref() {
                Some(GeoStatus::Ready(site)) => Some(site.clone()),
                _ => None,
            };
            self.capture.open(launch, site.as_ref());
        }
        if self.capture.is_open() {
            let site = match self.geo.lock().ok().as_deref() {
                Some(GeoStatus::Ready(site)) => Some(site.clone()),
                _ => None,
            };
            self.capture
                .show(ui.ctx(), site.as_ref(), &self.comet_store);
        }

        if matches!(self.geo.lock().ok().as_deref(), Some(GeoStatus::Loading)) {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(250));
        }
    }
}

fn menu(
    ui: &mut egui::Ui,
    entries: &[(&'static str, &'static str)],
    current: &mut usize,
    geo: &GeoStore,
    open_location: &mut bool,
    manual_open_failed: &mut bool,
) {
    const FOOTER_HEIGHT: f32 = 132.0;
    let panel = ui.max_rect();
    let footer_top = (panel.bottom() - FOOTER_HEIGHT).max(panel.top());

    let mut nav = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(egui::Rect::from_min_max(
                panel.min,
                egui::pos2(panel.right(), footer_top),
            ))
            .layout(egui::Layout::top_down(egui::Align::Min))
            .id_salt("menu-nav"),
    );
    nav.add_space(10.0);
    nav.heading(egui::RichText::new("Menu").color(FOOTER_TITLE).strong());
    nav.add_space(10.0);
    for (index, (id, label)) in entries.iter().enumerate() {
        if *id == "telescope-views" {
            continue;
        }
        nav.push_id(id, |ui| {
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
        nav.add_space(4.0);
        if *id == "soleil" {
            if let Some(tele) = entries
                .iter()
                .position(|(entry, _)| *entry == "telescope-views")
            {
                nav.push_id("telescope-views", |ui| {
                    ui.horizontal(|ui| {
                        ui.add_space(16.0);
                        let width = ui.available_width();
                        if ui
                            .add_sized(
                                egui::vec2(width, 28.0),
                                egui::Button::selectable(*current == tele, entries[tele].1),
                            )
                            .clicked()
                        {
                            *current = tele;
                        }
                    });
                });
                nav.add_space(4.0);
            }
        }
    }

    show_manual_button(&mut nav, manual_open_failed);

    let mut footer = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(egui::Rect::from_min_max(
                egui::pos2(panel.left(), footer_top),
                panel.max,
            ))
            .layout(egui::Layout::top_down(egui::Align::Min))
            .id_salt("menu-geo"),
    );
    footer.separator();
    footer.add_space(6.0);
    footer.label(
        egui::RichText::new("Position observateur")
            .color(FOOTER_TITLE)
            .size(16.0)
            .strong(),
    );
    footer.add_space(2.0);
    show_geo_footer(&mut footer, geo);
    footer.add_space(8.0);
    let width = footer.available_width();
    if footer
        .add_sized(
            egui::vec2(width, 28.0),
            egui::Button::new(
                egui::RichText::new("Modifier…")
                    .color(Color32::from_rgb(230, 230, 235))
                    .size(13.0),
            )
            .fill(Color32::from_rgb(48, 52, 60))
            .corner_radius(8.0),
        )
        .clicked()
    {
        *open_location = true;
    }
}

fn show_manual_button(nav: &mut egui::Ui, manual_open_failed: &mut bool) {
    const BUTTON: egui::Vec2 = egui::vec2(108.0, 56.0);
    nav.add_space(8.0);
    let leftover = nav.available_height();
    if leftover > BUTTON.y + 16.0 {
        nav.add_space(((leftover - BUTTON.y) * 0.62).max(8.0));
    }
    nav.vertical_centered(|ui| {
        let response = ui
            .add_sized(
                BUTTON,
                egui::Button::new(
                    egui::RichText::new("?")
                        .color(Color32::from_rgb(255, 214, 32))
                        .size(34.0)
                        .strong(),
                )
                .fill(Color32::from_rgb(112, 16, 16))
                .stroke(egui::Stroke::NONE)
                .corner_radius(8.0),
            )
            .on_hover_text("Manuel de l'utilisateur");
        if response.clicked() {
            *manual_open_failed = !open_manual();
        }
        if *manual_open_failed {
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new("Manuel indisponible")
                    .color(FOOTER_WARN)
                    .size(13.0),
            );
        }
    });
}

/// Ouvre le manuel dans le navigateur par défaut.
fn open_manual() -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::process::Command::new("explorer")
            .arg(MANUAL_URL)
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .is_ok()
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("xdg-open")
            .arg(MANUAL_URL)
            .spawn()
            .is_ok()
    }
}

fn show_geo_footer(ui: &mut egui::Ui, geo: &GeoStore) {
    let status = geo.lock().ok().map(|g| g.clone());
    match status {
        Some(GeoStatus::Loading) => {
            ui.label(
                egui::RichText::new("Localisation…")
                    .color(FOOTER_WARN)
                    .size(14.0),
            );
        }
        Some(GeoStatus::Ready(site)) => {
            let place = if !site.city.is_empty() {
                site.city.clone()
            } else if !site.country.is_empty() {
                site.country.clone()
            } else {
                "Position manuelle".into()
            };
            ui.label(egui::RichText::new(place).color(FOOTER_PLACE).size(14.0));
            ui.label(
                egui::RichText::new(format!("{:+.4}°  {:+.4}°", site.lat_deg, site.lon_deg))
                    .color(FOOTER_COORDS)
                    .size(14.0),
            );
        }
        Some(GeoStatus::Failed(_)) => {
            ui.label(
                egui::RichText::new("Coordonnées inconnues")
                    .color(Color32::from_rgb(220, 80, 80))
                    .size(14.0),
            );
        }
        None => {}
    }
}

fn start_map_load(store: MapLoadStore, ctx: egui::Context) {
    std::thread::spawn(move || {
        let result = load_geo_map_color_image();
        if let Ok(mut guard) = store.lock() {
            *guard = match result {
                Ok(image) => MapLoadStatus::Ready(image),
                Err(err) => {
                    eprintln!("Carte observateur : {err}");
                    MapLoadStatus::Failed(err)
                }
            };
        }
        ctx.request_repaint();
    });
}

fn load_geo_map_color_image() -> Result<egui::ColorImage, String> {
    let mut img = bodies::load_texture_stem("geo_map_earth")
        .ok_or_else(|| "fichier geo_map_earth.jpg introuvable ou illisible".to_string())?;
    if img.width() > MAP_MAX_WIDTH {
        let height = ((u64::from(img.height()) * u64::from(MAP_MAX_WIDTH))
            / u64::from(img.width()).max(1)) as u32;
        img = image::imageops::resize(
            &img,
            MAP_MAX_WIDTH,
            height.max(1),
            image::imageops::FilterType::Triangle,
        );
    }
    let size = [img.width() as usize, img.height() as usize];
    Ok(egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()))
}

/// `geo_map_earth.jpg` : lon −180° à gauche, 0° au centre, +180° à droite ; nord en haut.
fn lon_lat_to_uv(lon_deg: f64, lat_deg: f64) -> (f64, f64) {
    let lon = lon_deg.clamp(-180.0, 180.0);
    let u = (lon + 180.0) / 360.0;
    let v = (90.0 - lat_deg.clamp(-90.0, 90.0)) / 180.0;
    (u.clamp(0.0, 1.0), v.clamp(0.0, 1.0))
}

fn map_uv_to_lat_lon(uv: egui::Pos2) -> (f64, f64) {
    let lon = f64::from(uv.x) * 360.0 - 180.0;
    let lat = 90.0 - f64::from(uv.y) * 180.0;
    (lat.clamp(-90.0, 90.0), lon.clamp(-180.0, 180.0))
}

fn map_view_uv(pan: egui::Vec2, zoom: f32) -> egui::Rect {
    let half = 0.5 / zoom.max(MAP_ZOOM_MIN);
    egui::Rect::from_center_size(pan.to_pos2(), egui::vec2(half * 2.0, half * 2.0))
}

fn clamp_map_pan(pan: egui::Vec2, zoom: f32) -> egui::Vec2 {
    let half = 0.5 / zoom.max(MAP_ZOOM_MIN);
    egui::vec2(pan.x.clamp(half, 1.0 - half), pan.y.clamp(half, 1.0 - half))
}

fn screen_to_map_uv(pos: egui::Pos2, rect: egui::Rect, uv: egui::Rect) -> egui::Pos2 {
    let sx = ((pos.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
    let sy = ((pos.y - rect.top()) / rect.height()).clamp(0.0, 1.0);
    egui::pos2(uv.left() + sx * uv.width(), uv.top() + sy * uv.height())
}

fn map_uv_to_screen(map_uv: egui::Pos2, rect: egui::Rect, uv: egui::Rect) -> egui::Pos2 {
    let sx = if uv.width() > 0.0 {
        (map_uv.x - uv.left()) / uv.width()
    } else {
        0.5
    };
    let sy = if uv.height() > 0.0 {
        (map_uv.y - uv.top()) / uv.height()
    } else {
        0.5
    };
    egui::pos2(
        rect.left() + sx * rect.width(),
        rect.top() + sy * rect.height(),
    )
}
