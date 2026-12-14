// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-12        *
// ***************************************************
//! Bandeau d'animation et de date/heure partagé par les vues Planètes et Lune.

use std::time::{Duration, Instant};

use chrono::{DateTime, Datelike, Duration as DateDuration, Local, NaiveDate, Timelike};

use crate::state::{self, Observation, Playback, StepUnit};

/// Hauteur réservée sous le ciel pour le bandeau.
pub const RESERVE_H: f32 = 84.0;
const STEP_EVERY: Duration = Duration::from_millis(700);

const FILL: egui::Color32 = egui::Color32::from_rgb(4, 10, 28);
const EDGE: egui::Color32 = egui::Color32::from_rgb(30, 150, 60);
const TITLE: egui::Color32 = egui::Color32::from_rgb(40, 220, 80);
const LABEL: egui::Color32 = egui::Color32::from_rgb(220, 228, 236);
const MUTED: egui::Color32 = egui::Color32::from_rgb(150, 160, 175);
const PILL: egui::Color32 = egui::Color32::from_rgb(16, 28, 52);
const PILL_ON: egui::Color32 = egui::Color32::from_rgb(40, 220, 80);
const PILL_ON_TEXT: egui::Color32 = egui::Color32::from_rgb(8, 16, 28);
const DAY_HEADERS: [&str; 7] = ["lu", "ma", "me", "je", "ve", "sa", "di"];

#[derive(Clone)]
struct CalendarUi {
    open: bool,
    year: i32,
    month: u32,
    /// Brouillon du champ `AAAA-MM-JJ`.
    draft: String,
    /// Demande le focus clavier sur le champ à l'ouverture.
    focus_draft: bool,
    /// Dernière validation du brouillon a échoué.
    draft_invalid: bool,
}

impl CalendarUi {
    fn from_when(when: DateTime<Local>) -> Self {
        Self {
            open: false,
            year: when.year(),
            month: when.month(),
            draft: format_iso_date(when),
            focus_draft: false,
            draft_invalid: false,
        }
    }

    fn open_at(&mut self, when: DateTime<Local>) {
        self.open = true;
        self.year = when.year();
        self.month = when.month();
        self.draft = format_iso_date(when);
        self.focus_draft = true;
        self.draft_invalid = false;
    }
}

fn format_iso_date(when: DateTime<Local>) -> String {
    format!("{:04}-{:02}-{:02}", when.year(), when.month(), when.day())
}

/// Accepte `AAAA-MM-JJ` (zéros optionnels pour mois/jour ; année négative OK, ex. `-43-5-24`).
fn parse_iso_date(text: &str) -> Option<(i32, u32, u32)> {
    let text = text.trim();
    // Années négatives : le premier `-` est le signe, pas un séparateur.
    let (year_str, rest) = if let Some(rest) = text.strip_prefix('-') {
        let (y, r) = rest.split_once('-')?;
        (format!("-{y}"), r)
    } else {
        let (y, r) = text.split_once('-')?;
        (y.to_owned(), r)
    };
    let (month_str, day_str) = rest.split_once('-')?;
    if day_str.contains('-') {
        return None;
    }
    let year: i32 = year_str.parse().ok()?;
    let month: u32 = month_str.parse().ok()?;
    let day: u32 = day_str.parse().ok()?;
    if !(state::YEAR_MIN..=state::YEAR_MAX).contains(&year) {
        return None;
    }
    if !(1..=12).contains(&month) {
        return None;
    }
    let max_day = state::days_in_month(year, month);
    if !(1..=max_day).contains(&day) {
        return None;
    }
    NaiveDate::from_ymd_opt(year, month, day)?;
    Some((year, month, day))
}

