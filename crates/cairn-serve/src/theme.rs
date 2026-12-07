//! The look of the web app. The look belongs to a device, so it is in the
//! config file of the computer that runs the server, and not in the vault.
//! The config file sets the default, and each browser can choose another
//! look and keep it.
//!
//! A theme changes the colors, the fonts, the corners, the borders, and the
//! shadows. It does not change the layout. `web/app.css` has the values of
//! each theme.

use serde::{Deserialize, Serialize};

/// The set of colors, fonts, and shapes of the web app.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    /// The default look of Cairn.
    #[default]
    Cairn,
    /// The colors and the shapes of Material Design 3.
    Material,
}

/// Light colors, dark colors, or the colors that the system asks for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// The colors follow the setting of the system.
    #[default]
    Auto,
    Light,
    Dark,
}
