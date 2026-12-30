//! What the user has chosen, kept from one start to the next.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::Duration;

use sanderling::whole_file;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use url::Url;

use crate::appearance::Appearance;
use crate::printing::Paper;

pub const FILE: &str = "settings.json";
/// A copy of one that could not be read.
const DAMAGED: &str = "settings.damaged.json";
const SLEEP_AFTER_MINUTES: f32 = 10.0;

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Settings {
    /// The address of a search, with `address::WORDS` for the words. None is Brave Search.
    pub search: Option<String>,
    /// What opens when the browser starts. None of them is an empty tab.
    pub start_pages: Vec<Url>,
    /// Whether the tabs that were open when the browser closed open again when it starts.
    pub reopen_tabs: bool,
    /// Whether the browser is light or dark. None is as the system is.
    pub appearance: Option<Appearance>,
    /// Whether the window has the system's title bar, and not our own with the tabs in it. On
    /// Linux it counts at once, elsewhere from the next start.
    pub system_frame: bool,
    /// How large the window was when the browser closed: the width and the height, without the
    /// scale of the screen. If it was maximized, the size that it goes back to. None is the usual
    /// size.
    pub window_size: Option<(f64, f64)>,
    /// Whether the window was maximized then.
    pub is_maximized: bool,
    /// Whether the tabs are in a list at the side, and not in a row at the top.
    pub vertical_tabs: bool,
    /// Whether that list shows only the icons.
    pub narrow_tabs: bool,
    /// How wide it is otherwise.
    pub tabs_width: Option<f64>,
    /// How wide the side panel of extensions is.
    pub panel_width: Option<f64>,
    /// None is the system's folder for downloads.
    pub downloads: Option<PathBuf>,
    /// How large pages are, where 1 is normal.
    pub zoom: Option<f32>,
    /// How large the browser's own text, buttons and menus are, where 1 is normal.
    pub interface_size: Option<f64>,
    /// How long a tab that is not looked at stays in memory. None is 10 minutes, and 0 for ever.
    pub sleep_after_minutes: Option<f32>,
    /// Whether ads and trackers are blocked. None is yes.
    pub ad_blocking: Option<bool>,
    /// The sites that may show ads anyway, such as `example.com`.
    pub ads_allowed_on: Vec<String>,
    /// Whether windows that pages open without a click are blocked. None is yes.
    pub pop_up_blocking: Option<bool>,
    /// The sites that may open them anyway, such as `example.com`.
    pub pop_ups_allowed_on: Vec<String>,
    /// The sites that may reach this computer and the network around it, such as `example.com`.
    /// Other sites on the internet cannot.
    pub local_network_allowed_on: Vec<String>,
    /// Whether the proxy counts that is set for the whole computer. None is yes. One that an
    /// extension has set counts in any case.
    pub system_proxy: Option<bool>,
    /// Whether pages can use WebGL. None is yes. For drivers that it does not work with.
    pub webgl: Option<bool>,
    /// Whether code can be pasted into the console (F12). The user has to allow it once.
    pub console_pasting: bool,
    /// Whether pages run in a sandbox. None is yes. For computers where it does not
    /// work: without it, a page that takes over the engine can reach everything the user can.
    pub sandbox: Option<bool>,
    /// Whether the page behind a link may be fetched before it is clicked, when the mouse is over it
    /// for a while. None is yes.
    pub guess_links: Option<bool>,
    /// Whether a site gets the machine code of its scripts that an earlier visit made, while the
    /// browser runs. None is yes. For the day when that code turns out to be wrong.
    pub machine_code: Option<bool>,
    /// Whether the pages that the user goes to are kept. None is yes.
    pub keep_history: Option<bool>,
    /// Whether new versions are looked for and installed. None is yes.
    pub updates: Option<bool>,
    /// Whether the browser reports once a day that it was used, see `usage.rs`. None is yes.
    pub usage_report: Option<bool>,
    /// Whether Ctrl+Tab goes through the tabs as they stand, and not to the last used one.
    pub tabs_in_order: bool,
    /// Where pages were printed last. An empty name is a PDF file.
    pub printer: Option<String>,
    /// None is the usual one of the country.
    pub paper: Option<Paper>,
    /// Whether the backgrounds of pages are printed.
    pub print_backgrounds: bool,
}

impl Settings {
    /// Returns None when there are none yet, as on the first start.
    pub fn load(folder: &Path) -> Option<Self> {
        let path = folder.join(FILE);
        let result = match whole_file::read(&path) {
            Err(error) if error.kind() == ErrorKind::NotFound => return None,
            Err(error) => Err(error),
            Ok(text) => Self::read(&text).map_err(|error| {
                // The next change writes over it, and something in it may be of use to someone.
                let _ = std::fs::copy(&path, folder.join(DAMAGED));
                error.into()
            }),
        };
        // A damaged file must not keep the browser from starting.
        Some(result.unwrap_or_else(|error| {
            eprintln!("sanderling: could not read the settings: {error}");
            Self::default()
        }))
    }

