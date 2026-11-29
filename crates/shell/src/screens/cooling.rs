use super::{drag, ui, Action, Modal, SettingsUi};
use iced::widget::{column, container, row, text_input, Space};
use iced::{
    alignment::{Horizontal, Vertical},
    Fill,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Clone, PartialEq)]
struct Curve {
    label: String,
    points: Vec<(i16, u8)>,
}

#[derive(Clone, Deserialize, Serialize, PartialEq)]
struct Response {
    ramp_up: u8,
    ramp_down: u8,
    smoothing: f32,
    min_pwm: u8,
}

#[derive(Clone, PartialEq)]
struct Draft {
    curves: BTreeMap<String, Curve>,
    response: Response,
}

#[derive(Deserialize)]
struct Profile {
    label: String,
    fan_curve: String,
}

#[derive(Deserialize)]
struct WireCurve {
    label: String,
    curve: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireFans {
    fan_curves: BTreeMap<String, WireCurve>,
    factory_fan_curves: BTreeMap<String, WireCurve>,
    fan_settings: Response,
    factory_fan_settings: Response,
    profiles: BTreeMap<String, Profile>,
    active_profile: String,
    current_temp: Option<f32>,
}

pub(super) struct Cooling {
    saved: Draft,
    draft: Draft,
    factory: Draft,
    profiles: BTreeMap<String, Profile>,
    current_temp: Option<f32>,
    pub selected: String,
    pub point: usize,
    pub keyboard_edit: bool,
    pub exact: [String; 2],
    pub name: String,
    stop_original: BTreeMap<String, Vec<(i16, u8)>>,
}

#[derive(Debug, Clone, Copy)]
pub enum FanField {
    Floor,
    RampUp,
    RampDown,
    Smoothing,
    StopTemp,
}

pub(super) fn pwm_percent(pwm: u8) -> u16 {
    (u16::from(pwm) * 100 + 127) / 255
}
fn percent_pwm(percent: u16) -> u8 {
    ((percent.min(100) * 255 + 50) / 100) as u8
}

fn curves(data: BTreeMap<String, WireCurve>) -> Result<BTreeMap<String, Curve>, String> {
    data.into_iter()
        .map(|(name, curve)| {
            let invalid = || {
                format!(
                    "Armada Control returned invalid points for {}.",
                    curve.label
                )
            };
            let mut points = curve
                .curve
                .split(',')
                .map(|pair| {
                    let (temp, pwm) = pair.trim().split_once(':').ok_or_else(invalid)?;
                    let temp = temp.trim().parse::<i16>().map_err(|_| invalid())?;
                    let pwm = pwm.trim().parse::<u8>().map_err(|_| invalid())?;
                    if !(-40..=150).contains(&temp) {
                        return Err(invalid());
                    }
                    Ok((temp, pwm))
                })
                .collect::<Result<Vec<_>, String>>()?;
            points.sort_unstable_by_key(|&(temp, _)| temp);
            if points.windows(2).any(|pair| pair[0].0 == pair[1].0) {
                return Err(invalid());
            }
            Ok((
                name,
                Curve {
                    label: curve.label,
                    points,
                },
            ))
        })
        .collect()
}

impl Cooling {
    pub(super) fn parse(value: Value, previous: Option<&Self>) -> Result<Self, String> {
        let wire: WireFans = serde_json::from_value(value)
            .map_err(|_| "Armada Control returned invalid cooling settings.".to_owned())?;
        let saved = Draft {
            curves: curves(wire.fan_curves)?,
            response: wire.fan_settings,
        };
        let factory = Draft {
            curves: curves(wire.factory_fan_curves)?,
            response: wire.factory_fan_settings,
        };
        let preferred = previous.map(|old| old.selected.as_str()).or_else(|| {
            wire.profiles
                .get(&wire.active_profile)
                .map(|profile| profile.fan_curve.as_str())
        });
        let selected = preferred
            .filter(|key| saved.curves.contains_key(*key))
            .map(str::to_owned)
            .or_else(|| saved.curves.keys().next().cloned())
            .unwrap_or_default();
        let point = previous
            .filter(|old| old.selected == selected)
            .map(|old| old.point)
            .or_else(|| {
                Some(
                    saved
                        .curves
                        .get(&selected)?
                        .points
                        .partition_point(|&(temp, _)| {
                            f32::from(temp) < wire.current_temp.unwrap_or(0.0)
                        }),
                )
            })
            .unwrap_or(0);
        let mut state = Self {
            draft: saved.clone(),
            saved,
            factory,
            profiles: wire.profiles,
            selected,
            point,
            keyboard_edit: false,
            current_temp: wire.current_temp,
            exact: Default::default(),
            name: String::new(),
            stop_original: BTreeMap::new(),
        };
        state.sync_point();
        Ok(state)
    }

