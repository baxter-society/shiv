//! Client-side search, filter, sort and paging over the full mod catalog
//! (`GET /v2/mods` takes no parameters).

use std::cmp::Reverse;

use memchr::{memchr, memchr2, memmem};

use crate::dto::ModDto;

const INTERNED_NONE: u16 = u16::MAX;
const INTERNED_FALLBACK: u16 = u16::MAX - 1;
const DESC_NONE: u32 = u32::MAX;
const DESC_ASCII: u32 = u32::MAX - 1;
const DESC_FALLBACK: u32 = u32::MAX - 2;
const DESC_UTF8_ASCII_CASE: u32 = u32::MAX - 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortKey {
    /// Most recently added first.
    #[default]
    Newest,
    /// Most recently updated first ([`ModDto::last_updated`]).
    Updated,
    MostDownloaded,
    MostLiked,
    /// A to Z, case-insensitive.
    Name,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModQuery {
    pub search: Option<String>,
    pub sort: SortKey,
    /// Case-insensitive exact category match.
    pub category: Option<String>,
    /// Case-insensitive exact hero match; a mod passes when its hero is any
    /// of these. Empty means no hero filter.
    pub heroes: Vec<String>,
    /// Only mods by this author (`ModDto::mod_author_id`).
    pub author_id: Option<String>,
    /// Zero-based page index.
    pub page: usize,
    /// Items per page; 0 is treated as 1.
    pub page_size: usize,
}

impl Default for ModQuery {
    fn default() -> Self {
        Self {
            search: None,
            sort: SortKey::default(),
            category: None,
            heroes: Vec::new(),
            author_id: None,
            page: 0,
            page_size: 50,
        }
    }
}

/// Borrowed filter and sort view for [`CatalogIndex::query_ref`] so interactive
/// keystrokes avoid cloning filter strings.
#[derive(Debug, Clone, Copy, Default)]
pub struct ModQueryRef<'a> {
    pub search: Option<&'a str>,
    pub sort: SortKey,
    pub category: Option<&'a str>,
    pub heroes: &'a [String],
    pub author_id: Option<&'a str>,
}

