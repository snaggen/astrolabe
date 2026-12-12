//! The experimental web-platform features offered on the settings page: how
//! each is presented, which are on by default, and pushing the choice to the
//! engine.

use astrolabe_webview::ExperimentalFeature;

use crate::config::BrowserConfig;

/// The settings group a feature is listed under.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    WebApis,
    Graphics,
    Css,
    Performance,
}

impl Group {
    /// Every group, in display order.
    pub const ALL: &'static [Group] = &[
        Group::WebApis,
        Group::Graphics,
        Group::Css,
        Group::Performance,
    ];

    /// The heading shown above the group.
    pub fn title(self) -> &'static str {
        match self {
            Group::WebApis => "Web APIs",
            Group::Graphics => "Graphics",
            Group::Css => "CSS and layout",
            Group::Performance => "Performance measurement",
        }
    }
}

/// How a feature is presented on the settings page.
pub struct FeatureInfo {
    pub feature: ExperimentalFeature,
    pub group: Group,
    pub title: &'static str,
    pub description: &'static str,
}

const fn info(
    feature: ExperimentalFeature,
    group: Group,
    title: &'static str,
    description: &'static str,
) -> FeatureInfo {
    FeatureInfo {
        feature,
        group,
        title,
        description,
    }
}

/// Every feature, in display order within its group.
pub const CATALOGUE: &[FeatureInfo] = {
    use ExperimentalFeature as F;
    use Group as G;
    &[
        info(
            F::IntersectionObserver,
            G::WebApis,
            "IntersectionObserver",
            "Lets pages react when elements scroll into view. Used for lazy loading by many news and shopping sites.",
        ),
        info(
            F::IndexedDb,
            G::WebApis,
            "IndexedDB",
            "Structured storage that web apps use to work offline and keep data between visits.",
        ),
        info(
            F::ExecCommand,
            G::WebApis,
            "Rich text editing",
            "document.execCommand(), which many WYSIWYG editors need to accept typing and formatting.",
        ),
        info(
            F::AsyncClipboard,
            G::WebApis,
            "Async Clipboard API",
            "Lets pages read and write clipboard text through navigator.clipboard.",
        ),
        info(
            F::FontFace,
            G::WebApis,
            "CSS Font Loading API",
            "Lets pages load web fonts from script with FontFace.",
        ),
        info(
            F::ServiceWorker,
            G::WebApis,
            "Service workers",
            "Background scripts that let web apps work offline and cache their own resources.",
        ),
        info(
            F::CookieStore,
            G::WebApis,
            "Cookie Store API",
            "Asynchronous cookie access through cookieStore.",
        ),
        info(
            F::CredentialManagement,
            G::WebApis,
            "Credential Management API",
            "Lets sites store and request sign-in credentials through navigator.credentials.",
        ),
        info(
            F::EntriesApi,
            G::WebApis,
            "File and Directory Entries API",
            "Access to dropped folders and their contents.",
        ),
        info(
            F::Sanitizer,
            G::WebApis,
            "HTML Sanitizer API",
            "Built-in removal of unsafe markup from HTML that pages insert.",
        ),
        info(
            F::ProtocolHandlers,
            G::WebApis,
            "Protocol handlers",
            "Lets sites register as handlers for links such as mailto: with registerProtocolHandler().",
        ),
        info(
            F::WakeLock,
            G::WebApis,
            "Screen Wake Lock API",
            "Lets pages ask to keep the screen on, for example while showing a recipe.",
        ),
        info(
            F::VisualViewport,
            G::WebApis,
            "Visual Viewport API",
            "Tells pages which part of the layout is visible when zoomed.",
        ),
        info(
            F::WebAnimations,
            G::WebApis,
            "Web Animations API",
            "Script-driven animations with element.animate().",
        ),
        info(
            F::WebGl2,
            G::Graphics,
            "WebGL 2",
            "The newer WebGL version used by many 3D sites, maps and games.",
        ),
        info(
            F::WebGpu,
            G::Graphics,
            "WebGPU",
            "Modern GPU graphics and compute API.",
        ),
        info(
            F::OffscreenCanvas,
            G::Graphics,
            "OffscreenCanvas",
            "Canvas drawing outside the page, for example in workers.",
        ),
        info(
            F::CanvasCapture,
            G::Graphics,
            "Canvas capture",
            "Records a canvas as a video stream with captureStream().",
        ),
        info(
            F::ContainerQueries,
            G::Css,
            "Container queries",
            "Styles that adapt to the size of their container instead of the window.",
        ),
        info(
            F::HasSelector,
            G::Css,
            "The :has() selector",
            "Styles an element by what it contains. Many sites need it for their layout. Styles may not update when a page changes itself afterwards.",
        ),
        info(
            F::CssColumns,
            G::Css,
            "Multi-column layout",
            "Flows text into several columns, as in newspapers.",
        ),
        info(
            F::FontVariations,
            G::Css,
            "Variable fonts",
            "Single font files with adjustable weight, width and other axes.",
        ),
        info(
            F::CssWritingModes,
            G::Css,
            "Writing modes",
            "Vertical text, as used for Chinese, Japanese and Korean.",
        ),
        info(
            F::AspectRatio,
            G::Css,
            "Aspect ratio",
            "aspect-ratio on any element, for boxes that keep their proportions such as video embeds and cards.",
        ),
        info(
            F::BackdropFilter,
            G::Css,
            "Backdrop filter",
            "backdrop-filter, which blurs or tints what lies behind an element, as in frosted-glass headers.",
        ),
        info(
            F::WebkitTextFillColor,
            G::Css,
            "Text fill color",
            "-webkit-text-fill-color, which many sites use for gradient text.",
        ),
        info(
            F::EllipseCorners,
            G::Css,
            "Elliptical corners",
            "border-radius with different horizontal and vertical radii.",
        ),
        info(
            F::AdoptedStyleSheets,
            G::Css,
            "Constructable stylesheets",
            "Stylesheets created from script and shared through adoptedStyleSheets, used by web components.",
        ),
        info(
            F::MathMl,
            G::Css,
            "MathML",
            "Renders mathematical notation written in MathML.",
        ),
        info(
            F::LargestContentfulPaint,
            G::Performance,
            "Largest Contentful Paint",
            "Reports to pages when their main content has been drawn.",
        ),
        info(
            F::ContainerTiming,
            G::Performance,
            "Container Timing",
            "Reports to pages when parts of them have been drawn.",
        ),
    ]
};

