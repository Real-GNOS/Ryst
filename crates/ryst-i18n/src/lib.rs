#![deny(unsafe_code)]
#![warn(missing_docs)]

//! Fluent-backed localisation for Ryst.
//!
//! Every user-visible string in Ryst lives in `locales/<tag>/ryst.ftl` and is
//! looked up through [`I18n::text`]. `zh-CN` is the source language: a message
//! exists there first, and the other locales are translations of it. See
//! `AGENTS.md` §4 for the naming rules.
//!
//! ```no_run
//! use ryst_i18n::I18n;
//!
//! let i18n = I18n::load("locales", "zh-TW").unwrap();
//! println!("{}", i18n.text("ryst-title", None));
//! ```

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use fluent_bundle::{FluentBundle, FluentResource};
use unic_langid::LanguageIdentifier;

/// Re-exported so callers can build message arguments without depending on
/// `fluent-bundle` themselves — one dependency for "use the localisation layer".
pub use fluent_bundle::FluentArgs;

/// The locale every message is authored in first.
pub const SOURCE_LOCALE: &str = "zh-CN";

/// Locales that ship in the repository. Adding a language means adding its
/// directory and appending it here; nothing else in the code changes.
pub const SHIPPED_LOCALES: &[&str] = &["zh-CN", "en-US", "zh-TW"];

/// The one file each locale directory must contain.
pub const CATALOG_FILE: &str = "ryst.ftl";

/// Failures that can happen while loading a catalog.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A catalog file could not be read.
    #[error("cannot read {path}: {source}")]
    Io {
        /// The file that failed.
        path: PathBuf,
        /// The underlying error.
        #[source]
        source: io::Error,
    },
    /// A catalog file is not valid Fluent.
    #[error("{locale}: {} Fluent syntax error(s), the first one: {first}", errors.len())]
    Syntax {
        /// Locale whose file failed to parse.
        locale: String,
        /// Human readable parser errors.
        errors: Vec<String>,
        /// The first error, repeated for the one-line message above.
        first: String,
    },
    /// Fluent parsed the file but refused to add a resource to the bundle.
    #[error("{locale}: Fluent rejected the resource: {detail}")]
    Bundle {
        /// Locale whose resource was rejected.
        locale: String,
        /// Flattened Fluent errors.
        detail: String,
    },
    /// The source locale itself is missing; nothing can be shown.
    #[error("the source catalog {0} is missing")]
    MissingSource(String),
}

/// A loaded catalog plus its fallback chain.
pub struct I18n {
    locale: LanguageIdentifier,
    bundle: FluentBundle<FluentResource>,
    fallback: FluentBundle<FluentResource>,
}

impl I18n {
    /// Load `requested` from `dir`, falling back to [`SOURCE_LOCALE`].
    ///
    /// `dir` is the directory holding `<tag>/ryst.ftl`, normally the repository
    /// `locales/`. `requested` may be a full tag (`zh-TW`), a bare language
    /// (`zh`, `en`) or anything else; see [`negotiate`].
    pub fn load(dir: impl AsRef<Path>, requested: &str) -> Result<Self, Error> {
        let dir = dir.as_ref();
        let locale = negotiate(Some(requested));
        if !SHIPPED_LOCALES.contains(&SOURCE_LOCALE) {
            return Err(Error::MissingSource(SOURCE_LOCALE.to_owned()));
        }
        let requested_tag = locale.to_string();
        let fallback = bundle_for(dir, SOURCE_LOCALE)?;
        let bundle = if requested_tag == SOURCE_LOCALE {
            bundle_for(dir, SOURCE_LOCALE)?
        } else {
            bundle_for(dir, &requested_tag)?
        };
        Ok(Self {
            locale,
            bundle,
            fallback,
        })
    }

    /// The locale actually in use after negotiation.
    #[must_use]
    pub fn locale(&self) -> &LanguageIdentifier {
        &self.locale
    }

    /// Look `id` up and format it.
    ///
    /// Falls back to the source locale, then to the id itself, so a missing
    /// translation degrades to Chinese rather than to an English placeholder.
    /// Never returns panic-inducing errors: a broken pattern yields the id.
    #[must_use]
    pub fn text(&self, id: &str, args: Option<&FluentArgs>) -> String {
        format_in(&self.bundle, id, args)
            .or_else(|| format_in(&self.fallback, id, args))
            .unwrap_or_else(|| id.to_owned())
    }

    /// Whether the active catalog defines `id`.
    #[must_use]
    pub fn has(&self, id: &str) -> bool {
        self.bundle.get_message(id).is_some() || self.fallback.get_message(id).is_some()
    }
}