impl<'a> ModQueryRef<'a> {
    /// Borrows the filter and sort fields of an owned [`ModQuery`].
    #[must_use]
    pub fn from_owned(q: &'a ModQuery) -> Self {
        Self {
            search: q.search.as_deref(),
            sort: q.sort,
            category: q.category.as_deref(),
            heroes: &q.heroes,
            author_id: q.author_id.as_deref(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ModPage {
    pub items: Vec<ModDto>,
    /// Matches across all pages.
    pub total: usize,
    /// The requested page index, echoed back.
    pub page: usize,
    pub page_count: usize,
}

fn eq_ignore_case(a: &str, lower_b: &str) -> bool {
    if a.is_ascii() && lower_b.is_ascii() {
        a.eq_ignore_ascii_case(lower_b)
    } else {
        a.to_lowercase() == lower_b
    }
}

fn cmp_ignore_case(lhs: &str, rhs: &str) -> std::cmp::Ordering {
    for (&lb, &rb) in lhs.as_bytes().iter().zip(rhs.as_bytes()) {
        if (lb | rb) >= 0x80 {
            return lhs.to_lowercase().cmp(&rhs.to_lowercase());
        }
        let ord = lb.to_ascii_lowercase().cmp(&rb.to_ascii_lowercase());
        if ord != std::cmp::Ordering::Equal {
            return ord;
        }
    }
    lhs.len().cmp(&rhs.len())
}

#[cold]
#[inline(never)]
fn name_sort_prefix_unicode(name: &str) -> u64 {
    let lower = name.to_lowercase();
    lowered_sort_prefix(&lower)
}

#[inline]
fn lowered_sort_prefix(lower: &str) -> u64 {
    let bytes = lower.as_bytes();
    let mut buf = [0u8; 8];
    let n = bytes.len().min(8);
    buf[..n].copy_from_slice(&bytes[..n]);
    u64::from_be_bytes(buf)
}

#[inline]
fn name_sort_prefix(name: &str) -> u64 {
    let bytes = name.as_bytes();
    let n = bytes.len().min(8);
    let mut buf = [0u8; 8];
    for i in 0..n {
        let b = bytes[i];
        if b >= 0x80 {
            return name_sort_prefix_unicode(name);
        }
        buf[i] = b.to_ascii_lowercase();
    }
    u64::from_be_bytes(buf)
}

const ASCII_CI_RANK: [u8; 256] = {
    let mut rank = [0_u8; 256];
    let mut i = 0_u8;
    while i < 128 {
        let b = i.to_ascii_lowercase();
        rank[i as usize] = match b {
            b' ' => 9,
            b'e' | b't' | b'a' => 8,
            b'o' | b'i' | b'n' | b's' => 7,
            b'h' | b'r' | b'd' => 6,
            b'l' | b'c' | b'u' | b'm' => 5,
            b'w' | b'f' | b'g' | b'y' => 4,
            b'p' | b'b' | b'v' | b'k' => 3,
            b'j' | b'x' | b'q' | b'z' => 2,
            _ => 1,
        };
        i += 1;
    }
    rank
};

#[derive(Clone, Copy)]
struct AsciiCiNeedle<'a> {
    lower: &'a [u8],
    rare_idx: usize,
    rare_lo: u8,
    rare_up: u8,
    alt_idx: usize,
    alt_lo: u8,
}

impl<'a> AsciiCiNeedle<'a> {
    fn new(lower: &'a [u8]) -> Self {
        let Some(&first) = lower.first() else {
            return Self {
                lower,
                rare_idx: 0,
                rare_lo: 0,
                rare_up: 0,
                alt_idx: 0,
                alt_lo: 0,
            };
        };
        let mut rare_idx = 0_usize;
        let mut rare_rank = ASCII_CI_RANK[usize::from(first)];
        for (i, &b) in lower.iter().enumerate().skip(1) {
            let r = ASCII_CI_RANK[usize::from(b)];
            if r < rare_rank {
                rare_rank = r;
                rare_idx = i;
            }
        }
        let mut alt_idx = rare_idx;
        if lower.len() > 1 {
            let mut alt_rank = u8::MAX;
            let mut best_dist = 0_usize;
            for (i, &b) in lower.iter().enumerate() {
                if i == rare_idx {
                    continue;
                }
                let r = ASCII_CI_RANK[usize::from(b)];
                let dist = i.abs_diff(rare_idx);
                if r < alt_rank || (r == alt_rank && dist > best_dist) {
                    alt_rank = r;
                    best_dist = dist;
                    alt_idx = i;
                }
            }
        }
        let rare_lo = lower[rare_idx];
        Self {
            lower,
            rare_idx,
            rare_lo,
            rare_up: rare_lo.to_ascii_uppercase(),
            alt_idx,
            alt_lo: lower[alt_idx],
        }
    }

    fn matches(self, hay: &[u8]) -> bool {
        let nlen = self.lower.len();
        if nlen == 0 {
            return true;
        }
        if nlen > hay.len() {
            return false;
        }
        let last_start = hay.len() - nlen;
        let mut pos = 0_usize;
        while pos <= last_start {
            let search = &hay[pos + self.rare_idx..=last_start + self.rare_idx];
            let found = if self.rare_lo == self.rare_up {
                memchr(self.rare_lo, search)
            } else {
                memchr2(self.rare_lo, self.rare_up, search)
            };
            let Some(rel) = found else {
                return false;
            };
            let start = pos + rel;
            if hay[start + self.alt_idx].to_ascii_lowercase() == self.alt_lo
                && hay[start..start + nlen].eq_ignore_ascii_case(self.lower)
            {
                return true;
            }
            pos = start + 1;
        }
        false
    }
}

fn has_nonascii_case_fold(text: &str) -> bool {
    text.chars()
        .any(|c| !c.is_ascii() && c.to_lowercase().ne(std::iter::once(c)))
}

fn contains_ignore_case_with(
    haystack: &str,
    lower_needle: &str,
    ascii_needle: Option<AsciiCiNeedle<'_>>,
) -> bool {
    if lower_needle.is_empty() {
        return true;
    }
    if let Some(needle) = ascii_needle
        && haystack.is_ascii()
    {
        return needle.matches(haystack.as_bytes());
    }
    haystack.to_lowercase().contains(lower_needle)
}

fn contains_ignore_case(haystack: &str, lower_needle: &str) -> bool {
    let ascii = lower_needle
        .is_ascii()
        .then(|| AsciiCiNeedle::new(lower_needle.as_bytes()));
    contains_ignore_case_with(haystack, lower_needle, ascii)
}

fn matches_search(m: &ModDto, lower_needle: &str, ascii_needle: Option<AsciiCiNeedle<'_>>) -> bool {
    let hit = |s: &str| contains_ignore_case_with(s, lower_needle, ascii_needle);
    hit(&m.name)
        || m.author.as_deref().is_some_and(hit)
        || m.description.as_deref().is_some_and(hit)
}

fn push_lowercase(dst: &mut String, text: &str) {
    if text.is_ascii() {
        dst.reserve(text.len());
        let start = dst.len();
        dst.push_str(text);
        // SAFETY: we verified `text.is_ascii()`, and ASCII lowercase keeps valid UTF-8 byte lengths 1:1.
        let bytes = unsafe { dst.as_bytes_mut() };
        bytes[start..].make_ascii_lowercase();
        return;
    }
    dst.push_str(&text.to_lowercase());
}

fn sort_u64_desc<F: Fn(&ModDto) -> u64>(mods: &[ModDto], key: F) -> Vec<u32> {
    let mut keyed: Vec<(Reverse<u64>, u32)> = mods
        .iter()
        .enumerate()
        .filter_map(|(i, m)| u32::try_from(i).ok().map(|idx| (Reverse(key(m)), idx)))
        .collect();
    keyed.sort_unstable();
    keyed.into_iter().map(|(_, idx)| idx).collect()
}

fn sort_opt_str_desc<'a, F: Fn(&'a ModDto) -> Option<&'a str>>(
    mods: &'a [ModDto],
    key: F,
) -> Vec<u32> {
    let mut keyed: Vec<(Reverse<Option<&'a str>>, u32)> = mods
        .iter()
        .enumerate()
        .filter_map(|(i, m)| u32::try_from(i).ok().map(|idx| (Reverse(key(m)), idx)))
        .collect();
    keyed.sort_unstable();
    keyed.into_iter().map(|(_, idx)| idx).collect()
}

fn intern_ci(table: &mut Vec<String>, raw: Option<&str>, has_fallback: &mut bool) -> u16 {
    let Some(value) = raw else {
        return INTERNED_NONE;
    };
    if let Some(pos) = table
        .iter()
        .position(|existing| eq_ignore_case(value, existing))
    {
        return u16::try_from(pos).unwrap_or(INTERNED_FALLBACK);
    }
    if table.len() < usize::from(INTERNED_FALLBACK) {
        let Ok(id) = u16::try_from(table.len()) else {
            *has_fallback = true;
            return INTERNED_FALLBACK;
        };
        table.push(value.to_lowercase());
        id
    } else {
        *has_fallback = true;
        INTERNED_FALLBACK
    }
}

#[derive(Debug, Clone, Copy)]
struct HotRange {
    start: u32,
    name_len: u16,
    total_len: u16,
}

#[derive(Debug, Clone, Copy)]
struct DescSpan {
    start: u32,
    len: u32,
}

const ASCII_CHAR_CLASS: [u8; 256] = {
    let mut table = [u8::MAX; 256];
    let mut i = 0u8;
    while i < 128 {
        let b = i.to_ascii_lowercase();
        table[i as usize] = match b {
            b'a'..=b'z' => b - b'a',
            b'0'..=b'9' => 26 + (b - b'0'),
            b' ' => 36,
            b'-' => 37,
            b'_' => 38,
            b'.' => 39,
            b'/' => 40,
            b':' => 41,
            b'\'' => 42,
            _ => u8::MAX,
        };
        i += 1;
    }
    table
};

#[inline]
fn ascii_char_mask(bytes: &[u8]) -> u128 {
    let mut lo = 0u64;
    let mut hi = 0u64;
    let mut prev = u8::MAX;
    for &b in bytes {
        let cls = ASCII_CHAR_CLASS[usize::from(b)];
        if cls < 43 {
            lo |= 1u64 << cls;
            if cls < 26 {
                if prev < 26 {
                    let h = ((u32::from(prev) * 26 + u32::from(cls)).wrapping_mul(0x9E37_79B1)
                        >> 26)
                        & 63;
                    hi |= 1u64 << h;
                }
                prev = cls;
            } else {
                prev = u8::MAX;
            }
        } else {
            prev = u8::MAX;
        }
    }
    u128::from(lo) | (u128::from(hi) << 64)
}

/// Precomputed compact search corpus, interned facet tables, and per-[`SortKey`]
/// index order for a loaded catalog.
#[derive(Debug, Clone, Default)]
pub struct CatalogIndex {
    hot_blob: Box<str>,
    hot_ranges: Box<[HotRange]>,
    nonascii_desc_blob: Box<str>,
    desc_spans: Box<[DescSpan]>,
    ascii_masks: Box<[u128]>,
    categories: Box<[Box<str>]>,
    mod_category: Box<[u16]>,
    has_cat_fallback: bool,
    heroes: Box<[Box<str>]>,
    mod_hero: Box<[u16]>,
    has_hero_fallback: bool,
    by_newest: Box<[u32]>,
    by_updated: Box<[u32]>,
    by_downloaded: Box<[u32]>,
    by_liked: Box<[u32]>,
    by_name: Box<[u32]>,
}

fn build_name_order(
    mods: &[ModDto],
    hot_blob: &str,
    hot_ranges: &[HotRange],
    hot_overflowed: bool,
) -> Vec<u32> {
    if hot_overflowed {
        let mut keyed: Vec<(String, u32)> = mods
            .iter()
            .enumerate()
            .filter_map(|(i, m)| {
                u32::try_from(i)
                    .ok()
                    .map(|idx| (m.name.to_lowercase(), idx))
            })
            .collect();
        keyed.sort_unstable();
        keyed.into_iter().map(|(_, idx)| idx).collect()
    } else {
        let mut keyed: Vec<(u64, &str, u32)> = hot_ranges
            .iter()
            .enumerate()
            .filter_map(|(i, r)| {
                let idx = u32::try_from(i).ok()?;
                let s = r.start as usize;
                let e = s + usize::from(r.name_len);
                hot_blob
                    .get(s..e)
                    .map(|name| (lowered_sort_prefix(name), name, idx))
            })
            .collect();
        keyed.sort_unstable();
        keyed.into_iter().map(|(_, _, idx)| idx).collect()
    }
}

struct HeroFilter {
    mask: u64,
    extra: Vec<u16>,
    any_known: bool,
    fallback_lower: Vec<String>,
}

enum CategoryFilter {
    Any,
    NoMatch,
    Id(u16),
}

struct SearchNeedle<'a> {
    lower: &'a str,
    finder: &'a memmem::Finder<'a>,
    ascii: AsciiCiNeedle<'a>,
    is_ascii: bool,
    mask: u128,
}

impl CatalogIndex {
    /// Build a search and sort index for `mods`.
    #[must_use]
    pub fn build(mods: &[ModDto]) -> Self {
        let len = mods.len();
        let est_hot: usize = mods
            .iter()
            .map(|m| m.name.len() + m.author.as_deref().map_or(0, |a| a.len() + 1))
            .sum();

        let mut hot_blob = String::with_capacity(est_hot);
        let mut hot_ranges = Vec::with_capacity(len);
        let mut hot_overflowed = false;
        let mut nonascii_desc_blob = String::new();
        let mut desc_spans = Vec::with_capacity(len);
        let mut desc_overflowed = false;
        let mut ascii_masks = Vec::with_capacity(len);
        let mut categories = Vec::new();
        let mut mod_category = Vec::with_capacity(len);
        let mut has_cat_fallback = false;
        let mut heroes = Vec::new();
        let mut mod_hero = Vec::with_capacity(len);
        let mut has_hero_fallback = false;

        for m in mods {
            let hot = Self::push_hot_entry(
                &mut hot_blob,
                &m.name,
                m.author.as_deref(),
                &mut hot_overflowed,
            );
            let span = Self::push_desc_entry(
                &mut nonascii_desc_blob,
                m.description.as_deref(),
                &mut desc_overflowed,
            );
            let mut mask = if hot.start == u32::MAX {
                u128::MAX
            } else {
                let s = hot.start as usize;
                let e = s + usize::from(hot.total_len);
                ascii_char_mask(&hot_blob.as_bytes()[s..e])
            };
            if mask != u128::MAX {
                mask |= match span.start {
                    DESC_NONE => 0,
                    DESC_ASCII | DESC_UTF8_ASCII_CASE => m
                        .description
                        .as_deref()
                        .map_or(0, |d| ascii_char_mask(d.as_bytes())),
                    DESC_FALLBACK => u128::MAX,
                    start => {
                        let s = start as usize;
                        let e = s + span.len as usize;
                        ascii_char_mask(&nonascii_desc_blob.as_bytes()[s..e])
                    }
                };
            }
            hot_ranges.push(hot);
            desc_spans.push(span);
            ascii_masks.push(mask);
            mod_category.push(intern_ci(
                &mut categories,
                m.category.as_deref(),
                &mut has_cat_fallback,
            ));
            mod_hero.push(intern_ci(
                &mut heroes,
                m.hero.as_deref(),
                &mut has_hero_fallback,
            ));
        }

        let by_name = build_name_order(mods, &hot_blob, &hot_ranges, hot_overflowed);
        Self {
            hot_blob: hot_blob.into_boxed_str(),
            hot_ranges: hot_ranges.into_boxed_slice(),
            nonascii_desc_blob: nonascii_desc_blob.into_boxed_str(),
            desc_spans: desc_spans.into_boxed_slice(),
            ascii_masks: ascii_masks.into_boxed_slice(),
            categories: categories.into_iter().map(String::into_boxed_str).collect(),
            mod_category: mod_category.into_boxed_slice(),
            has_cat_fallback,
            heroes: heroes.into_iter().map(String::into_boxed_str).collect(),
            mod_hero: mod_hero.into_boxed_slice(),
            has_hero_fallback,
            by_newest: sort_opt_str_desc(mods, |m| m.remote_added_at.as_deref()).into_boxed_slice(),
            by_updated: sort_opt_str_desc(mods, ModDto::last_updated).into_boxed_slice(),
            by_downloaded: sort_u64_desc(mods, |m| m.download_count).into_boxed_slice(),
            by_liked: sort_u64_desc(mods, |m| m.likes).into_boxed_slice(),
            by_name: by_name.into_boxed_slice(),
        }
    }

