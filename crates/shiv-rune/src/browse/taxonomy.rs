//! Canonical Deadlock hero roster, curated mod category taxonomy, and precomputed card metadata helpers.

use shiv_api::ModDto;

use crate::i18n;

/// Sentinel stored in `selected_heroes` for mods with no specific hero (`General/Other`).
pub(crate) const HERO_NONE: &str = "None";

/// DMM's Paint the Town cutoff (`2026-10-16T21:00:07Z`): mods last updated before this
/// timestamp are flagged as outdated unless they come from a native registry source.
const OUTDATED_CUTOFF_ISO: &str = "2026-10-16T21:00:07Z";

/// Canonical Deadlock hero roster (matching `@deadlock-mods/shared`'s `DeadlockHeroes`).
pub(crate) const DEADLOCK_HEROES: &[&str] = &[
    "Abrams",
    "Apollo",
    "Baba",
    "Bebop",
    "Billy",
    "Calico",
    "Celeste",
    "Deadman Danny",
    "Doorman",
    "Drifter",
    "Dynamo",
    "Graves",
    "Grey Talon",
    "Haze",
    "Holliday",
    "Infernus",
    "Ivy",
    "Kelvin",
    "Lady Geist",
    "Lash",
    "McGinnis",
    "Mina",
    "Mirage",
    "Mo & Krill",
    "Nurse Harrow",
    "Paige",
    "Paradox",
    "Pocket",
    "Rat King",
    "Rem",
    "Seven",
    "Shiv",
    "Silver",
    "Sinclair",
    "Solomon",
    "Venator",
    "Victor",
    "Vindicta",
    "Violet",
    "Viscous",
    "Vyper",
    "Warden",
    "Wraith",
    "Wrecker",
    "Yamato",
];

fn matches_normalized_hero(input: &str, canonical: &str) -> bool {
    let a = input
        .bytes()
        .filter(u8::is_ascii_alphanumeric)
        .map(|b| b.to_ascii_lowercase());
    let mut b = canonical
        .bytes()
        .filter(u8::is_ascii_alphanumeric)
        .map(|b| b.to_ascii_lowercase());
    a.eq(b.by_ref()) && b.next().is_none()
}

/// Normalize a raw hero string (or hero alias) into its canonical [`DEADLOCK_HEROES`] name.
pub(crate) fn normalize_hero(raw: &str) -> Option<&'static str> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    for &hero in DEADLOCK_HEROES {
        if trimmed.eq_ignore_ascii_case(hero) || matches_normalized_hero(trimmed, hero) {
            return Some(hero);
        }
    }
    let compact: String = trimmed
        .bytes()
        .filter(u8::is_ascii_alphanumeric)
        .map(|b| char::from(b.to_ascii_lowercase()))
        .collect();
    match compact.as_str() {
        "viktor" => Some("Victor"),
        "moandkrill" => Some("Mo & Krill"),
        "7" | "gigawatt" | "gigawattprisoner" => Some("Seven"),
        "deadpack" => Some("Deadman Danny"),
        "chessmaster" => Some("Solomon"),
        _ => None,
    }
}

/// Resolve a mod's canonical hero, recovering hero names accidentally placed in `ModDto::category`.
pub(crate) fn effective_hero(m: &ModDto) -> Option<&'static str> {
    m.hero
        .as_deref()
        .and_then(normalize_hero)
        .or_else(|| m.category.as_deref().and_then(normalize_hero))
}

/// Curated Deadlock mod categories matching Deadlock Mod Manager's `MOD_CATEGORY_ORDER`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum CanonicalCategory {
    Skins,
    Gameplay,
    Hud,
    Models,
    Music,
    Maps,
    AbilitySounds,
    WeaponSounds,
    VoiceLines,
    KillSounds,
    KillstreakMusic,
    #[default]
    Other,
}

impl CanonicalCategory {
    pub(crate) const ALL: [Self; 12] = [
        Self::Skins,
        Self::Gameplay,
        Self::Hud,
        Self::Models,
        Self::Music,
        Self::Maps,
        Self::AbilitySounds,
        Self::WeaponSounds,
        Self::VoiceLines,
        Self::KillSounds,
        Self::KillstreakMusic,
        Self::Other,
    ];

    pub(crate) const fn key(self) -> &'static str {
        match self {
            Self::Skins => "skins",
            Self::Gameplay => "gameplay",
            Self::Hud => "hud",
            Self::Models => "models",
            Self::Music => "music",
            Self::Maps => "maps",
            Self::AbilitySounds => "ability-sounds",
            Self::WeaponSounds => "weapon-sounds",
            Self::VoiceLines => "voice-lines",
            Self::KillSounds => "kill-sounds",
            Self::KillstreakMusic => "killstreak-music",
            Self::Other => "other",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Skins => i18n::browse_cat_skins(),
            Self::Gameplay => i18n::browse_cat_gameplay(),
            Self::Hud => i18n::browse_cat_hud(),
            Self::Models => i18n::browse_cat_models(),
            Self::Music => i18n::browse_cat_music(),
            Self::Maps => i18n::browse_cat_maps(),
            Self::AbilitySounds => i18n::browse_cat_ability_sounds(),
            Self::WeaponSounds => i18n::browse_cat_weapon_sounds(),
            Self::VoiceLines => i18n::browse_cat_voice_lines(),
            Self::KillSounds => i18n::browse_cat_kill_sounds(),
            Self::KillstreakMusic => i18n::browse_cat_killstreak_music(),
            Self::Other => i18n::browse_cat_other(),
        }
    }
}

