use super::{drag, ui, Action, Modal, SettingsUi};
use armada_control_client::{Client, Error, Method};
use iced::widget::{button, column, container, row, text_input, Space};
use iced::{
    alignment::{Horizontal, Vertical},
    Fill,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::ops::RangeInclusive;

#[derive(Clone, PartialEq)]
struct Curve {
    label: String,
    points: Vec<(i16, u8)>,
    response: Response,
}

impl Curve {
    fn temperature_range(&self, index: usize) -> RangeInclusive<i16> {
        let low = index.checked_sub(1).map_or(-40, |i| self.points[i].0);
        let high = self.points.get(index + 1).map_or(150, |point| point.0);
        low..=high
    }
}

#[derive(Clone, Deserialize, Serialize, PartialEq)]
struct Response {
    ramp_up: u8,
    ramp_down: u8,
    smoothing: f64,
    min_pwm: u8,
}

type Curves = BTreeMap<String, Curve>;

pub(super) struct FanChanges {
    saved: Curves,
    upserts: Curves,
    deleted: Vec<String>,
}

#[derive(Deserialize)]
struct Profile {
    label: String,
    fan_curve: String,
}

#[derive(Deserialize, Serialize)]
struct WireCurve {
    label: String,
    curve: String,
    #[serde(flatten)]
    response: Response,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireFans {
    fan_curves: BTreeMap<String, WireCurve>,
    factory_fan_curves: BTreeMap<String, WireCurve>,
    profiles: BTreeMap<String, Profile>,
    active_profile: String,
    current_temp: Option<f32>,
}

pub(super) struct Cooling {
    saved: Curves,
    draft: Curves,
    factory: Curves,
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

fn curves(data: BTreeMap<String, WireCurve>) -> Result<Curves, String> {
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
            points.sort_by_key(|&(temp, _)| temp);
            Ok((
                name,
                Curve {
                    label: curve.label,
                    points,
                    response: curve.response,
                },
            ))
        })
        .collect()
}

impl Cooling {
    pub(super) fn parse(value: Value, previous: Option<&Self>) -> Result<Self, String> {
        let wire: WireFans = serde_json::from_value(value)
            .map_err(|_| "Armada Control returned invalid cooling settings.".to_owned())?;
        let saved = curves(wire.fan_curves)?;
        let factory = curves(wire.factory_fan_curves)?;
        let preferred = previous.map(|old| old.selected.as_str()).or_else(|| {
            wire.profiles
                .get(&wire.active_profile)
                .map(|profile| profile.fan_curve.as_str())
        });
        let selected = preferred
            .filter(|key| saved.contains_key(*key))
            .map(str::to_owned)
            .or_else(|| saved.keys().next().cloned())
            .unwrap_or_default();
        let point = previous
            .filter(|old| old.selected == selected)
            .map(|old| old.point)
            .or_else(|| {
                Some(saved.get(&selected)?.points.partition_point(|&(temp, _)| {
                    f32::from(temp) < wire.current_temp.unwrap_or(0.0)
                }))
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

    fn review(&self) -> Vec<[String; 3]> {
        let mut edits = Vec::new();
        for (id, curve) in &self.draft {
            let label = curve.label.clone();
            let Some(saved) = self.saved.get(id) else {
                edits.push([label, String::new(), "New curve".into()]);
                continue;
            };
            if saved == curve {
                continue;
            }
            edits.push([label, "Saved".into(), "Draft".into()]);
            let point = |value: Option<&(i16, u8)>| match value {
                Some(&(temp, pwm)) => format!("{temp} °C at {}%\n{pwm} PWM", pwm_percent(pwm)),
                None => "No point".into(),
            };
            for i in 0..saved.points.len().max(curve.points.len()) {
                let (a, b) = (saved.points.get(i), curve.points.get(i));
                if a != b {
                    edits.push([format!("Point {}", i + 1), point(a), point(b)]);
                }
            }
            let (a, b) = (&saved.response, &curve.response);
            for (name, old, new) in [
                ("Minimum speed", a.min_pwm, b.min_pwm),
                ("Ramp up", a.ramp_up, b.ramp_up),
                ("Ramp down", a.ramp_down, b.ramp_down),
            ] {
                if old != new {
                    edits.push([name.into(), format!("{old} PWM"), format!("{new} PWM")]);
                }
            }
            if a.smoothing != b.smoothing {
                edits.push([
                    "Smoothing".into(),
                    format!("{:.0}%", a.smoothing * 100.0),
                    format!("{:.0}%", b.smoothing * 100.0),
                ]);
            }
        }
        for (id, curve) in &self.saved {
            if !self.draft.contains_key(id) {
                edits.push([curve.label.clone(), String::new(), "Delete curve".into()]);
            }
        }
        edits
    }

    pub(super) fn revert(&mut self) {
        self.draft = self.saved.clone();
        self.stop_original.clear();
        if !self.draft.contains_key(&self.selected) {
            self.selected = self.draft.keys().next().cloned().unwrap_or_default();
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

    pub(super) fn changes(&self) -> FanChanges {
        FanChanges {
            saved: self.saved.clone(),
            upserts: self
                .draft
                .iter()
                .filter(|(id, curve)| self.saved.get(*id) != Some(*curve))
                .map(|(id, curve)| (id.clone(), curve.clone()))
                .collect(),
            deleted: self
                .saved
                .keys()
                .filter(|id| !self.draft.contains_key(*id))
                .cloned()
                .collect(),
        }
    }

    fn curve(&self) -> Option<&Curve> {
        self.draft.get(&self.selected)
    }
    fn curve_mut(&mut self) -> Option<&mut Curve> {
        self.draft.get_mut(&self.selected)
    }

    pub(super) fn select(&mut self, key: String) {
        if self.draft.contains_key(&key) && key != self.selected {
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
        let (low, high) = curve.temperature_range(i).into_inner();
        curve.points[i] = (temp.clamp(low, high), pwm);
        self.point = i;
        self.sync_point();
    }

    pub(super) fn set_exact(&mut self) -> Result<(), &'static str> {
        let temp = self.exact[0]
            .trim()
            .parse::<i16>()
            .ok()
            .filter(|n| (-40..=150).contains(n))
            .ok_or("Enter a temperature between -40 and 150 °C.")?;
        let pwm = self.exact[1]
            .trim()
            .parse::<u8>()
            .map_err(|_| "Enter a PWM value between 0 and 255.")?;
        let i = self.point;
        let Some(curve) = self.curve_mut() else {
            return Ok(());
        };
        if !curve.temperature_range(i).contains(&temp) {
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
        let new = (0i16..=120)
            .filter(|n| curve.points.binary_search_by_key(n, |&(t, _)| t).is_err())
            .min_by_key(|&n| ((n - temp).abs(), n < temp))
            .unwrap_or(temp);
        let i = if new == temp {
            index + 1
        } else {
            curve.points.partition_point(|&(t, _)| t < new)
        };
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
        if let Some(factory) = self.factory.get(&self.selected) {
            if let Some(curve) = self.draft.get_mut(&self.selected) {
                curve.points = factory.points.clone();
            }
            self.stop_original.remove(&self.selected);
        }
        self.sync_point();
    }

    pub(super) fn deletable(&self) -> bool {
        self.draft.len() > 1
            && self.curve().is_some()
            && !self.factory.contains_key(&self.selected)
            && !self
                .profiles
                .values()
                .any(|profile| profile.fan_curve == self.selected)
    }

    pub(super) fn delete(&mut self) {
        if self.deletable() {
            self.draft.remove(&self.selected);
            self.stop_original.remove(&self.selected);
            self.selected = self.draft.keys().next().cloned().unwrap_or_default();
            self.point = 0;
            self.sync_point();
        }
    }

    pub(super) fn suggest_name(&mut self) {
        let mut number = 1;
        while self.draft.contains_key(&format!("custom_{number}"))
            || self.saved.contains_key(&format!("custom_{number}"))
        {
            number += 1;
        }
        self.name = format!("Custom {number}");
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
        if self.draft.contains_key(&key) {
            return Err("A curve with this name already exists.");
        }
        let mut curve = self.curve().ok_or("Select a base curve first.")?.clone();
        curve.label = label.to_owned();
        self.draft.insert(key.clone(), curve);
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

    fn floor(&self) -> u8 {
        self.curve()
            .filter(|curve| curve.points[0].1 > 0)
            .map_or(0, |curve| curve.response.min_pwm)
    }

    pub(super) fn toggle_stop(&mut self) {
        if self.stop_temp().is_some() {
            let restored = self.stop_original.remove(&self.selected);
            if let Some(curve) = self.curve_mut() {
                curve.points = restored.unwrap_or_else(|| {
                    restored_points(&curve.points, curve.response.min_pwm.max(51))
                });
            }
            self.sync_point();
        } else {
            self.set_field(FanField::StopTemp, 50);
        }
    }

    pub(super) fn lower_floor(&mut self) {
        if let Some(curve) = self.curve_mut() {
            let minimum = curve.points.iter().map(|p| p.1).min().unwrap();
            curve.response.min_pwm = curve.response.min_pwm.min(minimum);
        }
    }

    pub(super) fn set_field(&mut self, field: FanField, value: u16) {
        let Some(curve) = self.draft.get_mut(&self.selected) else {
            return;
        };
        match field {
            FanField::Floor => curve.response.min_pwm = percent_pwm(value),
            FanField::RampUp => curve.response.ramp_up = value.clamp(1, 255) as u8,
            FanField::RampDown => curve.response.ramp_down = value.clamp(1, 255) as u8,
            FanField::Smoothing => curve.response.smoothing = f64::from(value.min(99)) / 100.0,
            FanField::StopTemp => {
                let base = self
                    .stop_original
                    .get(&self.selected)
                    .cloned()
                    .unwrap_or_else(|| {
                        restored_points(&curve.points, curve.response.min_pwm.max(51))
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
                curve.points = points;
                self.sync_point();
            }
        }
    }
}

impl FanChanges {
    pub(super) fn save(self, client: Client) -> Result<Value, Error> {
        let before = client.call(Method::GetFansState, Vec::new())?;
        let current = Cooling::parse(before, None).map_err(Error::Failed)?;
        if self
            .upserts
            .keys()
            .chain(&self.deleted)
            .any(|id| current.saved.get(id) != self.saved.get(id))
        {
            return Err(Error::Failed("An edited curve changed in another editor. Your draft is intact. Revert and reopen Settings to read the new values.".into()));
        }
        client.call(Method::SaveFanCurves, self.args())
    }

    fn args(&self) -> Vec<Value> {
        vec![curves_value(&self.upserts), json!(self.deleted)]
    }
}

fn curves_value(curves: &Curves) -> Value {
    let curves = curves
        .iter()
        .map(|(key, curve)| {
            let points = curve
                .points
                .iter()
                .map(|(temp, pwm)| format!("{temp}:{pwm}"))
                .collect::<Vec<_>>()
                .join(",");
            (
                key.clone(),
                json!(WireCurve {
                    label: curve.label.clone(),
                    curve: points,
                    response: curve.response.clone(),
                }),
            )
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
                &curve.label,
                Some(Action::Show(Modal::FanOptions)),
            ));
    } else {
        body = body.push(ui::empty(
            "No fan curves",
            "The device did not report any editable curves.",
        ));
    }
    if let Some(pwm) = settings.charging_fan_pwm() {
        body = body.push(ui::entry(
            ui::Icon::Fan,
            "Minimum charging fan speed",
            format!("{}%", pwm_percent(pwm)),
            settings
                .enabled()
                .then_some(Action::Show(Modal::ChargingFan)),
        ));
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
        ticks = ticks.push(
            container(ui::note(tick))
                .width(Fill)
                .align_x(Horizontal::Right),
        );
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
                "Review",
                (ready && state.dirty()).then_some(Action::Show(Modal::FanReview))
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
        Modal::FanCurves => ui::modal(
            "Fan curve",
            ui::list(column(state.draft.iter().map(|(key, curve)| {
                ui::entry(
                    ui::Icon::Radio(state.selected == *key),
                    &curve.label,
                    "",
                    Some(Action::FanSelectCurve(key.clone())),
                )
            }))),
        ),
        Modal::FanOptions => {
            let response = &curve.response;
            let stop_temp = state.stop_temp();
            let mut options = column![
                ui::section(ui::Icon::Fan, "CURVE"),
                ui::entry(
                    ui::Icon::Fan,
                    "Choose curve",
                    &curve.label,
                    Some(Action::Show(Modal::FanCurves))
                ),
                ui::toggle(
                    ui::Icon::Fan,
                    "Fan stop",
                    stop_temp.is_some(),
                    ready.then_some(Action::FanToggleStop)
                ),
            ]
            .spacing(9);
            if let Some(temp) = stop_temp {
                options = options.push(setting(
                    "Stop until",
                    temp.clamp(0, 119) as u16,
                    0,
                    119,
                    " °C",
                    ready,
                    |v| Action::FanSet(FanField::StopTemp, v),
                ));
            }
            options = options
                .push(ui::section(ui::Icon::Gauge, "FAN RESPONSE"))
                .push(setting(
                    "Minimum fan speed",
                    pwm_percent(state.floor()),
                    0,
                    100,
                    "%",
                    ready && stop_temp.is_none(),
                    |v| Action::FanSet(FanField::Floor, v),
                ))
                .push(setting(
                    "Ramp up per tick",
                    response.ramp_up.into(),
                    1,
                    255,
                    " PWM",
                    ready,
                    |v| Action::FanSet(FanField::RampUp, v),
                ))
                .push(setting(
                    "Ramp down per tick",
                    response.ramp_down.into(),
                    1,
                    255,
                    " PWM",
                    ready,
                    |v| Action::FanSet(FanField::RampDown, v),
                ))
                .push(setting(
                    "Smoothing",
                    (response.smoothing * 100.0).round() as u16,
                    0,
                    99,
                    "%",
                    ready,
                    |v| Action::FanSet(FanField::Smoothing, v),
                ))
                .push(ui::section(ui::Icon::Layers, "MANAGE CURVES"))
                .push(ui::entry(
                    ui::Icon::Copy,
                    "Create a copy",
                    "",
                    ready.then_some(Action::Show(Modal::FanCopy)),
                ))
                .push(ui::entry(
                    ui::Icon::Reset,
                    "Reset factory points",
                    "",
                    (ready && state.factory.contains_key(&state.selected))
                        .then_some(Action::FanResetPoints),
                ))
                .push(ui::entry(
                    ui::Icon::Trash,
                    "Delete this curve",
                    "",
                    (ready && state.deletable()).then_some(Action::Show(Modal::FanDelete)),
                ));
            if state.dirty() {
                options = options.push(ui::entry(
                    ui::Icon::File,
                    "Review draft",
                    "Unsaved changes",
                    Some(Action::Show(Modal::FanReview)),
                ));
            }
            ui::modal("Options", ui::list(options))
        }
        Modal::FanExact => {
            let input = |i: usize, label, range: RangeInclusive<i16>| {
                let step = |delta| {
                    let next = state.exact[i]
                        .trim()
                        .parse::<i16>()
                        .ok()?
                        .checked_add(delta)?;
                    (ready && range.contains(&next))
                        .then(|| Action::FanExactInput(i, next.to_string()))
                };
                let adjust = |symbol, delta| {
                    button(container(iced::widget::text(symbol).size(46)).center(86))
                        .padding(0)
                        .on_press_maybe(step(delta).map(ui::msg))
                        .style(|_, status| {
                            let mut style = ui::button_style(status, false, true);
                            if status == button::Status::Active {
                                style.background = Some(ui::FIELD.into());
                            }
                            style
                        })
                };
                row![
                    adjust("-", -1),
                    text_input(label, state.exact[i].as_str())
                        .size(32)
                        .padding(18)
                        .on_input(move |input| ui::msg(Action::FanExactInput(i, input))),
                    adjust("+", 1)
                ]
                .align_y(Vertical::Center)
                .spacing(8)
            };
            let below_floor = curve.points.iter().any(|&(_, pwm)| pwm < state.floor());
            let mut content = column![
                row![
                    ui::action(
                        "Previous point",
                        (state.point > 0)
                            .then_some(Action::FanSelectPoint(state.point.saturating_sub(1)))
                    ),
                    container(ui::section(
                        ui::Icon::Aim,
                        format!("POINT {} / {}", state.point + 1, curve.points.len())
                    ))
                    .center_x(Fill),
                    ui::action(
                        "Next point",
                        (state.point + 1 < curve.points.len())
                            .then_some(Action::FanSelectPoint(state.point + 1))
                    )
                ]
                .align_y(Vertical::Center),
                row![
                    column![
                        ui::muted("Temperature · °C"),
                        input(0, "-40–150 °C", curve.temperature_range(state.point))
                    ]
                    .spacing(6),
                    column![ui::muted("Speed · raw PWM"), input(1, "0–255 PWM", 0..=255)]
                        .spacing(6)
                ]
                .spacing(18),
                row![
                    ui::push(
                        "Apply point",
                        ready.then_some(ui::msg(Action::FanSetExact)),
                        true
                    ),
                    ui::action("Add point", ready.then_some(Action::FanAddPoint)),
                    ui::action(
                        "Remove point",
                        (ready && curve.points.len() > 1).then_some(Action::FanRemovePoint)
                    )
                ]
                .spacing(12),
            ]
            .spacing(20);
            if below_floor {
                content = content
                    .push(ui::note("A point is below the curve’s fan floor."))
                    .push(ui::action(
                        "Lower the fan floor",
                        ready.then_some(Action::FanLowerFloor),
                    ));
            }
            ui::editor("Exact values", ui::list(content))
        }
        Modal::FanCopy => ui::modal(
            "Copy fan curve",
            column![
                ui::muted(format!("Base curve: {}", curve.label)),
                text_input("New curve name", &state.name)
                    .size(32)
                    .padding(18)
                    .on_input(|value| ui::msg(Action::FanName(value))),
                ui::push(
                    "Create copy",
                    ready.then_some(ui::msg(Action::FanCopy)),
                    true
                )
            ]
            .spacing(18)
            .into(),
        ),
        Modal::FanDelete => ui::modal(
            "Delete fan curve?",
            column![
                ui::muted(format!(
                    "Remove {} from the draft? It is not used by a power profile.",
                    curve.label
                )),
                ui::action(
                    "Delete curve",
                    (ready && state.deletable()).then_some(Action::FanDelete)
                )
            ]
            .spacing(18)
            .into(),
        ),
        Modal::FanReview => ui::modal(
            "Review draft",
            column![
                ui::list(
                    column(state.review().into_iter().map(|[name, saved, draft]| {
                        column![
                            row![
                                ui::label(name).width(Fill),
                                ui::muted(saved).width(Fill),
                                ui::label(draft).size(28).width(Fill)
                            ]
                            .spacing(16),
                            ui::divider()
                        ]
                        .spacing(18)
                        .into()
                    }))
                    .spacing(18)
                ),
                row![
                    ui::push(
                        "Save changes",
                        ready.then_some(ui::msg(Action::FanSave)),
                        true
                    ),
                    Space::with_width(Fill),
                    ui::action("Revert draft", ready.then_some(Action::FanRevert))
                ]
            ]
            .spacing(20)
            .into(),
        ),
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

#[cfg(test)]
mod tests {
    use super::*;

    fn wire_curve(label: &str, points: &str, ramp_up: u8) -> Value {
        json!({
            "label": label, "curve": points, "ramp_up": ramp_up,
            "ramp_down": 6, "smoothing": 0.5, "min_pwm": 51
        })
    }

    fn state() -> Cooling {
        let quiet = wire_curve("Quiet", "0:51,40:100,40:80,90:255", 36);
        let aggressive = wire_curve("Aggressive", "0:51,75:255", 48);
        let custom = wire_curve("Custom", "0:51,80:255", 22);
        Cooling::parse(
            json!({
                "fanCurves": {"quiet": quiet, "aggressive": aggressive, "custom": custom},
                "factoryFanCurves": {"quiet": quiet, "aggressive": aggressive},
                "profiles": {"balanced": {"label": "Balanced", "fan_curve": "quiet"}},
                "activeProfile": "balanced",
                "currentTemp": 40
            }),
            None,
        )
        .unwrap()
    }

    #[test]
    fn copies_have_distinct_names_without_typing() {
        let mut state = state();
        for name in ["custom_1", "custom_2"] {
            state.suggest_name();
            state.copy().unwrap();
            assert_eq!(state.selected, name);
            assert_eq!(state.curve().unwrap().points, state.saved["quiet"].points);
        }
    }

    #[test]
    fn fan_saves_include_only_changed_curves_and_explicit_deletes() {
        let mut state = state();
        assert_eq!(state.selected, "quiet");
        assert!(!state.dirty());
        state.set_field(FanField::RampUp, 12);
        state.name = "Quiet copy".into();
        state.copy().unwrap();
        state.select("custom".into());
        state.delete();

        assert_eq!(
            state.review(),
            [
                ["Quiet", "Saved", "Draft"],
                ["Ramp up", "36 PWM", "12 PWM"],
                ["Quiet copy", "", "New curve"],
                ["Custom", "", "Delete curve"]
            ]
        );
        assert_eq!(
            state.changes().args(),
            vec![
                json!({
                    "quiet": wire_curve("Quiet", "0:51,40:100,40:80,90:255", 12),
                    "quiet_copy": wire_curve("Quiet copy", "0:51,40:100,40:80,90:255", 12)
                }),
                json!(["custom"])
            ]
        );
        state.revert();
        assert!(!state.dirty());
        assert!(state.review().is_empty());
        assert_eq!(state.changes().args(), vec![json!({}), json!([])]);
    }

    #[test]
    fn fan_point_edits_preserve_order_at_repeated_temperatures() {
        let mut state = state();
        state.move_point(1, 45, 105);
        assert_eq!(state.exact, ["40", "105"]);
        assert_eq!(
            state.review()[1],
            ["Point 2", "40 °C at 39%\n100 PWM", "40 °C at 41%\n105 PWM"]
        );
        state.point = 2;
        state.exact = ["40".into(), "80".into()];
        state.set_exact().unwrap();
        state.exact[0] = "39".into();
        assert!(state.set_exact().is_err());
        state.point = 0;
        state.exact = ["-40".into(), "51".into()];
        state.set_exact().unwrap();
        assert_eq!(
            state.changes().args()[0]["quiet"]["curve"],
            "-40:51,40:105,40:80,90:255"
        );
    }

    #[test]
    fn fan_stop_retains_the_curve_response_for_when_it_is_disabled() {
        let mut state = state();
        state.toggle_stop();
        assert_eq!(state.floor(), 0);
        assert_eq!(state.changes().args()[0]["quiet"]["min_pwm"], 51);
        state.select("aggressive".into());
        assert_eq!(state.floor(), 51);
        state.select("quiet".into());
        state.toggle_stop();
        assert_eq!(state.floor(), 51);
        assert!(!state.dirty());
    }
}
