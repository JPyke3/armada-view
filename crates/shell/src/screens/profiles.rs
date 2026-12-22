use super::{named, ui, Action, ChoiceTarget, SettingsUi};
use armada_view_core::parse_manifest_name;
use iced::widget::{column, row, Space};
use iced::Fill;
use serde_json::{json, Value};
use std::{collections::BTreeMap, fs, io::Read, path::PathBuf};

#[derive(Clone, Debug)]
pub enum PowerEdit {
    Fan,
    Governor,
    Underclock,
    Cpu(u64),
    GpuMin,
    GpuMax,
    Reset,
}

pub(super) fn installed_games() -> Value {
    let steam = std::env::var_os("ARMADA_VIEW_STEAM_ROOT")
        .or_else(|| std::env::var_os("STEAM_ROOT"))
        .map(PathBuf::from)
        .unwrap_or_else(crate::default_steam_root);
    let mut installed = BTreeMap::new();
    for entry in fs::read_dir(steam.join("steamapps"))
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
    {
        let filename = entry.file_name();
        let Some(id) = filename
            .to_str()
            .and_then(|name| name.strip_prefix("appmanifest_"))
            .and_then(|name| name.strip_suffix(".acf"))
        else {
            continue;
        };
        if id.parse::<u32>().ok().filter(|&id| id != 0).is_none()
            || !entry.file_type().is_ok_and(|file| file.is_file())
        {
            continue;
        }
        let mut manifest = String::new();
        if let Ok(file) = fs::File::open(entry.path()) {
            if file.take(128 * 1024).read_to_string(&mut manifest).is_ok() {
                if let Some(name) = parse_manifest_name(&manifest) {
                    installed.insert(id.to_owned(), name.as_str().to_owned());
                }
            }
        }
    }
    Value::Array(
        installed
            .into_iter()
            .map(|(appid, name)| json!({ "appid": appid, "name": name }))
            .collect(),
    )
}

pub(super) fn game(settings: &SettingsUi) -> ui::Ui<'_> {
    let mut targets = named(&[("", "Global defaults")]);
    if let Some((id, name)) = &settings.running_game {
        targets.push((json!(id), format!("{name} · Running")));
    }
    if let Some(installed) = settings.games.as_ref().and_then(Value::as_array) {
        let mut additional = installed
            .iter()
            .filter_map(|game| {
                let id = game["appid"].as_str()?;
                if settings
                    .running_game
                    .as_ref()
                    .is_some_and(|(running, _)| running == id)
                {
                    return None;
                }
                Some((json!(id), game["name"].as_str()?.to_owned()))
            })
            .collect::<Vec<_>>();
        additional.sort_by(|(_, a), (_, b)| a.to_lowercase().cmp(&b.to_lowercase()));
        targets.extend(additional);
    }
    let running = settings
        .running_game
        .as_ref()
        .map_or("", |(id, _)| id.as_str());
    let selected = settings.game.as_deref().unwrap_or(running);
    let target = targets
        .iter()
        .find(|(id, _)| *id == selected)
        .map(|(_, label)| label.as_str())
        .unwrap_or("Global defaults");
    let mut body = column![
        ui::note(format!(
            "{target} · Launch settings apply next time the game starts"
        )),
        settings.choice(
            ui::Icon::Folder,
            "Edit target",
            json!(selected),
            targets,
            ChoiceTarget::Game
        ),
        ui::entry(
            ui::Icon::Layers,
            "Compatibility tool",
            "Steam bridge unavailable",
            None
        ),
        ui::entry(
            ui::Icon::Display,
            "Game resolution",
            "Steam bridge unavailable",
            None
        ),
    ]
    .spacing(9);
    if settings.config.is_null() {
        body = body
            .push(ui::note(
                "Armada Control is required to read saved launch settings.",
            ))
            .push(ui::action("Try again", Some(Action::Reload)));
        return ui::list(body);
    }
    let global = &settings.config["tweaks"]["global"];
    let game = &settings.config["tweaks"]["games"][selected];
    let setting = |key: &str| game.get(key).or_else(|| global.get(key));
    let displayed = |key| setting(key).and_then(Value::as_str).unwrap_or("Default");
    body = body
        .push(ui::section(ui::Icon::Sliders, "ADVANCED GAME SETTINGS"))
        .push(ui::entry(
            ui::Icon::Layers,
            "FEX profile",
            displayed("fexProfile"),
            None,
        ))
        .push(ui::entry(
            ui::Icon::Cpu,
            "Game CPU affinity",
            displayed("cores"),
            None,
        ))
        .push(ui::entry(
            ui::Icon::Cpu,
            "Gamescope CPU affinity",
            displayed("gamescopeCores"),
            None,
        ))
        .push(ui::entry(
            ui::Icon::Gauge,
            "CPU scheduler",
            displayed("scheduler"),
            None,
        ))
        .push(ui::entry(
            ui::Icon::Gpu,
            "Turnip driver",
            displayed("turnipDriver"),
            None,
        ));
    let num_env = setting("env")
        .and_then(Value::as_object)
        .map_or(0, |entries| entries.len());
    body = body.push(ui::entry(
        ui::Icon::Terminal,
        "Environment variables",
        format!("{num_env} saved"),
        None,
    ));
    if !selected.is_empty() && selected == running {
        body = body.push(ui::entry(
            ui::Icon::Reset,
            "Reapply saved performance settings",
            "Running game only",
            settings.enabled().then_some(Action::Reapply),
        ));
    }
    body = body.push(ui::note(
        "Use Armada Control on the main screen to change launch options or reset a profile.",
    ));
    ui::list(body)
}