    pub(super) fn dirty(&self) -> bool {
        self.saved != self.draft
    }

    pub(super) fn revert(&mut self) {
        self.draft = self.saved.clone();
        self.stop_original.clear();
        if !self.draft.curves.contains_key(&self.selected) {
            self.selected = self.draft.curves.keys().next().cloned().unwrap_or_default();
        }
        self.sync_point();
    }

    pub(super) fn update_temp(&mut self, result: &Value) {
        if result.is_null() || result.is_number() {
            self.current_temp = result.as_f64().map(|value| value as f32);
        }
    }

    pub(super) fn curves_value(&self) -> Value {
        curves_value(&self.draft)
    }

    pub(super) fn confirmed_args(&self) -> [Value; 2] {
        [curves_value(&self.saved), json!(self.saved.response)]
    }

    pub(super) fn args(&self) -> Vec<Value> {
        let mut response = self.draft.response.clone();
        response.min_pwm = self.floor();
        vec![self.curves_value(), json!(response)]
    }

    fn curve(&self) -> Option<&Curve> {
        self.draft.curves.get(&self.selected)
    }
    fn curve_mut(&mut self) -> Option<&mut Curve> {
        self.draft.curves.get_mut(&self.selected)
    }

    pub(super) fn select(&mut self, key: String) {
        if self.draft.curves.contains_key(&key) && key != self.selected {
            self.selected = key;
            self.point = 0;
            self.sync_point();
        }
    }

    pub(super) fn sync_point(&mut self) {
        if let Some(curve) = self.curve() {
            let index = self.point.min(curve.points.len() - 1);
            let (temp, pwm) = curve.points[index];
            self.point = index;
            self.exact = [temp.to_string(), pwm.to_string()];
        }
    }

    pub(super) fn move_point(&mut self, i: usize, temp: i16, pwm: u8) {
        let Some(curve) = self.curve_mut() else {
            return;
        };
        if i >= curve.points.len() {
            return;
        }
        let low = i
            .checked_sub(1)
            .map_or(0, |j| (curve.points[j].0 + 1).max(0));
        let high = curve
            .points
            .get(i + 1)
            .map_or(120, |point| (point.0 - 1).min(120));
        if low <= high {
            curve.points[i] = (temp.clamp(low, high), pwm);
        }
        self.point = i;
        self.sync_point();
    }

    pub(super) fn set_exact(&mut self) -> Result<(), &'static str> {
        let temp = self.exact[0]
            .trim()
            .parse::<i16>()
            .ok()
            .filter(|n| (0..=120).contains(n))
            .ok_or("Enter a temperature between 0 and 120 °C.")?;
        let pwm = self.exact[1]
            .trim()
            .parse::<u8>()
            .map_err(|_| "Enter a PWM value between 0 and 255.")?;
        let i = self.point;
        let Some(curve) = self.curve_mut() else {
            return Ok(());
        };
        if i.checked_sub(1).is_some_and(|i| temp <= curve.points[i].0)
            || curve.points.get(i + 1).is_some_and(|point| temp >= point.0)
        {
            return Err("Temperature must stay between the neighboring points.");
        }
        curve.points[i] = (temp, pwm);
        self.sync_point();
        Ok(())
    }

    pub(super) fn add_point(&mut self) {
        let index = self.point;
        let Some(curve) = self.curve_mut() else {
            return;
        };
        let (temp, pwm) = curve.points[index];
        let Some(new) = (0i16..=120)
            .filter(|n| curve.points.binary_search_by_key(n, |&(t, _)| t).is_err())
            .min_by_key(|&n| ((n - temp).abs(), n < temp))
        else {
            return;
        };
        let i = curve.points.partition_point(|&(t, _)| t < new);
        curve.points.insert(i, (new, pwm));
        self.point = i;
        self.sync_point();
    }

    pub(super) fn remove_point(&mut self) {
        let index = self.point;
        if let Some(curve) = self.curve_mut().filter(|curve| curve.points.len() > 1) {
            curve.points.remove(index);
        }
        self.sync_point();
    }

