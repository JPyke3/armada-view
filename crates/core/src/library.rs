//! The selected Steam game and whether its library hero is on disk.
//!
//! [`ArtworkScreen::NoGame`] carries no app id. [`ArtworkScreen::Shown`] and
//! [`ArtworkScreen::MissingArt`] always do. Art does not turn [`Selection::None`]
//! into a game.

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LibraryError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AppId(u32);

impl AppId {
    pub fn new(raw: u32) -> Result<Self, LibraryError> {
        if raw == 0 {
            Err(LibraryError)
        } else {
            Ok(Self(raw))
        }
    }

    pub fn get(self) -> u32 {
        self.0
    }
}

impl fmt::Display for AppId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameName(String);

impl GameName {
    pub fn new(raw: &str) -> Result<Self, LibraryError> {
        if raw.is_empty() || raw.chars().any(|ch| ch == '\n' || ch == '\0') {
            Err(LibraryError)
        } else {
            Ok(Self(raw.to_string()))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Selection {
    None,
    App { id: AppId, name: Option<GameName> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArtPresence {
    Present,
    Absent,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArtworkScreen {
    NoGame,
    Shown { id: AppId, name: Option<GameName> },
    MissingArt { id: AppId, name: Option<GameName> },
}

impl ArtworkScreen {
    pub fn title_suffix(&self) -> String {
        match self {
            Self::NoGame => "No game".to_string(),
            Self::Shown { id, .. } => id.to_string(),
            Self::MissingArt { id, .. } => format!("{id} no art"),
        }
    }
}

pub fn artwork_screen(selection: Selection, art: ArtPresence) -> ArtworkScreen {
    match selection {
        Selection::None => ArtworkScreen::NoGame,
        Selection::App { id, name } => match art {
            ArtPresence::Present => ArtworkScreen::Shown { id, name },
            ArtPresence::Absent => ArtworkScreen::MissingArt { id, name },
        },
    }
}

pub fn parse_selection(text: &str) -> Result<Selection, LibraryError> {
    let mut appid: Option<String> = None;
    let mut name: Option<String> = None;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let (key, value) = line.split_once('=').ok_or(LibraryError)?;
        match key.trim() {
            "appid" => appid = Some(value.trim().to_string()),
            "name" => name = Some(value.trim().to_string()),
            _ => {}
        }
    }
    let Some(appid) = appid.filter(|value| !value.is_empty()) else {
        return Ok(Selection::None);
    };
    let parsed: u32 = appid.parse().map_err(|_| LibraryError)?;
    let Ok(id) = AppId::new(parsed) else {
        return Ok(Selection::None);
    };
    let name = match name.as_deref() {
        Some(value) if !value.is_empty() => Some(GameName::new(value)?),
        _ => None,
    };
    Ok(Selection::App { id, name })
}

pub fn parse_running_app(registry_vdf: &str) -> Result<Selection, LibraryError> {
    let Some(rest) = after_key(registry_vdf, "RunningAppID") else {
        return Ok(Selection::None);
    };
    let token = next_quoted(rest).ok_or(LibraryError)?;
    let parsed: u32 = token.trim().parse().map_err(|_| LibraryError)?;
    Ok(selection_from_id(parsed))
}

pub fn parse_manifest_name(appmanifest_acf: &str) -> Option<GameName> {
    vdf_pairs(appmanifest_acf).find_map(|(key, value)| {
        (key == "name")
            .then(|| GameName::new(&value).ok())
            .flatten()
    })
}

pub fn parse_library_paths(text: &str) -> impl Iterator<Item = String> + '_ {
    vdf_pairs(text)
        .filter_map(|(key, value)| (key == "path" || key.parse::<u32>().is_ok()).then_some(value))
}

fn selection_from_id(raw: u32) -> Selection {
    match AppId::new(raw) {
        Ok(id) => Selection::App { id, name: None },
        Err(LibraryError) => Selection::None,
    }
}

fn vdf_pairs(text: &str) -> impl Iterator<Item = (String, String)> + '_ {
    let mut chars = text.chars().peekable();
    std::iter::from_fn(move || {
        let mut key = None;
        while let Some(ch) = chars.next() {
            match ch {
                '/' if chars.peek() == Some(&'/') => {
                    chars.by_ref().find(|&c| c == '\n');
                }
                '{' | '}' => key = None,
                '"' => {
                    let mut token = String::new();
                    loop {
                        match chars.next()? {
                            '"' => break,
                            '\\' if matches!(chars.peek(), Some('"' | '\\')) => {
                                token.push(chars.next()?)
                            }
                            c => token.push(c),
                        }
                    }
                    if let Some(key) = key {
                        return Some((key, token));
                    }
                    key = Some(token);
                }
                _ => {}
            }
        }
        None
    })
}

fn after_key<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!("\"{key}\"");
    let start = text.find(&needle)? + needle.len();
    text.get(start..)
}

fn next_quoted(text: &str) -> Option<&str> {
    let open = text.find('"')?;
    let after = text.get(open + 1..)?;
    let close = after.find('"')?;
    after.get(..close)
}

#[cfg(test)]
mod tests {
    use super::{
        artwork_screen, parse_manifest_name, parse_running_app, parse_selection, AppId,
        ArtPresence, ArtworkScreen, GameName, Selection,
    };

    #[test]
    fn escaped_names_and_library_paths() {
        assert_eq!(
            parse_manifest_name(r#""name" "A \"quoted\" game""#)
                .unwrap()
                .as_str(),
            "A \"quoted\" game"
        );
        assert_eq!(
            super::parse_library_paths(r#""1" { "path" "/sd card" }"#).collect::<Vec<_>>(),
            ["/sd card"]
        );
    }

    fn app(id: u32, name: Option<&str>) -> Selection {
        Selection::App {
            id: AppId::new(id).unwrap(),
            name: name.map(|name| GameName::new(name).unwrap()),
        }
    }

    #[test]
    fn appid_zero_is_none() {
        assert!(AppId::new(0).is_err());
        assert_eq!(parse_selection("appid=0\n").unwrap(), Selection::None);
        assert_eq!(parse_selection("name=Dota 2\n").unwrap(), Selection::None);
        assert_eq!(
            parse_selection("appid=0\nname=Dota 2\n").unwrap(),
            Selection::None
        );
    }

    #[test]
    fn non_numeric_appid_is_an_error() {
        assert!(parse_selection("appid=dota\n").is_err());
        assert!(parse_running_app("\"RunningAppID\" \"dota\"").is_err());
    }

    #[test]
    fn selection_file_names_the_app() {
        assert_eq!(
            parse_selection("appid=570\nname=Dota 2\n").unwrap(),
            app(570, Some("Dota 2"))
        );
    }

    #[test]
    fn running_app_id_570_is_app() {
        let registry = "\
\"Registry\"
{
\t\"HKCU\"
\t{
\t\t\"Software\"
\t\t{
\t\t\t\"Valve\"
\t\t\t{
\t\t\t\t\"Steam\"
\t\t\t\t{
\t\t\t\t\t\"RunningAppID\"\t\t\"570\"
\t\t\t\t}
\t\t\t}
\t\t}
\t}
}
";
        assert_eq!(parse_running_app(registry).unwrap(), app(570, None));
    }

    #[test]
    fn running_app_id_zero_is_none() {
        assert_eq!(
            parse_running_app("\"RunningAppID\"\t\t\"0\"").unwrap(),
            Selection::None
        );
        assert_eq!(
            parse_running_app("\"User\" \"nobody\"").unwrap(),
            Selection::None
        );
    }

    #[test]
    fn manifest_name() {
        let manifest = "\
\"AppState\"
{
\t\"appid\"\t\t\"570\"
\t\"name\"\t\t\"Dota 2\"
}
";
        assert_eq!(parse_manifest_name(manifest).unwrap().as_str(), "Dota 2");
        assert!(parse_manifest_name("\"AppState\" {}").is_none());
    }

    #[test]
    fn game_name_rejects_empty_newline_and_nul() {
        assert!(GameName::new("").is_err());
        assert!(GameName::new("Dota\n2").is_err());
        assert!(GameName::new("Do\0ta").is_err());
        assert_eq!(
            parse_selection("appid=570\nname=\n").unwrap(),
            app(570, None)
        );
    }

    #[test]
    fn artwork_screen_table() {
        let named = app(570, Some("Dota 2"));
        let cases = [
            (Selection::None, ArtPresence::Present, ArtworkScreen::NoGame),
            (Selection::None, ArtPresence::Absent, ArtworkScreen::NoGame),
            (
                named.clone(),
                ArtPresence::Present,
                ArtworkScreen::Shown {
                    id: AppId::new(570).unwrap(),
                    name: Some(GameName::new("Dota 2").unwrap()),
                },
            ),
            (
                named,
                ArtPresence::Absent,
                ArtworkScreen::MissingArt {
                    id: AppId::new(570).unwrap(),
                    name: Some(GameName::new("Dota 2").unwrap()),
                },
            ),
        ];
        for (selection, art, expected) in cases {
            assert_eq!(artwork_screen(selection, art), expected);
        }
    }

    #[test]
    fn title_suffix() {
        let id = AppId::new(730).unwrap();
        let name = Some(GameName::new("Counter-Strike 2").unwrap());
        assert_eq!(ArtworkScreen::NoGame.title_suffix(), "No game");
        assert_eq!(
            ArtworkScreen::Shown {
                id,
                name: name.clone()
            }
            .title_suffix(),
            "730"
        );
        assert_eq!(
            ArtworkScreen::MissingArt { id, name }.title_suffix(),
            "730 no art"
        );
    }
}