/// Avance la date si le pas est dû, puis redemande une image.
pub fn tick(ctx: &egui::Context, observation: &mut Observation) {
    if observation.playback == Playback::Stopped {
        return;
    }
    if observation.waiting_for_image {
        ctx.request_repaint_after(Duration::from_millis(40));
        return;
    }
    let now = Instant::now();
    if let Some(due) = observation.next_step {
        if now < due {
            ctx.request_repaint_after(due.saturating_duration_since(now));
            return;
        }
    }
    if apply_step(observation) {
        observation.next_step = Some(now + STEP_EVERY);
        ctx.request_repaint();
        ctx.request_repaint_after(STEP_EVERY);
    }
}

/// Un pas dans le sens en cours. `false` aux bornes d'année : la lecture s'arrête.
pub fn apply_step(observation: &mut Observation) -> bool {
    let backward = observation.playback == Playback::Backward;
    match step_time(
        observation.when,
        observation.step_amount,
        observation.step_unit,
        backward,
    ) {
        Some(next) => {
            observation.when = next;
            true
        }
        None => {
            observation.playback = Playback::Stopped;
            observation.next_step = None;
            false
        }
    }
}

/// Pas civil. Pour jours/mois/années, l'heure et la minute restent.
/// `None` si l'année sort de YEAR_MIN…YEAR_MAX.
pub fn step_time(
    when: DateTime<Local>,
    amount: i32,
    unit: StepUnit,
    backward: bool,
) -> Option<DateTime<Local>> {
    let amount = amount.clamp(1, unit.max_amount());
    let delta = if backward { -amount } else { amount };
    if unit == StepUnit::Seconds {
        let next = when.checked_add_signed(DateDuration::seconds(i64::from(delta)))?;
        if !(state::YEAR_MIN..=state::YEAR_MAX).contains(&next.year()) {
            return None;
        }
        return Some(state::truncate_second(next));
    }
    if unit == StepUnit::Minutes {
        let next = when.checked_add_signed(DateDuration::minutes(i64::from(delta)))?;
        if !(state::YEAR_MIN..=state::YEAR_MAX).contains(&next.year()) {
            return None;
        }
        return Some(state::truncate_minute(next));
    }
    if unit == StepUnit::Hours {
        let next = when.checked_add_signed(DateDuration::hours(i64::from(delta)))?;
        if !(state::YEAR_MIN..=state::YEAR_MAX).contains(&next.year()) {
            return None;
        }
        return Some(state::truncate_minute(next));
    }
    let (year, month, day) = match unit {
        StepUnit::Seconds | StepUnit::Minutes | StepUnit::Hours => unreachable!(),
        StepUnit::Days => {
            let date = when
                .date_naive()
                .checked_add_signed(DateDuration::days(i64::from(delta)))?;
            (date.year(), date.month(), date.day())
        }
        StepUnit::Months => {
            let (year, month) = shift_months(when.year(), when.month(), delta)?;
            (year, month, when.day())
        }
        StepUnit::Years => {
            let year = when.year().checked_add(delta)?;
            (year, when.month(), when.day())
        }
    };
    if !(state::YEAR_MIN..=state::YEAR_MAX).contains(&year) {
        return None;
    }
    Some(state::with_civil(
        when,
        year,
        month,
        day,
        when.hour(),
        when.minute(),
    ))
}

fn shift_months(year: i32, month: u32, delta: i32) -> Option<(i32, u32)> {
    let index = i32::try_from(month).ok()? - 1 + delta;
    let year = year.checked_add(index.div_euclid(12))?;
    let month = u32::try_from(index.rem_euclid(12)).ok()? + 1;
    Some((year, month))
}

pub fn content_rect(full: egui::Rect) -> egui::Rect {
    egui::Rect::from_min_max(
        full.min,
        egui::pos2(full.right(), full.bottom() - RESERVE_H),
    )
}

/// Bandeau en bas de `full`. Le ciel utile est [`content_rect`].
pub fn bar(ui: &mut egui::Ui, observation: &mut Observation, full: egui::Rect) {
    bar_impl(ui, observation, full, false);
}

/// Comme [`bar`], avec les secondes dans le saut. Réservé à Suivi Satellites (Terre).
pub fn bar_with_seconds(ui: &mut egui::Ui, observation: &mut Observation, full: egui::Rect) {
    bar_impl(ui, observation, full, true);
}

