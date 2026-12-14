// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-07        *
// ***************************************************
//! Panneau menu « Aurores Boréales » : présentement, prévisions, historiques.

use std::sync::{Arc, Mutex};

use chrono::{Local, TimeZone, Utc};
use egui::{Color32, FontId, Pos2, RichText, Sense, Stroke, Vec2};
use egui_plot::{HoverPosition, Line, Plot, PlotMemory, PlotPoint, PlotPoints};

use crate::aurora_fetch::{
    self, AuroraData, AuroraStatus, AuroraStore, ForecastKind, SeriesPoint,
};
use crate::geolocation::{self, GeoStatus, GeoStore, ObserverSite};
use crate::panel::Panel;
use crate::view_keys;
use crate::state::Observation;

const BG: Color32 = Color32::from_rgb(48, 8, 10);
const LABEL: Color32 = Color32::from_rgb(235, 210, 205);
const DIM: Color32 = Color32::from_rgb(180, 140, 135);
const GREEN: Color32 = Color32::from_rgb(60, 220, 90);
const YELLOW: Color32 = Color32::from_rgb(230, 190, 50);
const ORANGE: Color32 = Color32::from_rgb(240, 140, 50);
const RED: Color32 = Color32::from_rgb(230, 70, 60);
const WARN: Color32 = Color32::from_rgb(230, 180, 80);
const PLOT_LINE: Color32 = Color32::from_rgb(255, 170, 140);

type IpStore = Arc<Mutex<GeoStatus>>;

pub struct AuroraPanel {
    geo: GeoStore,
    /// Géoloc IP dédiée quand le store global est manuel / indisponible.
    ip_site: IpStore,
    ip_started: bool,
    store: AuroraStore,
    forecast_days: u8,
}

impl AuroraPanel {
    pub fn new(geo: GeoStore) -> Self {
        Self {
            geo,
            ip_site: Arc::new(Mutex::new(GeoStatus::Loading)),
            ip_started: false,
            store: aurora_fetch::new_store(),
            forecast_days: 3,
        }
    }

    fn resolve_ip_site(&mut self, ctx: &egui::Context) -> Option<ObserverSite> {
        if let Some(site) = geolocation::ready_ip_site(&self.geo) {
            return Some(site);
        }

        // Attendre la géoloc globale si elle charge encore (évite un double appel IP).
        let global = self.geo.lock().ok().map(|g| g.clone());
        if matches!(global, Some(GeoStatus::Loading)) {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
            return None;
        }

        // Store global = manuel ou échec → lookup IP dédié (ne touche pas au cache observateur).
        if !self.ip_started {
            self.ip_started = true;
            let store = Arc::clone(&self.ip_site);
            std::thread::spawn(move || {
                let result = geolocation::lookup_ip_fresh();
                if let Ok(mut guard) = store.lock() {
                    *guard = result;
                }
            });
        }

        let status = self.ip_site.lock().ok().map(|g| g.clone());
        match status {
            Some(GeoStatus::Ready(site)) => Some(site),
            Some(GeoStatus::Loading) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(250));
                None
            }
            Some(GeoStatus::Failed(_)) | None => None,
        }
    }
}