    fn push_hot_entry(
        hot_blob: &mut String,
        name: &str,
        author: Option<&str>,
        overflowed: &mut bool,
    ) -> HotRange {
        let h_start = hot_blob.len();
        push_lowercase(hot_blob, name);
        let name_len = hot_blob.len() - h_start;
        if let Some(author) = author {
            hot_blob.push('\x1f');
            push_lowercase(hot_blob, author);
        }
        let total_len = hot_blob.len() - h_start;
        if !*overflowed
            && let (Ok(start), Ok(nl), Ok(tl)) = (
                u32::try_from(h_start),
                u16::try_from(name_len),
                u16::try_from(total_len),
            )
        {
            HotRange {
                start,
                name_len: nl,
                total_len: tl,
            }
        } else {
            *overflowed = true;
            HotRange {
                start: u32::MAX,
                name_len: 0,
                total_len: 0,
            }
        }
    }

    fn push_desc_entry(
        nonascii_desc_blob: &mut String,
        desc: Option<&str>,
        overflowed: &mut bool,
    ) -> DescSpan {
        match desc {
            None => DescSpan {
                start: DESC_NONE,
                len: 0,
            },
            Some(d) if d.is_ascii() => DescSpan {
                start: DESC_ASCII,
                len: 0,
            },
            Some(d) if !has_nonascii_case_fold(d) => DescSpan {
                start: DESC_UTF8_ASCII_CASE,
                len: 0,
            },
            Some(d) => {
                let d_start = nonascii_desc_blob.len();
                push_lowercase(nonascii_desc_blob, d);
                let d_len = nonascii_desc_blob.len() - d_start;
                if !*overflowed
                    && let (Ok(s), Ok(l)) = (u32::try_from(d_start), u32::try_from(d_len))
                    && s < DESC_UTF8_ASCII_CASE
                {
                    DescSpan { start: s, len: l }
                } else {
                    *overflowed = true;
                    DescSpan {
                        start: DESC_FALLBACK,
                        len: 0,
                    }
                }
            }
        }
    }

