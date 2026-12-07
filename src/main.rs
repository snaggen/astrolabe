#![deny(warnings)]

mod app;
mod cli;
mod config;
mod db;
mod experimental_features;
mod filter_engine;
mod filter_lists;
mod frosted;
mod incognito;
mod lift;
mod migrate;
mod mpris;
mod notifications;
mod pages;
mod tabs;
mod thumbnails;
mod url_bar;
mod user_content;
#[cfg(feature = "webdriver")]
mod webdriver;

use clap::Parser as _;
use libcosmic::app::Settings;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Note: do not initialize tracing_subscriber here. Servo sets its own global
    // log::logger early in app startup; a second set_logger call panics.

    // Bad arguments, --help and --version all exit here, before the engine starts.
    let options = cli::Cli::parse();

    // Before anything reads or creates the data directories.
    migrate::migrate_from_cosmic_web();

    // Directory overrides must land before anything reads the defaults.
    if let Some(dir) = options.profile_dir.clone() {
        db::set_profile_dir(dir);
    }
    if let Some(dir) = options.userscripts_dir.clone() {
        user_content::set_scripts_dir(dir);
    }

    // Read the browser configuration and start the web engine before the window
    // exists, so Servo comes up while libcosmic builds the window and its GPU
    // context. Anything Servo only reads at start-up is applied inside it.
    let flags = app::load_config_and_start_engine(options);

    let incognito = flags.cli.incognito;
    // The interface font comes from the active COSMIC theme.
    let mut settings = Settings::default().size((1280.0, 800.0).into());
    if incognito {
        settings = settings.theme(incognito::theme());
    }

    libcosmic::app::run::<app::App>(settings, flags)?;
    Ok(())
}