impl Panel for AuroraPanel {
    fn id(&self) -> &'static str {
        "aurores"
    }

    fn label(&self) -> &'static str {
        "Aurores Boréales"
    }

    fn locks_shared_view(&self) -> bool {
        true
    }

    fn ui(&mut self, ui: &mut egui::Ui, _observation: &mut Observation) {
        // Fond rouge nuit sur toute la zone centrale du panneau.
        let full = ui.max_rect();
        ui.painter().rect_filled(full, 0.0, BG);

        let site = self.resolve_ip_site(ui.ctx());
        if let Some(ref site) = site {
            aurora_fetch::ensure_fresh(&self.store, site.lat_deg, site.lon_deg);
        }

        let status = self.store.lock().ok().map(|g| g.clone());
        if matches!(
            status,
            Some(AuroraStatus::Loading { .. }) | Some(AuroraStatus::Idle)
        ) {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(300));
        }
        // Refresh périodique quand le panneau est visible.
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs(30));

        egui::ScrollArea::vertical()
            .id_salt("aurora-scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());

                let place = match &site {
                    Some(s) => {
                        if s.country.is_empty() {
                            s.city.clone()
                        } else {
                            format!("{}, {}", s.city, s.country)
                        }
                    }
                    None => "géolocalisation IP…".into(),
                };

                if self.forecast_days > 3 {
                    self.forecast_days = 3;
                }

                if site.is_none() {
                    ui.heading(
                        RichText::new(format!("AURORES BORÉALES pour {place}"))
                            .color(GREEN)
                            .size(22.0),
                    );
                    let ip_err = self
                        .ip_site
                        .lock()
                        .ok()
                        .and_then(|g| match &*g {
                            GeoStatus::Failed(msg) => Some(msg.clone()),
                            _ => None,
                        });
                    if let Some(msg) = ip_err {
                        ui.label(
                            RichText::new(format!("Géolocalisation IP impossible : {msg}"))
                                .color(RED),
                        );
                    } else {
                        ui.label(RichText::new("Résolution de la position IP…").color(WARN));
                        ui.spinner();
                    }
                    return;
                }

                let data_ref = match &status {
                    Some(AuroraStatus::Ready(data)) => Some(data),
                    Some(AuroraStatus::Loading {
                        previous: Some(data),
                    }) => Some(data),
                    Some(AuroraStatus::Failed {
                        previous: Some(data),
                        ..
                    }) => Some(data),
                    _ => None,
                };

                // Deux colonnes dès le haut : en-tête + présentement à gauche, graphiques à droite.
                let avail = ui.available_width();
                let gap = 12.0;
                let right_pad = 36.0;
                let top_pad = 6.0;
                let left_w = 620.0_f32.min(avail * 0.42);
                let right_w = (avail - left_w - gap - right_pad).max(200.0);

                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(
                        Vec2::new(left_w, 0.0),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_max_width(left_w);
                            ui.set_min_width(left_w);
                            ui.add_space(top_pad);
                            ui.heading(
                                RichText::new(format!("AURORES BORÉALES pour {place}"))
                                    .color(GREEN)
                                    .size(22.0),
                            );
                            ui.label(
                                RichText::new(
                                    "Position IP de l'ordinateur uniquement · données NOAA SWPC / GFZ",
                                )
                                .color(DIM)
                                .size(13.0),
                            );
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Prévision :").color(LABEL));
                                for d in 1u8..=3 {
                                    let selected = self.forecast_days == d;
                                    if ui
                                        .selectable_label(
                                            selected,
                                            RichText::new(format!("{d} j")).color(if selected {
                                                GREEN
                                            } else {
                                                LABEL
                                            }),
                                        )
                                        .clicked()
                                    {
                                        self.forecast_days = d;
                                    }
                                }
                            });
                            ui.add_space(8.0);

                            match &status {
                                Some(AuroraStatus::Loading { previous: None })
                                | Some(AuroraStatus::Idle) => {
                                    ui.horizontal(|ui| {
                                        ui.spinner();
                                        ui.label(
                                            RichText::new("Chargement NOAA / GFZ…").color(WARN),
                                        );
                                    });
                                }
                                Some(AuroraStatus::Failed {
                                    message,
                                    previous: None,
                                }) => {
                                    ui.label(
                                        RichText::new(format!("Échec : {message}")).color(RED),
                                    );
                                }
                                Some(AuroraStatus::Loading {
                                    previous: Some(_),
                                }) => {
                                    ui.label(
                                        RichText::new("Mise à jour…").color(DIM).size(12.0),
                                    );
                                }
                                Some(AuroraStatus::Failed {
                                    message,
                                    previous: Some(_),
                                }) => {
                                    ui.label(
                                        RichText::new(format!(
                                            "Mise à jour échouée ({message}) — données précédentes"
                                        ))
                                        .color(WARN)
                                        .size(12.0),
                                    );
                                }
                                _ => {}
                            }

                            if let Some(data) = data_ref {
                                ui.label(
                                    RichText::new(format!(
                                        "Actualisé {}",
                                        aurora_fetch::data_age_label(data)
                                    ))
                                    .color(DIM)
                                    .size(12.0),
                                );
                                for w in &data.warnings {
                                    ui.label(
                                        RichText::new(format!("• {w}")).color(WARN).size(12.0),
                                    );
                                }
                                ui.add_space(6.0);
                                paint_presentement(ui, data);
                                ui.add_space(12.0);
                                paint_forecast(ui, data, self.forecast_days);
                            }
                        },
                    );
                    ui.add_space(gap);
                    ui.allocate_ui_with_layout(
                        Vec2::new(right_w, 0.0),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_max_width(right_w);
                            ui.set_min_width(right_w);
                            ui.add_space(top_pad);
                            if let Some(data) = data_ref {
                                paint_charts(ui, data, right_w);
                            }
                        },
                    );
                    ui.add_space(right_pad);
                });
                ui.add_space(28.0);
                paint_info_links(ui);
                ui.add_space(20.0);
            });
    }
}