/// Features on until the user changes them: those servoshell turns on with
/// `--enable-experimental-web-platform-features`, plus `:has()`, without which
/// sites such as aftonbladet.se lay out their content off-screen.
const ON_BY_DEFAULT: &[ExperimentalFeature] = &[
    ExperimentalFeature::AspectRatio,
    ExperimentalFeature::AsyncClipboard,
    ExperimentalFeature::BackdropFilter,
    ExperimentalFeature::ContainerQueries,
    ExperimentalFeature::CssColumns,
    ExperimentalFeature::CssWritingModes,
    ExperimentalFeature::EllipseCorners,
    ExperimentalFeature::EntriesApi,
    ExperimentalFeature::ExecCommand,
    ExperimentalFeature::FontFace,
    ExperimentalFeature::FontVariations,
    ExperimentalFeature::HasSelector,
    ExperimentalFeature::IndexedDb,
    ExperimentalFeature::IntersectionObserver,
    ExperimentalFeature::OffscreenCanvas,
    ExperimentalFeature::ProtocolHandlers,
    ExperimentalFeature::Sanitizer,
    ExperimentalFeature::WebGl2,
    ExperimentalFeature::WebGpu,
];

/// Features added to [`ON_BY_DEFAULT`] after users already had a stored
/// choice, one entry per revision. A stored configuration keeps its own list,
/// so these are switched on once in it by [`upgrade_defaults`]. Append a new
/// entry whenever a feature joins [`ON_BY_DEFAULT`]; never edit old ones.
const ADDED_DEFAULTS: &[&[ExperimentalFeature]] = &[
    // Revision 1: Servo 0.9.
    &[
        ExperimentalFeature::AspectRatio,
        ExperimentalFeature::BackdropFilter,
    ],
    // Revision 2: servoshell's experimental mode gained these after Servo 0.8.
    &[
        ExperimentalFeature::CssWritingModes,
        ExperimentalFeature::EntriesApi,
    ],
];

/// The revision of [`ADDED_DEFAULTS`] a fully upgraded configuration is at.
fn latest_defaults_revision() -> u32 {
    u32::try_from(ADDED_DEFAULTS.len()).unwrap_or(u32::MAX)
}

/// Switches on, in `config`, the default features added since its stored
/// revision, and saves the result through `handle`.
///
/// Runs once per addition: a feature the user switches off afterwards stays
/// off, since the revision has moved past it.
pub fn upgrade_defaults(config: &mut BrowserConfig, handle: Option<&cosmic_config::Config>) {
    let Some(enabled) = with_added_defaults(
        &config.experimental_features,
        config.experimental_defaults_revision,
    ) else {
        return;
    };
    let revision = latest_defaults_revision();
    let Some(handle) = handle else {
        config.experimental_features = enabled;
        config.experimental_defaults_revision = revision;
        return;
    };
    let saved = config
        .set_experimental_features(handle, enabled)
        .and_then(|_| config.set_experimental_defaults_revision(handle, revision));
    if let Err(e) = saved {
        tracing::warn!("Could not save the upgraded experimental features: {e}");
    }
}