    fn matches_indexed_search(
        &self,
        mods: &[ModDto],
        idx: usize,
        lower_needle: &str,
        finder: &memmem::Finder<'_>,
        ascii_needle: AsciiCiNeedle<'_>,
        needle_is_ascii: bool,
    ) -> bool {
        let hot = self.hot_ranges[idx];
        if hot.start == u32::MAX {
            let m = &mods[idx];
            if contains_ignore_case(&m.name, lower_needle)
                || m.author
                    .as_deref()
                    .is_some_and(|a| contains_ignore_case(a, lower_needle))
            {
                return true;
            }
        } else {
            let s = hot.start as usize;
            let e = s + usize::from(hot.total_len);
            if let Some(slice) = self.hot_blob.as_bytes().get(s..e)
                && finder.find(slice).is_some()
            {
                return true;
            }
        }

        let span = self.desc_spans[idx];
        match span.start {
            DESC_NONE => false,
            DESC_ASCII => {
                needle_is_ascii
                    && mods[idx]
                        .description
                        .as_deref()
                        .is_some_and(|d| ascii_needle.matches(d.as_bytes()))
            }
            DESC_UTF8_ASCII_CASE => mods[idx]
                .description
                .as_deref()
                .is_some_and(|d| ascii_needle.matches(d.as_bytes())),
            DESC_FALLBACK => mods[idx]
                .description
                .as_deref()
                .is_some_and(|d| contains_ignore_case(d, lower_needle)),
            start => {
                let s = start as usize;
                let e = s + span.len as usize;
                self.nonascii_desc_blob
                    .as_bytes()
                    .get(s..e)
                    .is_some_and(|slice| finder.find(slice).is_some())
            }
        }
    }

    fn resolve_category_filter(&self, category: Option<&str>) -> CategoryFilter {
        let Some(c) = category else {
            return CategoryFilter::Any;
        };
        let found = self
            .categories
            .iter()
            .position(|existing| eq_ignore_case(c, existing))
            .and_then(|pos| u16::try_from(pos).ok());
        match found {
            Some(id) => CategoryFilter::Id(id),
            None if self.has_cat_fallback => CategoryFilter::Id(INTERNED_FALLBACK),
            None => CategoryFilter::NoMatch,
        }
    }