fn paint_info_links(ui: &mut egui::Ui) {
    const LINK: Color32 = Color32::from_rgb(120, 200, 255);
    // Largeur approximative de la rangée de liens pour un centrage horizontal.
    const ROW_W: f32 = 620.0;
    let pad = ((ui.available_width() - ROW_W) * 0.5).max(0.0);
    ui.horizontal(|ui| {
        ui.add_space(pad);
        ui.vertical(|ui| {
            ui.set_width(ROW_W);
            ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new("Ressources aurores en ligne")
                        .color(DIM)
                        .size(13.0),
                );
                ui.add_space(8.0);
            });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 18.0;
                ui.vertical(|ui| {
                    ui.hyperlink_to(
                        RichText::new("AURORASPOTTER")
                            .color(LINK)
                            .size(15.0)
                            .strong(),
                        "https://auroraspotter.com/northern-lights-tonight",
                    );
                    ui.add_space(4.0);
                    ui.hyperlink_to(
                        RichText::new("AURORASPOTTER GLOBE")
                            .color(LINK)
                            .size(15.0)
                            .strong(),
                        "https://auroraspotter.com/#globe",
                    );
                });
                ui.label(RichText::new("·").color(DIM).size(15.0));
                ui.hyperlink_to(
                    RichText::new("NOAA 30 Minutes Forecast")
                        .color(LINK)
                        .size(15.0)
                        .strong(),
                    "https://www.spaceweather.gov/products/aurora-30-minute-forecast",
                );
                ui.label(RichText::new("·").color(DIM).size(15.0));
                ui.hyperlink_to(
                    RichText::new("Live Aurora Map")
                        .color(LINK)
                        .size(15.0)
                        .strong(),
                    "https://auroramap.app/aurora-map/",
                );
            });
        });
    });
}

fn intensity_color_pct(pct: f64) -> Color32 {
    if pct < 15.0 {
        GREEN
    } else if pct < 40.0 {
        YELLOW
    } else if pct < 70.0 {
        ORANGE
    } else {
        RED
    }
}

fn intensity_color_kp(kp: f64) -> Color32 {
    if kp < 4.0 {
        GREEN
    } else if kp < 5.0 {
        YELLOW
    } else if kp < 7.0 {
        ORANGE
    } else {
        RED
    }
}

fn paint_presentement(ui: &mut egui::Ui, data: &AuroraData) {
    ui.label(RichText::new("PRÉSENTEMENT").color(ORANGE).size(24.0).strong());
    ui.add_space(6.0);

    ui.horizontal(|ui| {
        big_pct(
            ui,
            data.now.overhead_pct,
            "overhead",
            intensity_color_pct(data.now.overhead_pct.unwrap_or(0.0)),
        );
        ui.add_space(40.0);
        big_pct(
            ui,
            data.now.horizon_pct,
            "horizon",
            intensity_color_pct(data.now.horizon_pct.unwrap_or(0.0)),
        );
    });
    ui.add_space(12.0);

    ui.label(
        RichText::new("VENT SOLAIRE (DSCOVR / RTSW)")
            .color(ORANGE)
            .size(21.0)
            .strong(),
    );
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        gauge(
            ui,
            "Speed",
            data.now.speed,
            250.0,
            800.0,
            |v| {
                if v < 400.0 {
                    0
                } else if v < 550.0 {
                    1
                } else {
                    2
                }
            },
            "km/s",
        );
        ui.add_space(12.0);
        // Bz : valeur négative = favorable (aiguille vers le rouge à gauche).
        gauge_bz(ui, data.now.bz);
        ui.add_space(12.0);
        gauge(
            ui,
            "Density",
            data.now.density,
            0.0,
            20.0,
            |v| {
                if v < 8.0 {
                    0
                } else if v < 15.0 {
                    1
                } else {
                    2
                }
            },
            "/cm³",
        );
        ui.add_space(12.0);
        gauge(
            ui,
            "Bt",
            data.now.bt,
            0.0,
            40.0,
            |v| {
                if v < 10.0 {
                    0
                } else if v < 20.0 {
                    1
                } else {
                    2
                }
            },
            "nT",
        );
    });
    ui.add_space(12.0);

    ui.label(RichText::new("INDICE KP").color(ORANGE).size(21.0).strong());
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        big_kp(ui, data.now.kp_now, "maintenant");
        ui.add_space(48.0);
        big_kp(ui, data.now.kp_in_1h, "dans ~1 heure");
    });
}