fn bar_impl(ui: &mut egui::Ui, observation: &mut Observation, full: egui::Rect, with_seconds: bool) {
    let rect = egui::Rect::from_min_max(
        egui::pos2(full.left() + 12.0, full.bottom() - RESERVE_H + 6.0),
        egui::pos2(full.right() - 12.0, full.bottom() - 8.0),
    );
    ui.painter().rect(
        rect,
        10.0,
        FILL,
        egui::Stroke::new(1.0, EDGE),
        egui::StrokeKind::Inside,
    );

    let inner = rect.shrink2(egui::vec2(14.0, 6.0));
    const DATE_BLOCK_W: f32 = 560.0;
    let split = (inner.right() - DATE_BLOCK_W).max(inner.left() + 620.0);
    let left_rect = egui::Rect::from_min_max(inner.min, egui::pos2(split - 12.0, inner.bottom()));
    let right_rect = egui::Rect::from_min_max(egui::pos2(split, inner.top()), inner.max);

    let mut left = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(left_rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center))
            .id_salt("animation-bar-left"),
    );
    left.spacing_mut().item_spacing.x = 8.0;
    left.label(egui::RichText::new("Animation").size(16.0).color(TITLE));
    left.add_space(10.0);

    if pill(
        &mut left,
        "Reculer",
        observation.playback == Playback::Backward,
    )
    .clicked()
    {
        start(observation, Playback::Backward, left.ctx());
    }
    if pill(&mut left, "- 1 fois", false).clicked() {
        once(observation, true);
        left.ctx().request_repaint();
    }
    if pill(
        &mut left,
        "Lecture",
        observation.playback == Playback::Forward,
    )
    .clicked()
    {
        start(observation, Playback::Forward, left.ctx());
    }
    if pill(&mut left, "+ 1 fois", false).clicked() {
        once(observation, false);
        left.ctx().request_repaint();
    }
    if pill(&mut left, "Arrêt", false).clicked() {
        observation.playback = Playback::Stopped;
        observation.next_step = None;
    }

    left.add_space(18.0);
    left.label(egui::RichText::new("Saut").color(LABEL));
    let max_amount = observation.step_unit.max_amount();
    observation.step_amount = observation.step_amount.clamp(1, max_amount);
    left.add(
        egui::DragValue::new(&mut observation.step_amount)
            .range(1..=max_amount)
            .speed(0.25),
    );
    let mut unit = observation.step_unit;
        egui::ComboBox::from_id_salt("animation-step-unit")
            .selected_text(unit.label())
            .width(108.0)
            .show_ui(&mut left, |ui| {
                if with_seconds {
                    ui.selectable_value(&mut unit, StepUnit::Seconds, StepUnit::Seconds.label());
                }
                ui.selectable_value(&mut unit, StepUnit::Minutes, StepUnit::Minutes.label());
                ui.selectable_value(&mut unit, StepUnit::Hours, StepUnit::Hours.label());
                ui.selectable_value(&mut unit, StepUnit::Days, StepUnit::Days.label());
                ui.selectable_value(&mut unit, StepUnit::Months, StepUnit::Months.label());
                ui.selectable_value(&mut unit, StepUnit::Years, StepUnit::Years.label());
            });
    if unit != observation.step_unit {
        observation.step_unit = unit;
        observation.step_amount = observation.step_amount.clamp(1, unit.max_amount());
    }

    let mut right = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(right_rect)
            .layout(egui::Layout::right_to_left(egui::Align::Center))
            .id_salt("animation-bar-right"),
    );
    right.spacing_mut().item_spacing.x = 8.0;
    // RTL : résumé → Maintenant → Minute/Heure → Date (affichage LTR).
    date_summary(&mut right, observation, CalendarPlacement::Above);
    right.add_space(10.0);
    now_button(&mut right, observation);
    time_fields_rtl(&mut right, observation);
    right.add_space(10.0);
    right.label(egui::RichText::new("Date").size(16.0).color(TITLE));
}