const PROFILES: [&str; 3] = ["eco", "balanced", "performance"];

pub(super) fn selected_profile<'a>(config: &'a Value, selection: &'a str) -> Option<&'a str> {
    let profiles = config["power"]["profiles"].as_object()?;
    if profiles.contains_key(selection) {
        return Some(selection);
    }
    config["power"]["general"]["default_profile"]
        .as_str()
        .filter(|key| profiles.contains_key(*key))
        .or_else(|| PROFILES.into_iter().find(|key| profiles.contains_key(*key)))
}

fn object_choices(data: &Value) -> Vec<(Value, String)> {
    data.as_object()
        .into_iter()
        .flatten()
        .map(|(key, value)| (json!(key), value["label"].as_str().unwrap_or(key).into()))
        .collect()
}

fn cpu_policies(config: &Value) -> impl Iterator<Item = &Value> {
    config["freqLimits"]["cpuPolicies"]
        .as_array()
        .into_iter()
        .flatten()
}

fn frequencies(data: &Value, unit: u64) -> Vec<(Value, String)> {
    data.as_array()
        .into_iter()
        .flatten()
        .filter_map(|value| {
            let number = value.as_u64().filter(|&n| n > 0)?;
            Some((value.clone(), format!("{} MHz", number / unit)))
        })
        .collect()
}

fn presets(config: &Value) -> Option<&serde_json::Map<String, Value>> {
    let soc = config["cpuDeviceClass"].as_str()?;
    config["power"]["underclocks"][soc].as_object()
}

fn frequency_row<'a>(
    settings: &SettingsUi,
    title: String,
    current: &Value,
    choices: Vec<(Value, String)>,
    edit: PowerEdit,
) -> ui::Ui<'a> {
    let summary = choices
        .iter()
        .find(|(value, _)| value == current)
        .map(|(_, label)| label.clone())
        .unwrap_or_else(|| "Default".into());
    ui::entry(
        if matches!(edit, PowerEdit::Cpu(_)) {
            ui::Icon::Cpu
        } else {
            ui::Icon::Gpu
        },
        title,
        summary,
        (settings.enabled() && !choices.is_empty()).then_some(Action::Show(super::Modal::Choices(
            super::Choices {
                title: if matches!(edit, PowerEdit::Cpu(_)) {
                    "CPU frequency cap"
                } else if matches!(edit, PowerEdit::GpuMax) {
                    "GPU maximum"
                } else {
                    "GPU minimum"
                },
                current: current.clone(),
                options: choices,
                target: ChoiceTarget::Power(edit),
            },
        ))),
    )
}