    pub(super) fn reset_points(&mut self) {
        if let Some(factory) = self.factory.curves.get(&self.selected) {
            if let Some(curve) = self.draft.curves.get_mut(&self.selected) {
                curve.points = factory.points.clone();
            }
            self.stop_original.remove(&self.selected);
        }
        self.sync_point();
    }

    pub(super) fn deletable(&self) -> bool {
        self.draft.curves.len() > 1
            && self.curve().is_some()
            && !self.factory.curves.contains_key(&self.selected)
            && !self
                .profiles
                .values()
                .any(|profile| profile.fan_curve == self.selected)
    }

    pub(super) fn delete(&mut self) {
        if self.deletable() {
            self.draft.curves.remove(&self.selected);
            self.stop_original.remove(&self.selected);
            self.selected = self.draft.curves.keys().next().cloned().unwrap_or_default();
            self.point = 0;
            self.sync_point();
        }
    }

    pub(super) fn copy(&mut self) -> Result<(), &'static str> {
        let label = self.name.trim();
        if label.is_empty()
            || label.chars().count() > 32
            || label
                .chars()
                .any(|ch| !ch.is_ascii_alphanumeric() && ch != ' ' && ch != '_')
        {
            return Err("Use up to 32 letters, numbers, spaces, or underscores.");
        }
        let key = label.to_ascii_lowercase().replace(' ', "_");
        if !key.starts_with(|ch: char| ch.is_ascii_lowercase()) {
            return Err("Start the curve name with a letter.");
        }
        if self.draft.curves.contains_key(&key) {
            return Err("A curve with this name already exists.");
        }
        let curve = Curve {
            label: label.to_owned(),
            points: self
                .curve()
                .ok_or("Select a base curve first.")?
                .points
                .clone(),
        };
        self.draft.curves.insert(key.clone(), curve);
        self.select(key);
        self.name.clear();
        Ok(())
    }

    fn stop_temp(&self) -> Option<i16> {
        self.curve()?
            .points
            .iter()
            .take_while(|&&(_, pwm)| pwm == 0)
            .last()
            .map(|&(temp, _)| temp)
    }

    fn stopped(&self) -> bool {
        self.draft
            .curves
            .values()
            .any(|curve| curve.points[0].1 == 0)
    }

    fn floor(&self) -> u8 {
        if self.stopped() {
            0
        } else {
            self.draft.response.min_pwm
        }
    }

    pub(super) fn toggle_stop(&mut self) {
        if self.stop_temp().is_some() {
            let restored = self.stop_original.remove(&self.selected);
            let fallback = self.factory.response.min_pwm.max(51);
            if let Some(curve) = self.curve_mut() {
                curve.points = restored.unwrap_or_else(|| restored_points(&curve.points, fallback));
            }
            if !self.stopped() && self.draft.response.min_pwm == 0 {
                self.draft.response.min_pwm = self.factory.response.min_pwm;
            }
            self.sync_point();
        } else {
            self.set_field(FanField::StopTemp, 50);
        }
    }

    pub(super) fn lower_floor(&mut self) {
        if let Some(minimum) = self
            .curve()
            .and_then(|curve| curve.points.iter().map(|p| p.1).min())
        {
            self.draft.response.min_pwm = self.draft.response.min_pwm.min(minimum);
        }
    }

    pub(super) fn set_field(&mut self, field: FanField, value: u16) {
        match field {
            FanField::Floor => self.draft.response.min_pwm = percent_pwm(value),
            FanField::RampUp => self.draft.response.ramp_up = value.clamp(1, 255) as u8,
            FanField::RampDown => self.draft.response.ramp_down = value.clamp(1, 255) as u8,
            FanField::Smoothing => self.draft.response.smoothing = f32::from(value.min(99)) / 100.0,
            FanField::StopTemp => {
                let Some(curve) = self.curve() else {
                    return;
                };
                let base = self
                    .stop_original
                    .get(&self.selected)
                    .cloned()
                    .unwrap_or_else(|| {
                        restored_points(&curve.points, self.factory.response.min_pwm.max(51))
                    });
                let temp = value.min(119) as i16;
                let mut points = base
                    .iter()
                    .filter(|&&(t, _)| t < temp)
                    .map(|&(t, _)| (t, 0))
                    .collect::<Vec<_>>();
                points.push((temp, 0));
                points.extend(base.iter().filter(|&&(t, _)| t > temp));
                if points.last().is_some_and(|&(_, pwm)| pwm == 0) && points.last().unwrap().0 < 120
                {
                    points.push(((temp + 10).min(120), base.last().map_or(51, |p| p.1).max(1)));
                }
                self.stop_original.insert(self.selected.clone(), base);
                if let Some(curve) = self.curve_mut() {
                    curve.points = points;
                }
                self.sync_point();
            }
        }
    }
}