    fn resolve_hero_filter<S: AsRef<str>>(&self, heroes: &[S]) -> Option<HeroFilter> {
        if heroes.is_empty() {
            return None;
        }
        let mut mask: u64 = 0;
        let mut extra = Vec::new();
        let mut any_known = false;
        for wanted in heroes {
            let wanted = wanted.as_ref();
            if let Some(pos) = self
                .heroes
                .iter()
                .position(|existing| eq_ignore_case(wanted, existing))
            {
                any_known = true;
                if pos < 64 {
                    mask |= 1u64 << pos;
                } else if let Ok(id) = u16::try_from(pos) {
                    extra.push(id);
                }
            }
        }
        let fallback_lower = if self.has_hero_fallback {
            heroes.iter().map(|h| h.as_ref().to_lowercase()).collect()
        } else {
            Vec::new()
        };
        Some(HeroFilter {
            mask,
            extra,
            any_known,
            fallback_lower,
        })
    }

    fn matches_hero(&self, mods: &[ModDto], idx: usize, filter: &HeroFilter) -> bool {
        let got_hero = self.mod_hero[idx];
        if got_hero == INTERNED_NONE {
            return false;
        }
        if got_hero == INTERNED_FALLBACK {
            return mods[idx].hero.as_deref().is_some_and(|h| {
                filter
                    .fallback_lower
                    .iter()
                    .any(|wanted| eq_ignore_case(h, wanted))
            });
        }
        if got_hero < 64 {
            (filter.mask & (1u64 << got_hero)) != 0
        } else {
            filter.extra.contains(&got_hero)
        }
    }

    fn push_search_matches(
        &self,
        mods: &[ModDto],
        ordered: &[u32],
        needle: &SearchNeedle<'_>,
        out: &mut Vec<usize>,
    ) {
        let masks = &self.ascii_masks;
        for &raw_idx in ordered {
            let idx = raw_idx as usize;
            if (masks[idx] & needle.mask) == needle.mask
                && self.matches_indexed_search(
                    mods,
                    idx,
                    needle.lower,
                    needle.finder,
                    needle.ascii,
                    needle.is_ascii,
                )
            {
                out.push(idx);
            }
        }
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "internal filtered loop splitting query_ref_into"
    )]
    fn push_filtered_matches(
        &self,
        mods: &[ModDto],
        ordered: &[u32],
        matched_cat: Option<u16>,
        cat_lower_fallback: Option<&str>,
        hero_filter: Option<&HeroFilter>,
        author_id: Option<&str>,
        search: Option<&SearchNeedle<'_>>,
        out: &mut Vec<usize>,
    ) {
        for &raw_idx in ordered {
            let idx = raw_idx as usize;
            if let Some(want_id) = matched_cat {
                if self.mod_category[idx] != want_id {
                    continue;
                }
                if want_id == INTERNED_FALLBACK
                    && !cat_lower_fallback.is_some_and(|c| {
                        mods[idx]
                            .category
                            .as_deref()
                            .is_some_and(|mc| eq_ignore_case(mc, c))
                    })
                {
                    continue;
                }
            }
            if let Some(hf) = hero_filter
                && !self.matches_hero(mods, idx, hf)
            {
                continue;
            }
            if let Some(a) = author_id
                && mods[idx].mod_author_id.as_deref() != Some(a)
            {
                continue;
            }
            if let Some(needle) = search
                && ((self.ascii_masks[idx] & needle.mask) != needle.mask
                    || !self.matches_indexed_search(
                        mods,
                        idx,
                        needle.lower,
                        needle.finder,
                        needle.ascii,
                        needle.is_ascii,
                    ))
            {
                continue;
            }
            out.push(idx);
        }
    }

    /// Filter `mods` into `out` (reusing its capacity) using pre-sorted index order
    /// and the precomputed lowercase search corpus without requiring owned filter strings.
    pub fn query_ref_into(&self, mods: &[ModDto], q: &ModQueryRef<'_>, out: &mut Vec<usize>) {
        out.clear();
        if self.hot_ranges.len() != mods.len() {
            *out = query_indices_ref(mods, q);
            return;
        }
        let ordered: &[u32] = match q.sort {
            SortKey::Newest => &self.by_newest,
            SortKey::Updated => &self.by_updated,
            SortKey::MostDownloaded => &self.by_downloaded,
            SortKey::MostLiked => &self.by_liked,
            SortKey::Name => &self.by_name,
        };
        let raw_needle = q.search.map(str::trim).filter(|s| !s.is_empty());
        if q.author_id.is_none()
            && q.category.is_none()
            && q.heroes.is_empty()
            && raw_needle.is_none()
        {
            out.reserve(ordered.len());
            out.extend(ordered.iter().map(|&i| i as usize));
            return;
        }

        let matched_cat = match self.resolve_category_filter(q.category) {
            CategoryFilter::Any => None,
            CategoryFilter::NoMatch => return,
            CategoryFilter::Id(id) => Some(id),
        };
        let hero_filter = self.resolve_hero_filter(q.heroes);
        if let Some(hf) = &hero_filter
            && !hf.any_known
            && !self.has_hero_fallback
        {
            return;
        }
        let cat_lower_fallback = (matched_cat == Some(INTERNED_FALLBACK))
            .then(|| q.category.map(str::to_lowercase))
            .flatten();

        let mut stack_buf = [0u8; 64];
        let mut heap_needle: Option<String> = None;
        let lower_needle: Option<&str> = raw_needle.map(|raw| {
            if raw.is_ascii() && raw.len() <= stack_buf.len() {
                let dst = &mut stack_buf[..raw.len()];
                dst.copy_from_slice(raw.as_bytes());
                dst.make_ascii_lowercase();
                // SAFETY: `raw.is_ascii()` guarantees ASCII lowercase bytes remain valid UTF-8.
                unsafe { std::str::from_utf8_unchecked(dst) }
            } else {
                heap_needle.insert(raw.to_lowercase()).as_str()
            }
        });
        let finder = lower_needle.map(|n| memmem::Finder::new(n.as_bytes()));
        let search = lower_needle
            .zip(finder.as_ref())
            .map(|(lower, finder)| SearchNeedle {
                lower,
                finder,
                ascii: AsciiCiNeedle::new(lower.as_bytes()),
                is_ascii: lower.is_ascii(),
                mask: ascii_char_mask(lower.as_bytes()),
            });

        if matched_cat.is_none()
            && hero_filter.is_none()
            && q.author_id.is_none()
            && let Some(needle) = &search
        {
            self.push_search_matches(mods, ordered, needle, out);
            return;
        }

        self.push_filtered_matches(
            mods,
            ordered,
            matched_cat,
            cat_lower_fallback.as_deref(),
            hero_filter.as_ref(),
            q.author_id,
            search.as_ref(),
            out,
        );
    }