fn big_pct(ui: &mut egui::Ui, value: Option<f64>, label: &str, color: Color32) {
    ui.vertical(|ui| {
        let text = match value {
            Some(v) => format!("{:.0} %", v),
            None => "—".into(),
        };
        ui.label(RichText::new(text).color(color).size(42.0).strong());
        ui.label(RichText::new(label).color(LABEL).size(14.0));
    });
}

fn big_kp(ui: &mut egui::Ui, value: Option<f64>, label: &str) {
    ui.vertical(|ui| {
        let (text, color) = match value {
            Some(v) => (format!("Kp {:.1}", v), intensity_color_kp(v)),
            None => ("Kp —".into(), DIM),
        };
        ui.label(RichText::new(text).color(color).size(36.0).strong());
        ui.label(RichText::new(label).color(LABEL).size(14.0));
    });
}

fn gauge(
    ui: &mut egui::Ui,
    title: &str,
    value: Option<f64>,
    min: f64,
    max: f64,
    zone: impl Fn(f64) -> i32,
    unit: &str,
) {
    let size = Vec2::new(140.0, 100.0);
    let (rect, _resp) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter_at(rect);
    let center = Pos2::new(rect.center().x, rect.bottom() - 18.0);
    let radius = 52.0;

    paint_arc_zones(&painter, center, radius, 0.55, 0.25, 0.20);
    if let Some(v) = value {
        let t = ((v - min) / (max - min)).clamp(0.0, 1.0) as f32;
        paint_needle(&painter, center, radius - 4.0, t);
        let _ = zone(v);
        painter.text(
            Pos2::new(rect.center().x, rect.top() + 4.0),
            egui::Align2::CENTER_TOP,
            format!("{v:.0}"),
            FontId::proportional(22.0),
            LABEL,
        );
    } else {
        painter.text(
            Pos2::new(rect.center().x, rect.top() + 4.0),
            egui::Align2::CENTER_TOP,
            "—",
            FontId::proportional(22.0),
            DIM,
        );
    }
    painter.text(
        Pos2::new(rect.center().x, rect.bottom() - 2.0),
        egui::Align2::CENTER_BOTTOM,
        format!("{title} ({unit})"),
        FontId::proportional(12.0),
        DIM,
    );
}

fn gauge_bz(ui: &mut egui::Ui, value: Option<f64>) {
    let size = Vec2::new(140.0, 100.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter_at(rect);
    let center = Pos2::new(rect.center().x, rect.bottom() - 18.0);
    let radius = 52.0;
    // Bz : rouge (négatif) | jaune | vert (positif) — favorable à gauche.
    paint_arc_bz(&painter, center, radius);
    if let Some(v) = value {
        let t = ((v + 20.0) / 40.0).clamp(0.0, 1.0) as f32;
        paint_needle(&painter, center, radius - 4.0, t);
        painter.text(
            Pos2::new(rect.center().x, rect.top() + 4.0),
            egui::Align2::CENTER_TOP,
            format!("{v:.0}"),
            FontId::proportional(22.0),
            LABEL,
        );
    } else {
        painter.text(
            Pos2::new(rect.center().x, rect.top() + 4.0),
            egui::Align2::CENTER_TOP,
            "—",
            FontId::proportional(22.0),
            DIM,
        );
    }
    painter.text(
        Pos2::new(rect.center().x, rect.bottom() - 2.0),
        egui::Align2::CENTER_BOTTOM,
        "Bz (nT)",
        FontId::proportional(12.0),
        DIM,
    );
}

fn paint_arc_zones(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    green_frac: f32,
    yellow_frac: f32,
    red_frac: f32,
) {
    let start = std::f32::consts::PI; // left
    let sweep = std::f32::consts::PI; // semicircle to right
    let g_end = start + sweep * green_frac;
    let y_end = g_end + sweep * yellow_frac;
    let r_end = y_end + sweep * red_frac;
    stroke_arc(painter, center, radius, start, g_end, GREEN, 7.0);
    stroke_arc(painter, center, radius, g_end, y_end, YELLOW, 7.0);
    stroke_arc(painter, center, radius, y_end, r_end, RED, 7.0);
}

fn paint_arc_bz(painter: &egui::Painter, center: Pos2, radius: f32) {
    let start = std::f32::consts::PI;
    let sweep = std::f32::consts::PI;
    // -20..0 rouge/jaune, 0..+20 vert
    stroke_arc(
        painter,
        center,
        radius,
        start,
        start + sweep * 0.45,
        RED,
        7.0,
    );
    stroke_arc(
        painter,
        center,
        radius,
        start + sweep * 0.45,
        start + sweep * 0.55,
        YELLOW,
        7.0,
    );
    stroke_arc(
        painter,
        center,
        radius,
        start + sweep * 0.55,
        start + sweep,
        GREEN,
        7.0,
    );
}

fn stroke_arc(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    a0: f32,
    a1: f32,
    color: Color32,
    width: f32,
) {
    let steps = 24;
    let mut prev = None;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let a = a0 + (a1 - a0) * t;
        let p = Pos2::new(center.x + radius * a.cos(), center.y + radius * a.sin());
        if let Some(prev) = prev {
            painter.line_segment([prev, p], Stroke::new(width, color));
        }
        prev = Some(p);
    }
}