    /// Leaves out only the settings that it does not understand. After an update that did not
    /// start, an older version reads what the newer one wrote.
    fn read(text: &[u8]) -> serde_json::Result<Self> {
        let all: Map<String, Value> = serde_json::from_slice(text)?;
        let is_understood = |(name, value): &(String, Value)| {
            let alone = Map::from_iter([(name.clone(), value.clone())]);
            serde_json::from_value::<Self>(alone.into()).is_ok()
        };
        let known: Map<_, _> = all.into_iter().filter(is_understood).collect();
        serde_json::from_value(known.into())
    }

    pub fn interface_size(&self) -> f64 {
        self.interface_size.unwrap_or(1.0).clamp(0.5, 3.0)
    }

    /// How long a tab that is not looked at stays in memory. None is for ever.
    pub fn sleep_after(&self) -> Option<Duration> {
        let minutes = self.sleep_after_minutes.unwrap_or(SLEEP_AFTER_MINUTES);
        let limit = Duration::try_from_secs_f32(minutes * 60.0).ok();
        limit.filter(|limit| !limit.is_zero())
    }

    /// Keeps how large the window is, when the browser closes. The rest stays as it is in the file,
    /// which the user can have changed by hand since the browser has read it.
    pub fn save_window(
        folder: &Path,
        size: Option<(f64, f64)>,
        is_maximized: bool,
    ) -> std::io::Result<()> {
        // Without a file, the next start is still the first one, see `Browser::open`.
        let Some(before) = Self::load(folder) else {
            return Ok(());
        };
        let mut settings = before.clone();
        settings.window_size = size.or(before.window_size);
        settings.is_maximized = is_maximized;
        if settings == before {
            return Ok(());
        }
        settings.save(folder)
    }

    pub fn save(&self, folder: &Path) -> std::io::Result<()> {
        whole_file::write(&folder.join(FILE), &serde_json::to_vec_pretty(self)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_what_it_understands() {
        let text = br#"{"zoom": 1.5, "webgl": "sometimes", "appearance": "dark", "of_a_newer_version": [1], "ad_blocking": false}"#;
        let settings = Settings::read(text).unwrap();
        assert_eq!(settings.zoom, Some(1.5));
        assert_eq!(settings.webgl, None);
        assert_eq!(settings.appearance, Some(Appearance::Dark));
        assert_eq!(settings.ad_blocking, Some(false));
        assert!(Settings::read(b"{").is_err());
    }

    #[test]
    fn remembers_the_window() {
        let folder = std::env::temp_dir().join(format!("sanderling-window-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        // It does not take the place of the first start.
        Settings::save_window(&folder, Some((900.0, 700.0)), false).unwrap();
        assert_eq!(Settings::load(&folder), None);

        std::fs::write(folder.join(FILE), r#"{"zoom": 1.5}"#).unwrap();
        Settings::save_window(&folder, Some((900.0, 700.0)), false).unwrap();
        let mut expected = Settings {
            zoom: Some(1.5),
            window_size: Some((900.0, 700.0)),
            ..Settings::default()
        };
        assert_eq!(Settings::load(&folder), Some(expected.clone()));

        // Nobody has seen a size of its own, so the one from before stays.
        Settings::save_window(&folder, None, true).unwrap();
        expected.is_maximized = true;
        assert_eq!(Settings::load(&folder), Some(expected));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn damaged() {
        let folder =
            std::env::temp_dir().join(format!("sanderling-settings-{}", std::process::id()));
        assert_eq!(Settings::load(&folder), None);
        let settings = Settings {
            zoom: Some(1.5),
            ..Settings::default()
        };
        settings.save(&folder).unwrap();
        assert_eq!(Settings::load(&folder), Some(settings.clone()));

        // As older versions could leave it.
        std::fs::write(folder.join(FILE), "").unwrap();
        assert_eq!(Settings::load(&folder), Some(Settings::default()));
        std::fs::write(folder.join(FILE), r#"{"zoom": 1.5"#).unwrap();
        assert_eq!(Settings::load(&folder), Some(Settings::default()));
        settings.save(&folder).unwrap();
        let aside = std::fs::read(folder.join(DAMAGED)).unwrap();
        assert_eq!(aside, br#"{"zoom": 1.5"#);
        assert_eq!(Settings::load(&folder), Some(settings));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