    /// Filter `mods` using pre-sorted index order and the precomputed
    /// lowercase search corpus without requiring owned filter strings. Falls
    /// back to linear scan if `mods` does not match the indexed length.
    #[must_use]
    pub fn query_ref(&self, mods: &[ModDto], q: &ModQueryRef<'_>) -> Vec<usize> {
        let mut hits = Vec::new();
        self.query_ref_into(mods, q, &mut hits);
        hits
    }

    /// Filter `mods` using pre-sorted index order and the precomputed
    /// lowercase search corpus. Falls back to [`query_indices`] if `mods`
    /// does not match the indexed length.
    #[must_use]
    pub fn query(&self, mods: &[ModDto], q: &ModQuery) -> Vec<usize> {
        self.query_ref(mods, &ModQueryRef::from_owned(q))
    }
}

fn query_indices_ref(mods: &[ModDto], q: &ModQueryRef<'_>) -> Vec<usize> {
    let needle = q
        .search
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase);
    let ascii_needle = needle
        .as_deref()
        .filter(|n| n.is_ascii())
        .map(|n| AsciiCiNeedle::new(n.as_bytes()));
    let category = q.category.map(str::to_lowercase);
    let heroes: Vec<String> = q.heroes.iter().map(|h| h.to_lowercase()).collect();

    let mut hits: Vec<usize> = mods
        .iter()
        .enumerate()
        .filter(|(_, m)| {
            q.author_id
                .is_none_or(|a| m.mod_author_id.as_deref() == Some(a))
        })
        .filter(|(_, m)| {
            category.as_deref().is_none_or(|c| {
                m.category
                    .as_deref()
                    .is_some_and(|mc| eq_ignore_case(mc, c))
            })
        })
        .filter(|(_, m)| {
            heroes.is_empty()
                || m.hero
                    .as_deref()
                    .is_some_and(|h| heroes.iter().any(|wanted| eq_ignore_case(h, wanted)))
        })
        .filter(|(_, m)| {
            needle
                .as_deref()
                .is_none_or(|n| matches_search(m, n, ascii_needle))
        })
        .map(|(idx, _)| idx)
        .collect();

    match q.sort {
        SortKey::Newest => {
            hits.sort_unstable_by(|&a, &b| {
                mods[b]
                    .remote_added_at
                    .cmp(&mods[a].remote_added_at)
                    .then_with(|| a.cmp(&b))
            });
        }
        SortKey::Updated => {
            hits.sort_unstable_by(|&a, &b| {
                mods[b]
                    .last_updated()
                    .cmp(&mods[a].last_updated())
                    .then_with(|| a.cmp(&b))
            });
        }
        SortKey::MostDownloaded => {
            hits.sort_unstable_by_key(|&idx| (Reverse(mods[idx].download_count), idx));
        }
        SortKey::MostLiked => {
            hits.sort_unstable_by_key(|&idx| (Reverse(mods[idx].likes), idx));
        }
        SortKey::Name => {
            let mut keyed: Vec<(u64, &str, usize)> = hits
                .iter()
                .map(|&idx| {
                    let name = mods[idx].name.as_str();
                    (name_sort_prefix(name), name, idx)
                })
                .collect();
            keyed.sort_unstable_by(|&(pa, na, a), &(pb, nb, b)| {
                pa.cmp(&pb)
                    .then_with(|| cmp_ignore_case(na, nb))
                    .then_with(|| a.cmp(&b))
            });
            hits.clear();
            hits.extend(keyed.into_iter().map(|(_, _, idx)| idx));
        }
    }

    hits
}

/// Filter and sort `mods` according to `q`, returning matching indices into
/// `mods` in sorted order without cloning any [`ModDto`].
#[must_use]
pub fn query_indices(mods: &[ModDto], q: &ModQuery) -> Vec<usize> {
    query_indices_ref(mods, &ModQueryRef::from_owned(q))
}