/// Contrôles date/heure de l'horloge commune (sans animation), pour l'en-tête Éphémérides.
pub fn date_controls(ui: &mut egui::Ui, observation: &mut Observation) {
    // Largeur fixe (assez pour mois longs + UTC) : un Frame dans un parent RTL
    // s'étirait sur toute la largeur disponible.
    const WIDTH: f32 = 780.0;
    const HEIGHT: f32 = 52.0;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(WIDTH, HEIGHT), egui::Sense::hover());
    ui.painter().rect(
        rect,
        10.0,
        FILL,
        egui::Stroke::new(1.0, EDGE),
        egui::StrokeKind::Inside,
    );

    let inner = rect.shrink2(egui::vec2(12.0, 4.0));
    let mut row = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(inner)
            .layout(egui::Layout::left_to_right(egui::Align::Center))
            .id_salt("ephemerides-date-controls"),
    );
    row.spacing_mut().item_spacing.x = 8.0;
    row.label(egui::RichText::new("Date").size(16.0).color(TITLE));
    row.add_space(4.0);
    time_fields_ltr(&mut row, observation);
    row.add_space(4.0);
    now_button(&mut row, observation);
    row.add_space(6.0);
    date_summary(&mut row, observation, CalendarPlacement::Below);
}

#[derive(Clone, Copy)]
enum CalendarPlacement {
    /// Bandeau bas : calendrier au-dessus du résumé.
    Above,
    /// En-tête haut : calendrier sous le résumé.
    Below,
}

fn now_button(ui: &mut egui::Ui, observation: &mut Observation) {
    if ui
        .add(
            egui::Button::new(egui::RichText::new("Maintenant").color(LABEL).size(14.0))
                .fill(PILL)
                .corner_radius(8.0)
                .min_size(egui::vec2(110.0, 32.0)),
        )
        .clicked()
    {
        observation.when = state::truncate_minute(Local::now());
    }
}

fn apply_time_fields(observation: &mut Observation, hour: u32, minute: u32, before: (u32, u32)) {
    if (hour, minute) != before {
        observation.when = state::with_civil(
            observation.when,
            observation.when.year(),
            observation.when.month(),
            observation.when.day(),
            hour,
            minute,
        );
    }
}

fn time_fields_ltr(ui: &mut egui::Ui, observation: &mut Observation) {
    let mut hour = observation.when.hour();
    let mut minute = observation.when.minute();
    let before = (hour, minute);

    ui.label(egui::RichText::new("Heure").color(LABEL));
    ui.add(egui::DragValue::new(&mut hour).range(0u32..=23).speed(0.2));
    ui.add_space(8.0);
    ui.label(egui::RichText::new("Minute").color(LABEL));
    ui.add(
        egui::DragValue::new(&mut minute)
            .range(0u32..=59)
            .speed(0.2),
    );

    apply_time_fields(observation, hour, minute, before);
}

fn time_fields_rtl(ui: &mut egui::Ui, observation: &mut Observation) {
    let mut hour = observation.when.hour();
    let mut minute = observation.when.minute();
    let before = (hour, minute);

    // Ordre d'ajout RTL → affichage LTR : Heure | valeur | Minute | valeur.
    ui.add(
        egui::DragValue::new(&mut minute)
            .range(0u32..=59)
            .speed(0.2),
    );
    ui.label(egui::RichText::new("Minute").color(LABEL));
    ui.add_space(8.0);
    ui.add(egui::DragValue::new(&mut hour).range(0u32..=23).speed(0.2));
    ui.label(egui::RichText::new("Heure").color(LABEL));

    apply_time_fields(observation, hour, minute, before);
}