pub(super) fn power(settings: &SettingsUi) -> ui::Ui<'_> {
    let config = &settings.config;
    let Some(selected) = selected_profile(config, &settings.profile) else {
        return settings.unavailable();
    };
    let data = &config["power"];
    let profile = &data["profiles"][selected];
    let declared = object_choices(&data["profiles"]);
    let profile_buttons = row(PROFILES.into_iter().filter_map(|key| {
        let name = declared.iter().find(|(value, _)| *value == key)?.1.clone();
        Some(ui::push(
            name,
            settings
                .enabled()
                .then_some(ui::msg(Action::SetProfile(key.into()))),
            selected == key,
        ))
    }))
    .spacing(12);
    let mut body = column![
        row![
            ui::section(ui::Icon::Gauge, "EDIT PROFILE"),
            Space::with_width(Fill),
            ui::note("Does not switch the active profile")
        ],
        profile_buttons,
        settings.choice(
            ui::Icon::Fan,
            "Fan curve",
            profile["fan_curve"].clone(),
            object_choices(&data["fan_curves"]),
            ChoiceTarget::Power(PowerEdit::Fan)
        ),
    ]
    .spacing(12);
    let governors = config["perf"]["governors"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().map(|s| (v.clone(), s.into())))
        .collect::<Vec<_>>();
    if !governors.is_empty() {
        body = body.push(settings.choice(
            ui::Icon::Cpu,
            "CPU governor",
            profile["cpu_governor"].clone(),
            governors,
            ChoiceTarget::Power(PowerEdit::Governor),
        ));
    }
    if let Some(presets) = presets(config) {
        let mut choices = named(&[("none", "None")]);
        choices.extend(presets.keys().map(|key| (json!(key), title_case(key))));
        choices.push((json!("custom"), "Custom".into()));
        let current = profile["cpu_underclock"].as_str().unwrap_or("");
        body = body.push(settings.choice(
            ui::Icon::Cpu,
            "CPU underclock",
            json!(if matches!(current, "" | "stock") {
                "none"
            } else {
                current
            }),
            choices,
            ChoiceTarget::Power(PowerEdit::Underclock),
        ));
    }
    let topology = &config["freqLimits"]["cpuTopology"];
    for policy in cpu_policies(config) {
        let Some(id) = policy["id"].as_u64() else {
            continue;
        };
        let cpus = policy["cpus"].as_str().unwrap_or("Unknown");
        let role = ["prime", "big", "little"]
            .into_iter()
            .find(|role| topology[*role].as_str() == Some(cpus));
        let title = role.map_or_else(
            || format!("CPU cluster {id} · CPU {cpus}"),
            |role| format!("{} cluster · CPU {cpus}", title_case(role)),
        );
        let choices = frequencies(&policy["khz"], 1000);
        if !choices.is_empty() {
            body = body.push(frequency_row(
                settings,
                title,
                &profile[format!("cpu_max_policy{id}")],
                choices,
                PowerEdit::Cpu(id),
            ));
        }
    }
    let gpu = frequencies(&config["freqLimits"]["gpuMhz"], 1);
    if !gpu.is_empty() {
        let maximum = profile["gpu_max_mhz"].as_u64().unwrap_or(u64::MAX);
        let minimum_choices = gpu
            .iter()
            .filter(|(value, _)| value.as_u64().is_some_and(|mhz| mhz <= maximum))
            .cloned()
            .collect();
        body = body
            .push(frequency_row(
                settings,
                "GPU minimum".into(),
                &profile["gpu_min_mhz"],
                minimum_choices,
                PowerEdit::GpuMin,
            ))
            .push(frequency_row(
                settings,
                "GPU maximum".into(),
                &profile["gpu_max_mhz"],
                gpu,
                PowerEdit::GpuMax,
            ));
        if config["freqLimits"]["gpuStockMaxMhz"]
            .as_u64()
            .is_some_and(|stock| stock > 0 && maximum != u64::MAX && maximum > stock)
        {
            body = body.push(ui::alert("GPU maximum is above the stock limit."));
        }
    }
    if config["powerDefaults"]["profiles"][selected].is_object() {
        body = body.push(ui::entry(
            ui::Icon::Reset,
            "Reset this profile",
            "Restore factory settings",
            settings
                .enabled()
                .then_some(Action::Show(super::Modal::PowerReset)),
        ));
    }
    ui::list(body)
}

fn title_case(key: &str) -> String {
    let mut chars = key.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    first.to_uppercase().chain(chars).collect()
}

