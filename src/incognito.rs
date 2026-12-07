//! Private (incognito) windows.
//!
//! Servo runs one engine per process, with one cookie jar and one storage
//! directory, so a private window cannot share a process with normal ones. Each
//! private window is therefore its own `astrolabe --private` process. That
//! process gives Servo no profile directory, so cookies, web storage and caches
//! go to temporary directories Servo deletes when it shuts down, and it keeps
//! history, bookmarks and site settings in an in-memory database.

use std::ffi::OsString;
use std::sync::Arc;

use cosmic_config::CosmicConfigEntry as _;
use libcosmic::cosmic_theme::ThemeBuilder;
use libcosmic::cosmic_theme::palette::{Srgb, Srgba};
use libcosmic::widget;
use url::Url;

/// Window background of a private window: a deep purple, so it cannot be
/// mistaken for a normal window.
const BACKGROUND: Srgba = Srgba::new(0.17, 0.05, 0.28, 1.0);

/// Accent of a private window, light enough to stand out against
/// [`BACKGROUND`].
const ACCENT: Srgb = Srgb::new(0.76, 0.52, 1.0);

/// The theme of a private window: the user's dark COSMIC theme with a purple
/// header, border and background. Starting from the user's own theme keeps
/// their fonts, corner radii and spacing.
///
/// It is a custom theme, so libcosmic keeps it when the desktop theme changes.
pub fn theme() -> libcosmic::Theme {
    let theme = user_dark_theme()
        .bg_color(BACKGROUND)
        .accent(ACCENT)
        .build();
    libcosmic::Theme::custom(Arc::new(theme))
}

/// The user's dark theme settings, or COSMIC's default dark theme if they
/// cannot be read.
fn user_dark_theme() -> ThemeBuilder {
    let Ok(config) = ThemeBuilder::dark_config() else {
        return ThemeBuilder::dark();
    };
    ThemeBuilder::get_entry(&config).unwrap_or_else(|(errors, builder)| {
        for error in errors.into_iter().filter(cosmic_config::Error::is_err) {
            tracing::warn!("Error reading the dark theme for incognito windows: {error}");
        }
        builder
    })
}

/// Header marker of a private window: the private-browsing icon and a label,
/// in the accent colour.
pub fn header_badge<'a, Message: 'static>() -> libcosmic::Element<'a, Message> {
    let spacing = libcosmic::theme::spacing();
    let icon = widget::icon::from_name("view-private-symbolic")
        .size(16)
        .icon()
        .class(libcosmic::theme::Svg::custom(|theme| {
            libcosmic::iced::widget::svg::Style {
                color: Some(theme.cosmic().accent_text_color().into()),
            }
        }));
    let label = widget::text::body("Private").class(libcosmic::theme::Text::Accent);
    widget::row::with_children(vec![icon.into(), label.into()])
        .spacing(spacing.space_xxs)
        .padding([0, spacing.space_xs])
        .align_y(libcosmic::iced::Alignment::Center)
        .into()
}

/// Start a new private window, loading `url` or the startup page.
///
/// The window is a separate process that runs on its own, so a failure to
/// start it is logged rather than returned.
pub fn open_window(url: Option<&Url>) {
    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(e) => {
            tracing::error!("Cannot find the browser executable to open a private window: {e}");
            return;
        }
    };
    match std::process::Command::new(exe)
        .args(window_args(url))
        .spawn()
    {
        // Wait on a thread of its own so the exited window does not linger as
        // a zombie process while this one keeps running.
        Ok(mut child) => {
            let reaper = std::thread::Builder::new()
                .name("incognito-window".to_owned())
                .spawn(move || child.wait());
            if let Err(e) = reaper {
                tracing::warn!("Cannot wait for the private window process: {e}");
            }
        }
        Err(e) => tracing::error!("Failed to open a private window: {e}"),
    }
}

/// Command-line arguments for a private window process opening `url`.
fn window_args(url: Option<&Url>) -> Vec<OsString> {
    let mut args = vec![OsString::from("--private")];
    if let Some(url) = url {
        // `--` keeps a URL from being read as an option.
        args.push(OsString::from("--"));
        args.push(OsString::from(url.as_str()));
    }
    args
}

#[cfg(test)]
mod tests {
    use clap::Parser as _;

    use super::*;
    use crate::cli::Cli;

    /// Parse the arguments the way the started process will.
    fn parse(args: Vec<OsString>) -> Cli {
        let argv = std::iter::once(OsString::from("astrolabe")).chain(args);
        Cli::try_parse_from(argv).expect("private window arguments should parse")
    }

    #[test]
    fn private_window_without_url_opens_the_startup_page() {
        let cli = parse(window_args(None));
        assert!(cli.incognito);
        assert_eq!(cli.url, None);
    }

    #[test]
    fn private_window_opens_the_given_url() {
        let url = Url::parse("https://example.com/a?b=c#d").expect("valid url");
        let cli = parse(window_args(Some(&url)));
        assert!(cli.incognito);
        assert_eq!(cli.url, Some(url));
    }
}