fn date_summary(
    ui: &mut egui::Ui,
    observation: &mut Observation,
    placement: CalendarPlacement,
) {
    let cal_id = ui.make_persistent_id("animation-calendar");
    let mut cal = ui.ctx().data_mut(|data| {
        data.get_persisted::<CalendarUi>(cal_id)
            .unwrap_or_else(|| CalendarUi::from_when(observation.when))
    });

    let local = state::format_local(observation.when);
    let utc = format!(
        "Heure locale  ·  UTC : {}",
        state::format_utc(observation.when)
    );
    let local_font = egui::FontId::proportional(18.0);
    let utc_font = egui::FontId::proportional(12.0);
    let local_galley = ui.painter().layout_no_wrap(local, local_font, TITLE);
    let utc_galley = ui.painter().layout_no_wrap(utc, utc_font, MUTED);
    let desired = egui::vec2(
        local_galley.size().x.max(utc_galley.size().x) + 4.0,
        48.0,
    );
    let (rect, mut response) = ui.allocate_exact_size(desired, egui::Sense::click());
    response = response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text("Double-cliquez pour changer la date");

    let painter = ui.painter_at(rect);
    painter.galley(
        egui::pos2(rect.right() - local_galley.size().x, rect.top() + 4.0),
        local_galley,
        TITLE,
    );
    painter.galley(
        egui::pos2(rect.right() - utc_galley.size().x, rect.top() + 26.0),
        utc_galley,
        MUTED,
    );

    if response.double_clicked() {
        if cal.open {
            cal.open = false;
        } else {
            cal.open_at(observation.when);
        }
    }

    if cal.open {
        calendar_popup(ui, &response, observation, &mut cal, placement);
    }

    ui.ctx().data_mut(|data| data.insert_persisted(cal_id, cal));
}