fn paint_needle(painter: &egui::Painter, center: Pos2, radius: f32, t: f32) {
    let a = std::f32::consts::PI + std::f32::consts::PI * t.clamp(0.0, 1.0);
    let tip = Pos2::new(center.x + radius * a.cos(), center.y + radius * a.sin());
    painter.line_segment(
        [center, tip],
        Stroke::new(2.5, Color32::from_rgb(120, 180, 255)),
    );
    painter.circle_filled(center, 4.0, Color32::from_rgb(200, 220, 255));
}

fn paint_forecast(ui: &mut egui::Ui, data: &AuroraData, days: u8) {
    ui.label(
        RichText::new(format!(
            "PRÉVISIONS KP ({} jour{})",
            days,
            if days > 1 { "s" } else { "" }
        ))
        .color(ORANGE)
        .size(24.0)
        .strong(),
    );
    ui.add_space(4.0);

    let now = Utc::now().timestamp() as f64;
    let start = now - 12.0 * 3600.0;
    let end = now + f64::from(days) * 86400.0;
    let points: Vec<_> = data
        .kp_forecast
        .iter()
        .filter(|p| p.t >= start && p.t <= end)
        .collect();

    if points.is_empty() {
        ui.label(RichText::new("Aucune prévision Kp disponible.").color(DIM));
        return;
    }

    const COL_W: f32 = 100.0;
    const ROW_H: f32 = 22.0;
    const VISIBLE_ROWS: f32 = 15.0;
    let body_h = ROW_H * VISIBLE_ROWS;

    // Entête fixe (hors zone scroll).
    egui::Grid::new("aurora-kp-forecast-hdr")
        .min_col_width(COL_W)
        .show(ui, |ui| {
            ui.label(RichText::new("Local").color(DIM).strong());
            ui.label(RichText::new("Kp").color(DIM).strong());
            ui.label(RichText::new("Type").color(DIM).strong());
            ui.end_row();
        });

    egui::ScrollArea::vertical()
        .id_salt("aurora-kp-forecast-scroll")
        .max_height(body_h)
        .min_scrolled_height(body_h)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Grid::new("aurora-kp-forecast-body")
                .striped(true)
                .min_col_width(COL_W)
                .show(ui, |ui| {
                    for p in &points {
                        let dt = Utc
                            .timestamp_opt(p.t as i64, 0)
                            .single()
                            .map(|d| {
                                d.with_timezone(&Local)
                                    .format("%d/%m %H:%M")
                                    .to_string()
                            })
                            .unwrap_or_else(|| "—".into());
                        let kind = match p.kind {
                            ForecastKind::Observed => "observé",
                            ForecastKind::Estimated => "estimé",
                            ForecastKind::Predicted => "prévu",
                        };
                        ui.label(RichText::new(dt).color(LABEL));
                        ui.label(
                            RichText::new(format!("{:.2}", p.kp))
                                .color(intensity_color_kp(p.kp))
                                .strong(),
                        );
                        ui.label(RichText::new(kind).color(DIM));
                        ui.end_row();
                    }
                });
        });
}