/// Map any raw catalog category string onto a curated [`CanonicalCategory`].
/// Hero names and stray tags fold into [`CanonicalCategory::Other`] instead of polluting the filter.
pub(crate) fn canonical_category(raw: &str) -> CanonicalCategory {
    match raw.trim().to_ascii_lowercase().as_str() {
        "skins" | "skin" => CanonicalCategory::Skins,
        "gameplay modifications"
        | "gameplay"
        | "gameplay events"
        | "movement"
        | "quality of life/fixes" => CanonicalCategory::Gameplay,
        "hud" | "huds" | "guis" | "gui" | "ui" => CanonicalCategory::Hud,
        "model replacement" | "models" | "model" | "animations" | "npcs" | "soul container" => {
            CanonicalCategory::Models
        }
        "music" | "in-game music" => CanonicalCategory::Music,
        "maps" | "map" => CanonicalCategory::Maps,
        "abilities" | "ability sounds" => CanonicalCategory::AbilitySounds,
        "weapons" | "weapon sounds" | "rifles" => CanonicalCategory::WeaponSounds,
        "vos" | "voice lines" | "vo" => CanonicalCategory::VoiceLines,
        "killsounds" | "kill sounds" => CanonicalCategory::KillSounds,
        "killstreak music" => CanonicalCategory::KillstreakMusic,
        _ => CanonicalCategory::Other,
    }
}

pub(crate) fn is_audio_category_name(name: &str) -> bool {
    matches!(
        name.trim().to_ascii_lowercase().as_str(),
        "audio"
            | "sound"
            | "sounds"
            | "sound packs"
            | "in-game music"
            | "vos"
            | "voice lines"
            | "item sounds"
            | "killsounds"
            | "kill sounds"
            | "killstreak music"
            | "music"
            | "ability sounds"
            | "weapon sounds"
    )
}

pub(crate) fn is_audio_mod(m: &ModDto) -> bool {
    m.is_audio || m.category.as_deref().is_some_and(is_audio_category_name)
}

pub(crate) fn is_map_mod(m: &ModDto) -> bool {
    m.category
        .as_deref()
        .is_some_and(|c| canonical_category(c) == CanonicalCategory::Maps)
}

pub(crate) fn mod_canonical_category(m: &ModDto) -> CanonicalCategory {
    m.category
        .as_deref()
        .map_or(CanonicalCategory::Other, canonical_category)
}

pub(crate) fn is_outdated_mod(m: &ModDto, is_native_source: bool) -> bool {
    if is_native_source {
        return false;
    }
    m.last_updated()
        .is_some_and(|ts| ts.trim() < OUTDATED_CUTOFF_ISO)
}

/// Inline formatted `"Oct 17, 2026"` label stored without a heap allocation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ShortDate {
    len: u8,
    bytes: [u8; 15],
}

impl ShortDate {
    pub(crate) fn as_str(&self) -> Option<&str> {
        let n = usize::from(self.len);
        (n > 0 && n <= self.bytes.len())
            .then(|| std::str::from_utf8(&self.bytes[..n]).ok())
            .flatten()
    }
}

/// Formats an ISO-8601 date prefix (`YYYY-MM-DD...`) into a zero-allocation [`ShortDate`].
pub(crate) fn format_short_date_inline(iso: &str) -> ShortDate {
    const MONTHS: [&[u8; 3]; 12] = [
        b"Jan", b"Feb", b"Mar", b"Apr", b"May", b"Jun", b"Jul", b"Aug", b"Sep", b"Oct", b"Nov",
        b"Dec",
    ];
    let Some(date_part) = iso.trim().get(..10) else {
        return ShortDate::default();
    };
    let mut parts = date_part.split('-');
    let (Some(year_str), Some(mon_str), Some(day_str)) = (parts.next(), parts.next(), parts.next())
    else {
        return ShortDate::default();
    };
    let (Ok(_year), Ok(month), Ok(day)) = (
        year_str.parse::<u32>(),
        mon_str.parse::<usize>(),
        day_str.parse::<u32>(),
    ) else {
        return ShortDate::default();
    };
    if parts.next().is_some()
        || !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || year_str.len() > 6
        || !year_str.bytes().all(|b| b.is_ascii_digit())
    {
        return ShortDate::default();
    }
    let Some(mon) = MONTHS.get(month - 1) else {
        return ShortDate::default();
    };

    let mut out = ShortDate::default();
    let mut len = 0_usize;
    out.bytes[len..len + 3].copy_from_slice(*mon);
    len += 3;
    out.bytes[len] = b' ';
    len += 1;
    if day >= 10 {
        out.bytes[len] = b'0' + u8::try_from(day / 10).unwrap_or(0);
        len += 1;
    }
    out.bytes[len] = b'0' + u8::try_from(day % 10).unwrap_or(0);
    len += 1;
    out.bytes[len..len + 2].copy_from_slice(b", ");
    len += 2;
    let yr_trim = year_str.trim_start_matches('0');
    let yr_bytes = if yr_trim.is_empty() {
        b"0".as_slice()
    } else {
        yr_trim.as_bytes()
    };
    if len + yr_bytes.len() > out.bytes.len() {
        return ShortDate::default();
    }
    out.bytes[len..len + yr_bytes.len()].copy_from_slice(yr_bytes);
    len += yr_bytes.len();
    out.len = u8::try_from(len).unwrap_or(0);
    out
}
