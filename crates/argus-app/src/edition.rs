//! What sets this edition apart from the Argus it is built on
//! (<https://github.com/Ray-lea/Argus>, AGPL-3.0-or-later). Changed by the
//! VieTask project, 2027-01: kept in one place, so that it is easy to check
//! and to carry over to a newer Argus.

use argus_core::i18n::Locale;

/// Whether the app looks for new versions and downloads them on its own.
/// From VieTask's own releases alone (`REPOSITORY`), and only what is signed
/// with VieTask's own key (`updater.pubkey` in resources/app.json): with no
/// key there the updater stays disabled.
pub const SELF_UPDATES: bool = true;

/// Where VieTask's source and releases are.
pub const REPOSITORY: &str = "https://github.com/aqwezdc/VieTask";

/// Whether updates may come through the original project's servers or other
/// people's GitHub proxies. No: GitHub itself is the only source.
pub const MIRRORS: bool = false;

/// Whether the app asks for a star for the original project, or leads to its
/// installer, its website and its chat groups.
pub const UPSTREAM_PROMPTS: bool = false;

/// The language of a first start, whatever Windows is shown in.
pub const DEFAULT_LANGUAGE: Locale = Locale::ViVn;

/// The languages on offer. The others are still in the program, but their
/// texts speak of Argus and its official downloads, which this is not.
pub const LANGUAGES: [Locale; 2] = [Locale::ViVn, Locale::EnUs];