fn curves_value(draft: &Draft) -> Value {
    let curves = draft
        .curves
        .iter()
        .map(|(key, curve)| {
            let points = curve
                .points
                .iter()
                .map(|(temp, pwm)| format!("{temp}:{pwm}"))
                .collect::<Vec<_>>()
                .join(",");
            (key.clone(), json!({"label": curve.label, "curve": points}))
        })
        .collect::<serde_json::Map<_, _>>();
    Value::Object(curves)
}

fn restored_points(points: &[(i16, u8)], fallback: u8) -> Vec<(i16, u8)> {
    let restore = points
        .iter()
        .find(|&&(_, pwm)| pwm > 0)
        .map_or(fallback, |&(_, pwm)| pwm);
    let leading = points.iter().take_while(|&&(_, pwm)| pwm == 0).count();
    points
        .iter()
        .enumerate()
        .map(|(i, &(temp, pwm))| (temp, if i < leading { restore } else { pwm }))
        .collect()
}

pub(super) fn view(settings: &SettingsUi) -> ui::Ui<'_> {
    let Some(state) = &settings.cooling else {
        return if settings.busy() {
            ui::muted("Reading fan curves…").into()
        } else {
            column![
                ui::empty(
                    "Cooling unavailable",
                    "Armada Control did not report fan curves."
                ),
                ui::action("Try again", Some(Action::Reload))
            ]
            .spacing(16)
            .into()
        };
    };
    let temp = state
        .current_temp
        .map_or_else(|| "Unavailable".to_owned(), |t| format!("{t:.0} °C"));
    let mut body = column![ui::entry(
        ui::Icon::Temperature,
        "Current temperature",
        temp,
        None
    )];
    if let Some(curve) = state.curve() {
        let used = state
            .profiles
            .values()
            .filter(|profile| profile.fan_curve == state.selected)
            .map(|profile| profile.label.as_str())
            .collect::<Vec<_>>();
        body = body
            .push(ui::entry(
                ui::Icon::Fan,
                "Fan curve",
                &curve.label,
                Some(Action::Show(Modal::FanCurves)),
            ))
            .push(ui::note(if used.is_empty() {
                "Not assigned to a power profile".to_owned()
            } else {
                format!("Used by {}", used.join(", "))
            }))
            .push(ui::entry(
                ui::Icon::Sliders,
                "Edit fan curve",
                "Full screen",
                Some(Action::OpenFan),
            ))
            .push(ui::entry(
                ui::Icon::Gauge,
                "Fan response",
                "Shared across profiles",
                Some(Action::Show(Modal::FanOptions)),
            ));
    } else {
        body = body.push(ui::empty(
            "No fan curves",
            "The device did not report any editable curves.",
        ));
    }
    if let Some(pwm) = settings
        .config
        .get("chargingFanPwm")
        .and_then(Value::as_u64)
        .and_then(|n| u8::try_from(n).ok())
    {
        if settings
            .config
            .get("cpuDeviceClass")
            .and_then(Value::as_str)
            .is_some_and(|soc| !soc.eq_ignore_ascii_case("sm8250"))
        {
            body = body.push(ui::entry(
                ui::Icon::Fan,
                "Minimum charging fan speed",
                format!("{}%", pwm_percent(pwm)),
                settings
                    .enabled()
                    .then_some(Action::Show(Modal::ChargingFan)),
            ));
        }
    }
    if state.dirty() {
        body = body.push(ui::entry(
            ui::Icon::File,
            "Review draft",
            "Unsaved changes",
            Some(Action::Show(Modal::FanReview)),
        ));
    }
    ui::list(body.spacing(10))
}