fn calendar_popup(
    ui: &mut egui::Ui,
    anchor: &egui::Response,
    observation: &mut Observation,
    cal: &mut CalendarUi,
    placement: CalendarPlacement,
) {
    let popup_id = ui.make_persistent_id("animation-calendar-popup");
    let draft_id = ui.make_persistent_id("animation-calendar-draft");
    let mut close = false;
    let mut picked: Option<u32> = None;
    let mut nav = 0i32;
    let mut apply_draft = false;

    let (pos, pivot) = match placement {
        CalendarPlacement::Above => (
            egui::pos2(anchor.rect.right() - 260.0, anchor.rect.top() - 8.0),
            egui::Align2::LEFT_BOTTOM,
        ),
        CalendarPlacement::Below => (
            egui::pos2(anchor.rect.right() - 260.0, anchor.rect.bottom() + 8.0),
            egui::Align2::LEFT_TOP,
        ),
    };

    let area = egui::Area::new(popup_id)
        .order(egui::Order::Foreground)
        .fixed_pos(pos)
        .pivot(pivot)
        .constrain(true)
        .show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style())
                .fill(FILL)
                .stroke(egui::Stroke::new(1.0, EDGE))
                .corner_radius(8.0)
                .inner_margin(10.0)
                .show(ui, |ui| {
                    // Taille fixe : grille 6 semaines + saisie ISO, sinon ▶
                    // bouge et on clique à côté en naviguant rapidement.
                    ui.set_min_size(egui::vec2(240.0, 244.0));
                    ui.set_max_size(egui::vec2(240.0, 244.0));

                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        let edit = egui::TextEdit::singleline(&mut cal.draft)
                            .id(draft_id)
                            .desired_width(168.0)
                            .hint_text("AAAA-MM-JJ")
                            .font(egui::TextStyle::Monospace)
                            .text_color(if cal.draft_invalid {
                                egui::Color32::from_rgb(255, 120, 100)
                            } else {
                                LABEL
                            });
                        let response = ui.add(edit);
                        if cal.focus_draft {
                            response.request_focus();
                            cal.focus_draft = false;
                        }
                        if response.changed() {
                            cal.draft_invalid = false;
                        }
                        if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            apply_draft = true;
                        }
                        if ui
                            .add_sized(
                                egui::vec2(52.0, 22.0),
                                egui::Button::new(
                                    egui::RichText::new("OK").size(13.0).color(LABEL),
                                )
                                .fill(PILL),
                            )
                            .clicked()
                        {
                            apply_draft = true;
                        }
                    });
                    if cal.draft_invalid {
                        ui.label(
                            egui::RichText::new(format!(
                                "Date invalide ({}–{})",
                                state::YEAR_MIN,
                                state::YEAR_MAX
                            ))
                            .size(11.0)
                            .color(egui::Color32::from_rgb(255, 120, 100)),
                        );
                    } else {
                        ui.label(
                            egui::RichText::new("Saisie directe · Entrée pour valider")
                                .size(11.0)
                                .color(MUTED),
                        );
                    }

                    ui.add_space(4.0);
                    let title = format!(
                        "{} {}",
                        state::MONTHS[(cal.month as usize).saturating_sub(1)],
                        cal.year
                    );
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        if ui
                            .add_sized(egui::vec2(28.0, 22.0), egui::Button::new("◀"))
                            .clicked()
                        {
                            nav = -1;
                        }
                        ui.allocate_ui_with_layout(
                            egui::vec2(176.0, 22.0),
                            egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                            |ui| {
                                ui.label(egui::RichText::new(title).color(TITLE).size(15.0));
                            },
                        );
                        if ui
                            .add_sized(egui::vec2(28.0, 22.0), egui::Button::new("▶"))
                            .clicked()
                        {
                            nav = 1;
                        }
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        for name in DAY_HEADERS {
                            ui.allocate_ui_with_layout(
                                egui::vec2(28.0, 18.0),
                                egui::Layout::centered_and_justified(egui::Direction::TopDown),
                                |ui| {
                                    ui.label(egui::RichText::new(name).size(11.0).color(MUTED));
                                },
                            );
                        }
                    });

                    let days = state::days_in_month(cal.year, cal.month);
                    let offset = NaiveDate::from_ymd_opt(cal.year, cal.month, 1)
                        .map(|d| d.weekday().num_days_from_monday() as usize)
                        .unwrap_or(0);
                    let selected = observation.when.year() == cal.year
                        && observation.when.month() == cal.month;
                    let selected_day = observation.when.day();

                    let mut day: u32 = 1;
                    for row in 0..6 {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            for col in 0..7 {
                                let cell = egui::vec2(28.0, 24.0);
                                let empty = (row == 0 && col < offset) || day > days;
                                if empty {
                                    ui.allocate_exact_size(cell, egui::Sense::hover());
                                    continue;
                                }
                                let this_day = day;
                                day += 1;
                                let active = selected && this_day == selected_day;
                                let text = egui::RichText::new(format!("{this_day}"))
                                    .size(13.0)
                                    .color(if active { PILL_ON_TEXT } else { LABEL });
                                let button = egui::Button::new(text)
                                    .fill(if active { PILL_ON } else { PILL })
                                    .corner_radius(4.0)
                                    .min_size(cell);
                                if ui.add(button).clicked() {
                                    picked = Some(this_day);
                                }
                            }
                        });
                    }
                });
        });

    if apply_draft {
        match parse_iso_date(&cal.draft) {
            Some((year, month, day)) => {
                observation.when = state::with_civil(
                    observation.when,
                    year,
                    month,
                    day,
                    observation.when.hour(),
                    observation.when.minute(),
                );
                cal.year = year;
                cal.month = month;
                cal.draft = format_iso_date(observation.when);
                cal.draft_invalid = false;
                close = true;
            }
            None => {
                cal.draft_invalid = true;
            }
        }
    } else if nav != 0 {
        if let Some((year, month)) = shift_months(cal.year, cal.month, nav) {
            if (state::YEAR_MIN..=state::YEAR_MAX).contains(&year) {
                cal.year = year;
                cal.month = month;
            }
        }
        // Ne pas fermer sur le clic de navigation (même s'il tombe juste
        // hors du rect le temps d'un recalcul).
        close = false;
    } else if let Some(day) = picked {
        observation.when = state::with_civil(
            observation.when,
            cal.year,
            cal.month,
            day,
            observation.when.hour(),
            observation.when.minute(),
        );
        close = true;
    } else {
        let clicked_elsewhere = ui.ctx().input(|i| {
            i.pointer.any_click()
                && i.pointer.interact_pos().is_some_and(|pos| {
                    !area.response.rect.contains(pos) && !anchor.rect.contains(pos)
                })
        });
        if clicked_elsewhere {
            close = true;
        }
    }

    if close {
        cal.open = false;
    }
}