/// `enabled` with the features added after `revision` switched on, or `None`
/// if the configuration is already at the latest revision.
fn with_added_defaults(enabled: &[String], revision: u32) -> Option<Vec<String>> {
    let pending = ADDED_DEFAULTS.get(usize::try_from(revision).ok()?..)?;
    if pending.is_empty() {
        return None;
    }
    let mut enabled = enabled.to_vec();
    for feature in pending.iter().copied().flatten() {
        let name = feature.pref_name();
        if !enabled.iter().any(|n| n == name) {
            enabled.push(name.to_string());
        }
    }
    Some(enabled)
}

/// The stored form of the default choice: the preference names of the
/// features on by default.
pub fn default_enabled() -> Vec<String> {
    ON_BY_DEFAULT
        .iter()
        .map(|f| f.pref_name().to_string())
        .collect()
}

/// Switches every feature on or off in the engine as `config` says.
///
/// Before the engine starts this sets what the first page load sees;
/// afterwards it takes effect on the next page load.
pub fn apply(config: &BrowserConfig) {
    for &feature in ExperimentalFeature::ALL {
        astrolabe_webview::set_experimental_feature(
            feature,
            config.experimental_feature_enabled(feature),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogue_lists_every_feature_once() {
        for &feature in ExperimentalFeature::ALL {
            let count = CATALOGUE.iter().filter(|i| i.feature == feature).count();
            assert_eq!(count, 1, "{feature:?}");
        }
        assert_eq!(CATALOGUE.len(), ExperimentalFeature::ALL.len());
    }

    #[test]
    fn every_group_has_features() {
        for &group in Group::ALL {
            assert!(CATALOGUE.iter().any(|i| i.group == group), "{group:?}");
        }
    }

    #[test]
    fn default_config_enables_exactly_the_default_features() {
        let config = BrowserConfig::default();
        for &feature in ExperimentalFeature::ALL {
            assert_eq!(
                config.experimental_feature_enabled(feature),
                ON_BY_DEFAULT.contains(&feature),
                "{feature:?}"
            );
        }
    }

    #[test]
    fn added_defaults_are_on_by_default() {
        for feature in ADDED_DEFAULTS.iter().copied().flatten() {
            assert!(ON_BY_DEFAULT.contains(feature), "{feature:?}");
        }
    }

    // A configuration stored before revision 1 gets the new defaults, keeps
    // the user's own choices, and is not upgraded a second time.
    #[test]
    fn upgrade_adds_new_defaults_once_and_keeps_user_choices() {
        let mut config = BrowserConfig {
            experimental_features: vec!["dom_indexeddb_enabled".to_string()],
            experimental_defaults_revision: 0,
            ..BrowserConfig::default()
        };
        upgrade_defaults(&mut config, None);

        assert!(config.experimental_feature_enabled(ExperimentalFeature::IndexedDb));
        assert!(config.experimental_feature_enabled(ExperimentalFeature::AspectRatio));
        assert!(config.experimental_feature_enabled(ExperimentalFeature::BackdropFilter));
        // Off before and not a later addition, so the user's choice stands.
        assert!(!config.experimental_feature_enabled(ExperimentalFeature::WebGpu));
        assert_eq!(
            config.experimental_defaults_revision,
            latest_defaults_revision()
        );

        // Switched off after the upgrade: stays off.
        config
            .experimental_features
            .retain(|n| n != ExperimentalFeature::AspectRatio.pref_name());
        upgrade_defaults(&mut config, None);
        assert!(!config.experimental_feature_enabled(ExperimentalFeature::AspectRatio));
    }

    // A configuration already at revision 1 gets only the later additions.
    #[test]
    fn upgrade_applies_only_revisions_after_the_stored_one() {
        let mut config = BrowserConfig {
            experimental_features: Vec::new(),
            experimental_defaults_revision: 1,
            ..BrowserConfig::default()
        };
        upgrade_defaults(&mut config, None);

        assert!(config.experimental_feature_enabled(ExperimentalFeature::CssWritingModes));
        assert!(config.experimental_feature_enabled(ExperimentalFeature::EntriesApi));
        assert!(!config.experimental_feature_enabled(ExperimentalFeature::AspectRatio));
    }

    #[test]
    fn upgrading_a_new_configuration_changes_only_the_revision() {
        let mut config = BrowserConfig::default();
        upgrade_defaults(&mut config, None);
        assert_eq!(config.experimental_features, default_enabled());
        assert_eq!(
            config.experimental_defaults_revision,
            latest_defaults_revision()
        );
    }

    #[test]
    fn revision_beyond_the_table_is_left_alone() {
        assert_eq!(with_added_defaults(&[], u32::MAX), None);
    }

    #[test]
    fn intersection_observer_is_on_by_default() {
        // Its absence breaks common news sites, which is why this page exists.
        assert!(
            BrowserConfig::default()
                .experimental_feature_enabled(ExperimentalFeature::IntersectionObserver)
        );
    }
}