pub(super) fn graph(settings: &SettingsUi) -> ui::Ui<'_> {
    let Some(state) = settings.cooling.as_ref() else {
        return ui::muted("No fan curves").into();
    };
    let Some(curve) = state.curve() else {
        return ui::muted("No fan curves").into();
    };
    let mut ticks = column![].height(Fill).width(72);
    for tick in ["100%", "75%", "50%", "25%", "0%"] {
        if tick != "100%" {
            ticks = ticks.push(Space::with_height(Fill));
        }
        ticks = ticks.push(ui::note(tick).width(Fill).align_x(Horizontal::Right));
    }
    let mut temperatures = row![Space::with_width(70)].width(Fill);
    for tick in ["0°", "20°", "40°", "60°", "80°", "100°", "120°"] {
        if tick != "0°" {
            temperatures = temperatures.push(Space::with_width(Fill));
        }
        temperatures = temperatures.push(ui::note(tick));
    }
    let temp = state.current_temp.map_or_else(
        || "Sensor unavailable".to_owned(),
        |t| format!("{t:.0} °C sensor"),
    );
    column![
        row![
            column![ui::heading("Fan curve"), ui::muted(&curve.label)].spacing(2),
            Space::with_width(Fill),
            ui::action(
                "Options",
                (!settings.busy()).then_some(Action::Show(Modal::FanOptions))
            )
        ]
        .align_y(Vertical::Top),
        row![
            ui::section(ui::Icon::Fan, "FAN SPEED"),
            Space::with_width(Fill),
            ui::note(temp)
        ],
        Space::with_height(26),
        row![
            ticks,
            ui::Ui::from(drag::Graph {
                points: &curve.points,
                selected: state.point,
                locked: settings.busy(),
                keyboard_edit: state.keyboard_edit,
            })
        ]
        .height(Fill),
        temperatures,
        Space::with_height(44),
    ]
    .spacing(16)
    .height(Fill)
    .into()
}

pub(super) fn footer(settings: &SettingsUi) -> Option<ui::Ui<'_>> {
    let state = settings.cooling.as_ref()?;
    let points = &state.curve()?.points;
    let &(temp, pwm) = points.get(state.point)?;
    let ready = !settings.busy() && settings.modal.is_none();
    Some(
        row![
            column![
                row![
                    ui::section(
                        ui::Icon::Aim,
                        format!("POINT {} / {}", state.point + 1, points.len())
                    ),
                    ui::note(if state.keyboard_edit {
                        "Arrows adjust · Esc stops"
                    } else {
                        "Drag a point"
                    })
                ]
                .spacing(26),
                ui::label(format!("{temp} °C    {}%", pwm_percent(pwm))).size(40)
            ]
            .spacing(5),
            Space::with_width(Fill),
            ui::action(
                "Exact values",
                ready.then_some(Action::Show(Modal::FanExact))
            ),
            ui::action(
                "Review draft",
                ready.then_some(Action::Show(Modal::FanReview))
            ),
        ]
        .spacing(18)
        .align_y(Vertical::Center)
        .width(Fill)
        .into(),
    )
}