/// Turn a requested tag into the closest shipped locale.
///
/// `zh-TW`/`zh-HK`/`zh-MO` keep traditional Chinese; any other `zh` becomes the
/// source locale; `en` in any form becomes `en-US`; a tag that names a language
/// we do not ship becomes `en-US`, because a reader of that language is better
/// served by English than by Chinese. With no request at all the environment
/// (`LC_ALL`, `LC_MESSAGES`, `LANG`) decides, then `zh-CN`.
#[must_use]
pub fn negotiate(request: Option<&str>) -> LanguageIdentifier {
    let raw = request
        .map(str::to_owned)
        .or_else(env_locale)
        .unwrap_or_else(|| SOURCE_LOCALE.to_owned());
    let Some(tag) = parse_tag(&raw) else {
        return SOURCE_LOCALE.parse().expect("source locale is valid");
    };
    let language = tag.language.as_str();
    let region = tag.region.map(|r| r.to_string().to_uppercase());
    let pick = match (language, region.as_deref()) {
        ("zh", Some("TW" | "HK" | "MO")) => "zh-TW",
        ("zh", _) => "zh-CN",
        ("en", _) => "en-US",
        // A reader of a language we do not ship is better served by English
        // than by a wall of Chinese.
        _ => "en-US",
    };
    pick.parse().expect("shipped locale is valid")
}

/// Parse what the environment actually contains: `en_GB.UTF-8`,
/// `zh_TW.Big5@stroke`, `zh-CN`. The `.codeset` and `@modifier` halves are
/// POSIX locale syntax, not part of a BCP-47 tag, so they are cut before
/// parsing; underscores become hyphens.
fn parse_tag(raw: &str) -> Option<LanguageIdentifier> {
    let stripped: String = raw.chars().take_while(|c| *c != '.' && *c != '@').collect();
    let normalized = stripped.replace('_', "-").trim().to_owned();
    if let Ok(tag) = normalized.parse::<LanguageIdentifier>() {
        return Some(tag);
    }
    // Last resort: a language subtag on its own ("zh"), so a garbled string
    // still lands on the right language instead of the source locale.
    let language = normalized.split('-').next()?;
    language.parse::<LanguageIdentifier>().ok()
}

/// Path to the in-repository `locales/` directory, for development builds.
#[must_use]
pub fn dev_locales_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../locales")
}

fn env_locale() -> Option<String> {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|key| std::env::var(key).ok())
        .find(|value| !value.is_empty() && value != "C" && value != "POSIX")
}

fn bundle_for(dir: &Path, tag: &str) -> Result<FluentBundle<FluentResource>, Error> {
    let path = dir.join(tag).join(CATALOG_FILE);
    let source = fs::read_to_string(&path).map_err(|source| Error::Io { path, source })?;
    let resource = FluentResource::try_new(source).map_err(|(_, errors)| Error::Syntax {
        locale: tag.to_owned(),
        first: errors.first().map(ToString::to_string).unwrap_or_default(),
        errors: errors.iter().map(ToString::to_string).collect(),
    })?;
    let tag_id: LanguageIdentifier = tag.parse().expect("locale tag is valid");
    let mut bundle = FluentBundle::new(vec![tag_id]);
    // Terminal output is plain text; Unicode bidi isolates would show up as
    // stray characters in every string.
    bundle.set_use_isolating(false);
    bundle
        .add_resource(resource)
        .map_err(|errors| Error::Bundle {
            locale: tag.to_owned(),
            detail: errors
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("; "),
        })?;
    Ok(bundle)
}

fn format_in(
    bundle: &FluentBundle<FluentResource>,
    id: &str,
    args: Option<&FluentArgs>,
) -> Option<String> {
    let message = bundle.get_message(id)?;
    let pattern = message.value()?;
    let mut errors = Vec::new();
    let text = bundle.format_pattern(pattern, args, &mut errors);
    if errors.is_empty() {
        Some(text.into_owned())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn negotiation_covers_the_shipped_set() {
        assert_eq!(negotiate(Some("zh-TW")).to_string(), "zh-TW");
        assert_eq!(negotiate(Some("zh_HK")).to_string(), "zh-TW");
        assert_eq!(negotiate(Some("zh")).to_string(), "zh-CN");
        assert_eq!(negotiate(Some("zh_CN.UTF-8")).to_string(), "zh-CN");
        assert_eq!(negotiate(Some("en")).to_string(), "en-US");
        assert_eq!(negotiate(Some("en_GB.UTF-8")).to_string(), "en-US");
        assert_eq!(negotiate(Some("ja-JP")).to_string(), "en-US");
        assert_eq!(negotiate(Some("not a tag")).to_string(), "zh-CN");
    }

    #[test]
    fn every_shipped_locale_loads() {
        let dir = dev_locales_dir();
        for tag in SHIPPED_LOCALES {
            let i18n = I18n::load(&dir, tag).unwrap_or_else(|e| panic!("{tag}: {e}"));
            assert!(i18n.has("ryst-title"), "{tag} has no ryst-title");
            assert!(!i18n.text("ryst-title", None).is_empty());
        }
    }

    #[test]
    fn plural_forms_are_language_specific() {
        let dir = dev_locales_dir();
        let mut args = FluentArgs::new();
        args.set("count", 0_i64);
        let zh = I18n::load(&dir, "zh-CN")
            .unwrap()
            .text("board-unread", Some(&args));
        args.set("count", 3_i64);
        let zh3 = I18n::load(&dir, "zh-CN")
            .unwrap()
            .text("board-unread", Some(&args));
        assert_ne!(zh, zh3, "zh-CN plural branch did not change with count");
        assert!(zh3.contains('3'));
    }

    #[test]
    fn a_missing_id_degrades_to_the_id_itself() {
        let i18n = I18n::load(dev_locales_dir(), "zh-CN").unwrap();
        assert_eq!(i18n.text("no.such.message", None), "no.such.message");
    }
}