/// Bandeau d'animation pour la popup Éphémérides : Reculer / ±1 / Lecture / Arrêt,
/// saut limité à Secondes, Minutes ou Heures.
pub fn event_bar(ui: &mut egui::Ui, observation: &mut Observation) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.label(egui::RichText::new("Animation").size(15.0).color(TITLE));
        if pill(ui, "Reculer", observation.playback == Playback::Backward).clicked() {
            start(observation, Playback::Backward, ui.ctx());
        }
        if pill(ui, "- 1 fois", false).clicked() {
            once(observation, true);
            ui.ctx().request_repaint();
        }
        if pill(ui, "Lecture", observation.playback == Playback::Forward).clicked() {
            start(observation, Playback::Forward, ui.ctx());
        }
        if pill(ui, "+ 1 fois", false).clicked() {
            once(observation, false);
            ui.ctx().request_repaint();
        }
        if pill(ui, "Arrêt", false).clicked() {
            observation.playback = Playback::Stopped;
            observation.next_step = None;
        }
        ui.add_space(12.0);
        ui.label(egui::RichText::new("Saut").color(LABEL));
        if !matches!(
            observation.step_unit,
            StepUnit::Seconds | StepUnit::Minutes | StepUnit::Hours
        ) {
            observation.step_unit = StepUnit::Minutes;
            observation.step_amount = 1;
        }
        let max_amount = observation.step_unit.max_amount();
        observation.step_amount = observation.step_amount.clamp(1, max_amount);
        ui.add(
            egui::DragValue::new(&mut observation.step_amount)
                .range(1..=max_amount)
                .speed(0.25),
        );
        let mut unit = observation.step_unit;
        egui::ComboBox::from_id_salt("ephemerides-event-step-unit")
            .selected_text(unit.label())
            .width(100.0)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut unit, StepUnit::Seconds, StepUnit::Seconds.label());
                ui.selectable_value(&mut unit, StepUnit::Minutes, StepUnit::Minutes.label());
                ui.selectable_value(&mut unit, StepUnit::Hours, StepUnit::Hours.label());
            });
        if unit != observation.step_unit {
            observation.step_unit = unit;
            observation.step_amount = observation.step_amount.clamp(1, unit.max_amount());
        }
    });
    ui.add_space(4.0);
    ui.label(
        egui::RichText::new(format!(
            "{}   ·   UTC {}",
            state::format_local_hms(observation.when),
            state::format_utc_hms(observation.when)
        ))
        .color(MUTED)
        .size(13.0),
    );
}

/// Un seul pas (avant ou arrière), sans lancer la lecture.
pub fn once(observation: &mut Observation, backward: bool) {
    observation.playback = Playback::Stopped;
    observation.next_step = None;
    if let Some(next) = step_time(
        observation.when,
        observation.step_amount,
        observation.step_unit,
        backward,
    ) {
        observation.when = next;
    }
}

pub fn start(observation: &mut Observation, playback: Playback, ctx: &egui::Context) {
    if observation.playback == playback {
        return;
    }
    observation.playback = playback;
    observation.next_step = Some(Instant::now());
    ctx.request_repaint();
}