pub(super) fn modal<'a>(settings: &'a SettingsUi, modal: &'a Modal) -> ui::Ui<'a> {
    let Some(state) = settings.cooling.as_ref() else {
        return ui::empty("Cooling unavailable", "Read the current fan curves first.");
    };
    let Some(curve) = state.curve() else {
        return ui::empty("No fan curves", "There is no curve to edit.");
    };
    let ready = !settings.busy();
    match modal {
        Modal::FanCurves => ui::modal("Fan curve", ui::list(column(state.draft.curves.iter().map(|(key, curve)| {
            ui::entry(ui::Icon::Radio(state.selected == *key), &curve.label, "", Some(Action::FanSelectCurve(key.clone())))
        })))),
        Modal::FanOptions => {
            let settings = &state.draft.response;
            let mut options = column![ui::section(ui::Icon::Fan, "CURVE"),
                ui::entry(ui::Icon::Fan, "Choose curve", &curve.label, Some(Action::Show(Modal::FanCurves))),
                ui::toggle(ui::Icon::Fan, "Fan stop", state.stop_temp().is_some(), ready.then_some(Action::FanToggleStop)),
            ].spacing(9);
            if let Some(temp) = state.stop_temp() {
                options = options.push(setting("Stop until", temp.clamp(0, 119) as u16, 0, 119, " °C", ready, |v| Action::FanSet(FanField::StopTemp, v)));
            }
            options = options.push(ui::section(ui::Icon::Gauge, "SHARED FAN RESPONSE"))
                .push(setting("Minimum fan speed", pwm_percent(state.floor()), 0, 100, "%", ready && !state.stopped(), |v| Action::FanSet(FanField::Floor, v)));
            if state.stopped() { options = options.push(ui::note("A curve has fan stop enabled. The shared minimum is 0%.")); }
            options = options.push(setting("Ramp up per tick", settings.ramp_up.into(), 1, 255, " PWM", ready, |v| Action::FanSet(FanField::RampUp, v)))
                .push(setting("Ramp down per tick", settings.ramp_down.into(), 1, 255, " PWM", ready, |v| Action::FanSet(FanField::RampDown, v)))
                .push(setting("Smoothing", (settings.smoothing * 100.0).round() as u16, 0, 99, "%", ready, |v| Action::FanSet(FanField::Smoothing, v)))
                .push(ui::section(ui::Icon::Layers, "MANAGE CURVES"))
                .push(ui::entry(ui::Icon::Copy, "Create a copy", "", ready.then_some(Action::Show(Modal::FanCopy))))
                .push(ui::entry(ui::Icon::Reset, "Reset factory points", "", (ready && state.factory.curves.contains_key(&state.selected)).then_some(Action::FanResetPoints)))
                .push(ui::entry(ui::Icon::Trash, "Delete this curve", "", (ready && state.deletable()).then_some(Action::Show(Modal::FanDelete))));
            if state.dirty() { options = options.push(ui::entry(ui::Icon::File, "Review draft", "Unsaved changes", Some(Action::Show(Modal::FanReview)))); }
            ui::modal("Options", ui::list(options))
        }
        Modal::FanExact => {
            let input = |i: usize, label| text_input(label, state.exact[i].as_str()).size(32).padding(18).on_input(move |input| ui::msg(Action::FanExactInput(i, input)));
            let below_floor = curve.points.iter().any(|&(_, pwm)| pwm < state.floor());
            let mut content = column![
                row![ui::action("Previous point", (state.point > 0).then_some(Action::FanSelectPoint(state.point.saturating_sub(1)))),
                    container(ui::section(ui::Icon::Aim, format!("POINT {} / {}", state.point + 1, curve.points.len()))).center_x(Fill),
                    ui::action("Next point", (state.point + 1 < curve.points.len()).then_some(Action::FanSelectPoint(state.point + 1)))].align_y(Vertical::Center),
                row![column![ui::muted("Temperature · °C"), input(0, "0–120 °C")].spacing(6), column![ui::muted("Speed · raw PWM"), input(1, "0–255 PWM")].spacing(6)].spacing(18),
                row![ui::action("Apply point", ready.then_some(Action::FanSetExact)), ui::action("Add point", (ready && curve.points.len() < 121).then_some(Action::FanAddPoint)),
                    ui::action("Remove point", (ready && curve.points.len() > 1).then_some(Action::FanRemovePoint))].spacing(12),
            ].spacing(20);
            if below_floor {
                content = content.push(ui::note("A point is below the shared fan floor.")).push(ui::action("Lower the fan floor", Some(Action::FanLowerFloor)));
            }
            ui::modal("Exact values", ui::list(content))
        }
        Modal::FanCopy => ui::modal("Copy fan curve", column![ui::muted(format!("Base curve: {}", curve.label)),
            text_input("New curve name", &state.name).size(32).padding(18).on_input(|value| ui::msg(Action::FanName(value))),
            ui::action("Create copy", ready.then_some(Action::FanCopy))].spacing(18).into()),
        Modal::FanDelete => ui::modal("Delete fan curve?", column![ui::muted(format!("Remove {} from the draft? It is not used by a power profile.", curve.label)),
            ui::action("Delete curve", (ready && state.deletable()).then_some(Action::FanDelete))].spacing(18).into()),
        Modal::FanReview => ui::modal("Review draft", column![ui::muted(if state.dirty() { "Save the edited curves and shared fan response together. Revert discards all edits." } else { "The draft matches the saved cooling settings." }),
            row![ui::action("Save changes", (ready && state.dirty()).then_some(Action::FanSave)), ui::action("Revert draft", (ready && state.dirty()).then_some(Action::FanRevert))].spacing(14)].spacing(20).into()),
        _ => unreachable!(),
    }
}

fn setting<'a>(
    label: &'a str,
    value: u16,
    low: u16,
    high: u16,
    unit: &str,
    enabled: bool,
    change: fn(u16) -> Action,
) -> ui::Ui<'a> {
    column![
        row![
            ui::row_label(ui::Icon::Sliders, label),
            Space::with_width(Fill),
            ui::note(format!("{value}{unit}"))
        ],
        ui::Ui::from(drag::Rail {
            value,
            low,
            high,
            track: drag::solid_gradient(),
            change,
            release: None,
            cancel: None,
            enabled
        })
    ]
    .spacing(2)
    .into()
}
