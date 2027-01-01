//! What sets this edition apart from the Argus it is built on
//! (<https://github.com/Ray-lea/Argus>, AGPL-3.0-or-later). Changed by the
//! VietTask project, 2027-01: kept in one place, so that it is easy to check
//! and to carry over to a newer Argus.

use argus_core::i18n::Locale;

/// Whether the app looks for new versions and downloads them on its own.
/// Off: the updater stays disabled, the settings for it are not shown, and
/// the transport (`update_transport::client`) makes no connection.
pub const SELF_UPDATES: bool = false;

/// Whether the app asks for a star for the original project, or leads to its
/// installer, its website and its chat groups.
pub const UPSTREAM_PROMPTS: bool = false;

/// The language of a first start, whatever Windows is shown in.
pub const DEFAULT_LANGUAGE: Locale = Locale::ViVn;

/// The languages on offer. The others are still in the program, but their
/// texts speak of Argus and its official downloads, which this is not.
pub const LANGUAGES: [Locale; 2] = [Locale::ViVn, Locale::EnUs];