fn pill(ui: &mut egui::Ui, text: &str, active: bool) -> egui::Response {
    let (fill, color) = if active {
        (PILL_ON, PILL_ON_TEXT)
    } else {
        (PILL, LABEL)
    };
    ui.add(
        egui::Button::new(egui::RichText::new(text).color(color).size(14.0))
            .fill(fill)
            .corner_radius(8.0)
            .min_size(egui::vec2(98.0, 32.0)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{NaiveDate, TimeZone};

    fn at(year: i32, month: u32, day: u32) -> DateTime<Local> {
        Local
            .with_ymd_and_hms(year, month, day, 14, 30, 0)
            .single()
            .unwrap_or_else(|| {
                NaiveDate::from_ymd_opt(year, month, day)
                    .unwrap()
                    .and_hms_opt(14, 30, 0)
                    .unwrap()
                    .and_local_timezone(Local)
                    .earliest()
                    .unwrap()
            })
    }

    #[test]
    fn five_days_keeps_the_clock() {
        let next = step_time(at(2026, 3, 10), 5, StepUnit::Days, false).unwrap();
        assert_eq!(next.year(), 2026);
        assert_eq!(next.month(), 3);
        assert_eq!(next.day(), 15);
        assert_eq!(next.hour(), 14);
        assert_eq!(next.minute(), 30);
    }

    #[test]
    fn fifteen_minutes_forward() {
        let next = step_time(at(2026, 3, 10), 15, StepUnit::Minutes, false).unwrap();
        assert_eq!(next.hour(), 14);
        assert_eq!(next.minute(), 45);
    }

    #[test]
    fn ten_seconds_forward() {
        use chrono::Timelike;
        let next = step_time(at(2026, 3, 10), 10, StepUnit::Seconds, false).unwrap();
        assert_eq!((next.hour(), next.minute(), next.second()), (14, 30, 10));
    }

    #[test]
    fn three_hours_forward_and_back() {
        let next = step_time(at(2026, 3, 10), 3, StepUnit::Hours, false).unwrap();
        assert_eq!((next.year(), next.month(), next.day()), (2026, 3, 10));
        assert_eq!((next.hour(), next.minute()), (17, 30));
        let back = step_time(next, 3, StepUnit::Hours, true).unwrap();
        assert_eq!((back.hour(), back.minute()), (14, 30));
    }

    #[test]
    fn hours_can_cross_midnight() {
        let next = step_time(at(2026, 3, 10), 12, StepUnit::Hours, false).unwrap();
        assert_eq!((next.year(), next.month(), next.day()), (2026, 3, 11));
        assert_eq!((next.hour(), next.minute()), (2, 30));
    }

    #[test]
    fn january_31_plus_one_month_lands_on_the_last_day_of_february() {
        let next = step_time(at(2026, 1, 31), 1, StepUnit::Months, false).unwrap();
        assert_eq!((next.year(), next.month(), next.day()), (2026, 2, 28));
        assert_eq!(next.hour(), 14);
    }

    #[test]
    fn playback_stops_at_year_2500() {
        let mut observation = Observation::new();
        observation.when = at(2500, 12, 31);
        observation.playback = Playback::Forward;
        observation.step_amount = 1;
        observation.step_unit = StepUnit::Days;
        assert!(!apply_step(&mut observation));
        assert_eq!(observation.playback, Playback::Stopped);
        assert!(observation.next_step.is_none());
        assert_eq!(observation.when.year(), 2500);
        assert_eq!(observation.when.day(), 31);
    }

    #[test]
    fn iso_date_accepts_padded_and_unpadded() {
        assert_eq!(parse_iso_date("2020-07-10"), Some((2020, 7, 10)));
        assert_eq!(parse_iso_date("2120-1-5"), Some((2120, 1, 5)));
        assert_eq!(parse_iso_date("  1000-12-31  "), Some((1000, 12, 31)));
        assert_eq!(parse_iso_date("-43-5-24"), Some((-43, 5, 24)));
    }

    #[test]
    fn iso_date_rejects_out_of_range_and_impossible_days() {
        assert_eq!(parse_iso_date("-101-01-01"), None);
        assert_eq!(parse_iso_date("2501-01-01"), None);
        assert_eq!(parse_iso_date("2020-02-30"), None);
        assert_eq!(parse_iso_date("2020/07/10"), None);
        assert_eq!(parse_iso_date("2020-7"), None);
    }
}