/// Filter, sort and paginate `mods` according to `q`.
#[must_use]
pub fn apply_query(mods: &[ModDto], q: &ModQuery) -> ModPage {
    let hits = query_indices(mods, q);
    let total = hits.len();
    let page_size = q.page_size.max(1);
    let page_count = total.div_ceil(page_size);
    let items = hits
        .into_iter()
        .skip(q.page.saturating_mul(page_size))
        .take(page_size)
        .map(|idx| mods[idx].clone())
        .collect();
    ModPage {
        items,
        total,
        page: q.page,
        page_count,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn author_filter_keeps_only_that_authors_mods() {
        let by = |name: &str, a: Option<&str>| ModDto {
            name: name.into(),
            mod_author_id: a.map(str::to_owned),
            ..ModDto::default()
        };
        let mods = [by("a", Some("x")), by("b", Some("y")), by("c", None)];
        let q = ModQuery {
            author_id: Some("x".into()),
            ..ModQuery::default()
        };
        let names: Vec<_> = apply_query(&mods, &q)
            .items
            .into_iter()
            .map(|m| m.name)
            .collect();
        assert_eq!(names, ["a"]);
    }

    #[test]
    fn hero_filter_matches_any_selected_hero_case_insensitively() {
        let hero = |name: &str, h: Option<&str>| ModDto {
            name: name.into(),
            hero: h.map(str::to_owned),
            ..ModDto::default()
        };
        let mods = [
            hero("a", Some("Haze")),
            hero("b", Some("Viscous")),
            hero("c", None),
            hero("d", Some("Seven")),
        ];
        let names = |heroes: &[&str]| -> Vec<String> {
            let q = ModQuery {
                heroes: heroes.iter().map(|h| (*h).to_owned()).collect(),
                sort: SortKey::Name,
                ..ModQuery::default()
            };
            apply_query(&mods, &q)
                .items
                .into_iter()
                .map(|m| m.name)
                .collect()
        };
        assert_eq!(names(&[]), ["a", "b", "c", "d"]);
        assert_eq!(names(&["haze"]), ["a"]);
        assert_eq!(names(&["HAZE", "seven"]), ["a", "d"]);
        assert_eq!(names(&["Nobody"]), [] as [String; 0]);
    }

    fn m(name: &str, author: &str, cat: &str, dl: u64, likes: u64, added: &str) -> ModDto {
        ModDto {
            name: name.into(),
            author: Some(author.into()),
            category: Some(cat.into()),
            download_count: dl,
            likes,
            remote_added_at: Some(added.into()),
            remote_updated_at: Some(added.into()),
            ..ModDto::default()
        }
    }

    fn sample() -> Vec<ModDto> {
        vec![
            m("Bravo Skin", "Zed", "Skins", 10, 5, "2025-01-02T00:00:00Z"),
            m("alpha hud", "Amy", "HUD", 30, 1, "2025-03-01T00:00:00Z"),
            m(
                "Charlie Sound",
                "Bob",
                "Audio",
                20,
                9,
                "2025-02-01T00:00:00Z",
            ),
        ]
    }

    fn names(p: &ModPage) -> Vec<&str> {
        p.items.iter().map(|m| m.name.as_str()).collect()
    }

    #[test]
    fn search_is_case_insensitive_over_name_author_description() {
        let mut mods = sample();
        mods[2].description = Some("Has a ROBOT voice".into());
        let q = |s: &str| ModQuery {
            search: Some(s.into()),
            ..ModQuery::default()
        };
        assert_eq!(names(&apply_query(&mods, &q("BRAVO"))), ["Bravo Skin"]);
        assert_eq!(names(&apply_query(&mods, &q("amy"))), ["alpha hud"]);
        assert_eq!(names(&apply_query(&mods, &q("robot"))), ["Charlie Sound"]);
        assert_eq!(apply_query(&mods, &q("nomatch")).total, 0);
        assert_eq!(apply_query(&mods, &q("  ")).total, 3);
    }

    #[test]
    fn category_filter() {
        let q = ModQuery {
            category: Some("hud".into()),
            ..ModQuery::default()
        };
        assert_eq!(names(&apply_query(&sample(), &q)), ["alpha hud"]);
    }

    #[test]
    fn sort_keys() {
        let run = |sort| {
            let p = apply_query(
                &sample(),
                &ModQuery {
                    sort,
                    ..ModQuery::default()
                },
            );
            p.items.into_iter().map(|m| m.name).collect::<Vec<_>>()
        };
        assert_eq!(
            run(SortKey::Newest),
            ["alpha hud", "Charlie Sound", "Bravo Skin"]
        );
        assert_eq!(
            run(SortKey::Updated),
            ["alpha hud", "Charlie Sound", "Bravo Skin"]
        );
        assert_eq!(
            run(SortKey::MostDownloaded),
            ["alpha hud", "Charlie Sound", "Bravo Skin"]
        );
        assert_eq!(
            run(SortKey::MostLiked),
            ["Charlie Sound", "Bravo Skin", "alpha hud"]
        );
        assert_eq!(
            run(SortKey::Name),
            ["alpha hud", "Bravo Skin", "Charlie Sound"]
        );
    }

    #[test]
    fn updated_falls_back_to_files_updated_and_missing_sorts_last() {
        let mut mods = sample();
        mods[0].remote_updated_at = None;
        mods[0].files_updated_at = Some("2025-04-01T00:00:00Z".into());
        mods[2].remote_updated_at = Some(String::new());
        let q = ModQuery {
            sort: SortKey::Updated,
            ..ModQuery::default()
        };
        assert_eq!(
            names(&apply_query(&mods, &q)),
            ["Bravo Skin", "alpha hud", "Charlie Sound"]
        );
    }

    #[test]
    fn paging_and_bounds() {
        let q = |page| ModQuery {
            page,
            page_size: 2,
            sort: SortKey::Name,
            ..ModQuery::default()
        };
        let p0 = apply_query(&sample(), &q(0));
        assert_eq!((p0.items.len(), p0.total, p0.page_count), (2, 3, 2));
        let p1 = apply_query(&sample(), &q(1));
        assert_eq!(names(&p1), ["Charlie Sound"]);
        let p9 = apply_query(&sample(), &q(9));
        assert_eq!(p9.items, [] as [ModDto; 0]);
        assert_eq!((p9.total, p9.page, p9.page_count), (3, 9, 2));
        let huge = apply_query(&sample(), &q(usize::MAX));
        assert_eq!(huge.items, [] as [ModDto; 0]);
    }

    #[test]
    fn empty_input() {
        let p = apply_query(&[], &ModQuery::default());
        assert_eq!((p.items.len(), p.total, p.page_count), (0, 0, 0));
        let zero = apply_query(
            &sample(),
            &ModQuery {
                page_size: 0,
                ..ModQuery::default()
            },
        );
        assert_eq!((zero.items.len(), zero.page_count), (1, 3));
    }

    #[test]
    fn query_indices_handles_ascii_and_unicode_case_folding() {
        let mut mods = sample();
        mods.push(m("Éclair HUD", "dev", "HUD", 1, 1, "2025-01-01"));
        let q = ModQuery {
            sort: SortKey::Name,
            category: Some("hud".into()),
            ..ModQuery::default()
        };
        let idxs = query_indices(&mods, &q);
        let indexed_names: Vec<&str> = idxs.iter().map(|&i| mods[i].name.as_str()).collect();
        let page = apply_query(&mods, &q);
        assert_eq!(indexed_names, names(&page));
        assert_eq!(indexed_names, ["alpha hud", "Éclair HUD"]);
    }

    #[test]
    fn catalog_index_matches_query_indices_across_sorts_and_unicode() {
        let mut mods = sample();
        let mut nonascii = m("Кроссхейр — Shadow", "dev", "HUD", 55, 10, "2026-01-01");
        nonascii.description = Some("Includes custom crosshair’s icons & ✨ effects".into());
        mods.push(nonascii);
        let index = CatalogIndex::build(&mods);

        for sort in [
            SortKey::Newest,
            SortKey::Updated,
            SortKey::MostDownloaded,
            SortKey::MostLiked,
            SortKey::Name,
        ] {
            for search in [
                None,
                Some("кроссхейр"),
                Some("crosshair’s"),
                Some("missing"),
            ] {
                let q = ModQuery {
                    search: search.map(str::to_owned),
                    sort,
                    ..ModQuery::default()
                };
                let borrowed = ModQueryRef::from_owned(&q);
                assert_eq!(index.query(&mods, &q), query_indices(&mods, &q), "{q:?}");
                assert_eq!(
                    index.query_ref(&mods, &borrowed),
                    index.query(&mods, &q),
                    "{q:?}"
                );
            }
        }
    }

    #[test]
    fn nonascii_desc_blob_skips_case_invariant_punctuation_and_preserves_unicode_folding() {
        let mut punctuation_only = m("Plain", "dev", "HUD", 10, 1, "2026-01-01");
        punctuation_only.description =
            Some("Smart quote’s — em-dash • 🎮 emoji & lowercase 日本語".into());
        let p_idx = CatalogIndex::build(std::slice::from_ref(&punctuation_only));
        assert!(p_idx.nonascii_desc_blob.is_empty());

        let mut mods = vec![punctuation_only];
        for (i, desc) in [
            "Turkish \u{0130}stanbul pack",
            "Temperature 300\u{212A} shader",
            "Gro\u{1E9E}e Schrift",
            "Привет Мир",
            "CAFÉ Royale’",
        ]
        .into_iter()
        .enumerate()
        {
            let mut item = m(
                &format!("Item {i}"),
                "dev",
                "Skins",
                i as u64,
                1,
                "2026-01-02",
            );
            item.description = Some(desc.into());
            mods.push(item);
        }
        let index = CatalogIndex::build(&mods);
        assert!(!index.nonascii_desc_blob.is_empty());

        for needle in [
            "quote’s",
            "EM-DASH",
            "🎮",
            "日本語",
            "istanbul",
            "300k",
            "straße",
            "große",
            "привет",
            "café",
            "royale’",
        ] {
            let q = ModQuery {
                search: Some(needle.into()),
                ..ModQuery::default()
            };
            assert_eq!(index.query(&mods, &q), query_indices(&mods, &q), "{needle}");
        }
    }

    #[test]
    fn ascii_masks_and_query_ref_into_cover_unicode_punctuation_and_buffer_reuse() {
        let mut mods = vec![
            m("UniqueNameOnly", "dev", "Skins", 10, 1, "2026-01-01"),
            m("Other", "UniqueAuthorOnly", "Skins", 20, 2, "2026-01-02"),
            m("AsciiDesc", "dev", "Audio", 30, 3, "2026-01-03"),
            m("Utf8Punct", "dev", "Skins", 40, 4, "2026-01-04"),
            m("UnicodeFold", "dev", "Skins", 50, 5, "2026-01-05"),
            m("PunctOnly", "dev", "Skins", 60, 6, "2026-01-06"),
        ];
        mods[2].description = Some("Plain ASCII @foo #1 description".into());
        mods[3].description = Some("300k — shader pack for i\u{0307}stanbul".into());
        mods[4].description = Some("Turkish \u{0130}stanbul & 300\u{212A} pack".into());
        mods[5].description = Some("Alert !!! banner".into());

        let index = CatalogIndex::build(&mods);
        let mut buf = vec![99, 98, 97];

        for (needle, expected_non_empty) in [
            ("uniquenameonly", true),
            ("uniqueauthoronly", true),
            ("@foo", true),
            ("#1", true),
            ("!!!", true),
            ("\u{0130}stanbul", true),
            ("300\u{212A}", true),
            ("300k", true),
            ("no-such-match-xyz", false),
        ] {
            let q = ModQuery {
                search: Some(needle.into()),
                ..ModQuery::default()
            };
            let qref = ModQueryRef::from_owned(&q);
            index.query_ref_into(&mods, &qref, &mut buf);
            let linear = query_indices(&mods, &q);
            assert_eq!(buf, linear, "parity for {needle}");
            assert_eq!(
                !buf.is_empty(),
                expected_non_empty,
                "non-empty for {needle}"
            );
        }

        buf.extend_from_slice(&[1, 2, 3]);
        let no_cat = ModQueryRef {
            category: Some("NonExistentCategory"),
            ..ModQueryRef::default()
        };
        index.query_ref_into(&mods, &no_cat, &mut buf);
        assert!(buf.is_empty());

        buf.extend_from_slice(&[1, 2, 3]);
        let unknown_heroes = vec!["NoSuchHero".to_owned()];
        let no_hero = ModQueryRef {
            heroes: &unknown_heroes,
            ..ModQueryRef::default()
        };
        index.query_ref_into(&mods, &no_hero, &mut buf);
        assert!(buf.is_empty());

        buf.extend_from_slice(&[99, 98]);
        index.query_ref_into(&mods, &ModQueryRef::default(), &mut buf);
        assert_eq!(buf.len(), mods.len());

        buf.extend_from_slice(&[77, 88]);
        index.query_ref_into(&mods[..2], &ModQueryRef::default(), &mut buf);
        assert_eq!(buf.len(), 2);
    }
}