fn paint_charts(ui: &mut egui::Ui, data: &AuroraData, width: f32) {
    ui.label(
        RichText::new("HISTORIQUE — 3 DERNIERS JOURS")
            .color(ORANGE)
            .size(24.0)
            .strong(),
    );
    ui.add_space(6.0);

    chart(ui, "Bz (nT, GSM)", &data.bz, width);
    chart(ui, "Bt (nT)", &data.bt, width);
    chart(ui, "Kp", &data.kp, width);
    chart(ui, "Hp30 (GFZ)", &data.hp30, width);
    chart(ui, "Plasma — vitesse (km/s)", &data.speed, width);
    chart(ui, "Plasma — densité (/cm³)", &data.density, width);
    chart(ui, "Plasma — température (K)", &data.temperature, width);
}

fn chart(ui: &mut egui::Ui, title: &str, series: &[SeriesPoint], width: f32) {
    ui.label(RichText::new(title).color(LABEL).size(13.0));
    if series.is_empty() {
        ui.label(RichText::new("Pas de données").color(DIM).size(12.0));
        ui.add_space(8.0);
        return;
    }
    let points: PlotPoints<'_> = series.iter().map(|p| [p.t, p.v]).collect();
    let line = Line::new(title, points).color(PLOT_LINE).width(1.5);
    // Légèrement plus étroit que la colonne pour laisser voir l'axe Y droit / ticks.
    let plot_w = (width - 8.0).max(120.0);
    let plot_id = ui.make_persistent_id(("aurora-plot", title));
    let response = Plot::new(title)
        .id(plot_id)
        .width(plot_w)
        .height(110.0)
        .allow_zoom(true)
        .allow_drag(true)
        .allow_scroll(false)
        .x_axis_formatter(|mark, _range| format_axis_time(mark.value))
        .label_formatter(|pos| match pos {
            HoverPosition::NearDataPoint { position, .. }
            | HoverPosition::Elsewhere { position } => Some(format!(
                "{}\n{:.2}",
                format_axis_time(position.x),
                position.y
            )),
        })
        .show(ui, |plot_ui| {
            plot_ui.line(line);
        });
    if response.response.hovered() {
        apply_plot_keys(ui, plot_id, response.response.rect);
    }
    ui.add_space(8.0);
}

fn apply_plot_keys(ui: &egui::Ui, plot_id: egui::Id, rect: egui::Rect) {
    let keys = view_keys::read(ui);
    if !keys.any() {
        return;
    }
    let Some(mut mem) = PlotMemory::load(ui.ctx(), plot_id) else {
        return;
    };
    let mut bounds = *mem.bounds();
    if !bounds.is_valid() {
        return;
    }
    let factor = keys.zoom_factor() as f32;
    if (factor - 1.0).abs() > 1.0e-6 {
        let center = PlotPoint::new(
            (bounds.min()[0] + bounds.max()[0]) * 0.5,
            (bounds.min()[1] + bounds.max()[1]) * 0.5,
        );
        bounds.zoom(egui::vec2(factor, factor), center);
    }
    let plot_zoom = plot_key_zoom(ui.ctx(), plot_id, bounds.width());
    let delta = keys.pan_px_at(plot_zoom);
    let width_px = f64::from(rect.width()).max(1.0);
    let height_px = f64::from(rect.height()).max(1.0);
    // Caméra à gauche : les bornes X reculent, comme un glisser vers la droite.
    bounds.translate((
        -f64::from(delta.x) / width_px * bounds.width(),
        f64::from(delta.y) / height_px * bounds.height(),
    ));
    mem.set_bounds(bounds);
    mem.auto_bounds = false.into();
    mem.store(ui.ctx(), plot_id);
}

/// Zoom du graphique : largeur d'ouverture / largeur courante.
fn plot_key_zoom(ctx: &egui::Context, plot_id: egui::Id, width: f64) -> f64 {
    let id = plot_id.with("open-width");
    let opening = ctx.data_mut(|data| {
        let w = width.max(1.0e-9);
        let stored = data.get_temp::<f64>(id).unwrap_or(0.0);
        let opening = stored.max(w);
        data.insert_temp(id, opening);
        opening
    });
    (opening / width.max(1.0e-9)).max(1.0)
}

fn format_axis_time(unix: f64) -> String {
    Utc.timestamp_opt(unix as i64, 0)
        .single()
        .map(|d| d.with_timezone(&Local).format("%d/%m %Hh").to_string())
        .unwrap_or_default()
}