pub(super) fn patch_power_profile(
    config: &Value,
    profile: &str,
    edit: PowerEdit,
    value: Value,
) -> Result<Value, &'static str> {
    let invalid = "The available power options changed. Reopen Power profiles and try again.";
    let power = &config["power"];
    if !power["profiles"][profile].is_object() {
        return Err(invalid);
    }
    let policy_keys = cpu_policies(config)
        .filter_map(|policy| {
            policy["id"]
                .as_u64()
                .map(|id| format!("cpu_max_policy{id}"))
        })
        .collect::<Vec<_>>();
    let editing = &power["profiles"][profile];
    let mut next = editing.clone();
    match edit {
        PowerEdit::Fan
            if value
                .as_str()
                .is_some_and(|key| power["fan_curves"][key].is_object()) =>
        {
            next["fan_curve"] = value
        }
        PowerEdit::Governor
            if config["perf"]["governors"]
                .as_array()
                .is_some_and(|options| options.contains(&value)) =>
        {
            next["cpu_governor"] = value
        }
        PowerEdit::Underclock => {
            let level = value.as_str().ok_or(invalid)?;
            let choices = presets(config).ok_or(invalid)?;
            if !matches!(level, "none" | "custom") && !choices.contains_key(level) {
                return Err(invalid);
            }
            next["cpu_underclock"] = value.clone();
            if level != "custom" {
                for key in &policy_keys {
                    next[key] = Value::Null;
                }
            }
        }
        PowerEdit::Cpu(id) => {
            let policy = cpu_policies(config)
                .find(|policy| policy["id"].as_u64() == Some(id))
                .ok_or(invalid)?;
            if !policy["khz"]
                .as_array()
                .is_some_and(|table| table.contains(&value))
            {
                return Err(invalid);
            }
            if presets(config).is_some() {
                next["cpu_underclock"] = json!("custom");
            }
            next[format!("cpu_max_policy{id}")] = value;
        }
        PowerEdit::GpuMin | PowerEdit::GpuMax => {
            let mhz = value.as_u64().ok_or(invalid)?;
            if !config["freqLimits"]["gpuMhz"]
                .as_array()
                .is_some_and(|table| table.contains(&value))
            {
                return Err(invalid);
            }
            if matches!(edit, PowerEdit::GpuMax) {
                next["gpu_max_mhz"] = value;
                if editing["gpu_min_mhz"].as_u64().is_some_and(|min| min > mhz) {
                    next["gpu_min_mhz"] = json!(mhz);
                }
            } else {
                if editing["gpu_max_mhz"].as_u64().is_some_and(|max| max < mhz) {
                    return Err(invalid);
                }
                next["gpu_min_mhz"] = value;
            }
        }
        PowerEdit::Reset => {
            let factory = &config["powerDefaults"]["profiles"][profile];
            if !factory.is_object() {
                return Err(invalid);
            }
            next = factory.clone();
            next["gpu_min_mhz"] = Value::Null;
            next["gpu_max_mhz"] = Value::Null;
            for key in &policy_keys {
                next[key] = Value::Null;
            }
        }
        _ => return Err(invalid),
    }
    Ok(next)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn power_edit_returns_only_the_selected_profile() {
        let current = json!({
            "label": "Balanced",
            "fan_curve": "quiet",
            "cpu_governor": "schedutil",
            "cpu_underclock": "none",
            "cpu_max": "1.00",
            "cpu_max_policy0": 1804800,
            "gpu_min": "0.50",
            "gpu_max": "1.00",
            "gpu_min_mhz": 680,
            "gpu_max_mhz": 900
        });
        let config = json!({
            "power": {"profiles": {"balanced": current, "eco": {"fan_curve": "other"}}},
            "powerDefaults": {"profiles": {"balanced": current}},
            "freqLimits": {"gpuMhz": [430, 680, 900], "cpuPolicies": [{"id": 0, "khz": [1804800]}]}
        });
        let mut expected = current.clone();
        expected["gpu_max_mhz"] = json!(430);
        expected["gpu_min_mhz"] = json!(430);
        let edit = patch_power_profile(&config, "balanced", PowerEdit::GpuMax, json!(430));
        assert_eq!(edit.unwrap(), expected);

        let mut factory = current;
        for key in ["cpu_max_policy0", "gpu_min_mhz", "gpu_max_mhz"] {
            factory[key] = Value::Null;
        }
        let reset = patch_power_profile(&config, "balanced", PowerEdit::Reset, Value::Null);
        assert_eq!(reset.unwrap(), factory);
    }
}
