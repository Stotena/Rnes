//! Reader for `.cht` cheat collections and ROM matching.
//!
//! The file is a small INI-like database. Every game section is keyed by the
//! CRCs of its program and character ROMs and contains named groups of Game
//! Genie or Pro Action Replay codes:
//!
//! ```text
//! [D1AAA6CE-00000000]
//! Name=1943 (J)
//! Code0=045D-05,Infinite\Fuel
//! Note0=Turn this off to refuel
//! ```
//!
//! Some collections use their own CRC variant for the section keys, so Rnes
//! also matches on the `Name=` field. That makes a database work with ordinary
//! GoodNES-style filenames even when the historical hash cannot be reproduced.
//!
//! Rnes ships with a collection compiled into the executable, so cheats work
//! out of the box. An external `.cht` file can override it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::emulator::Cheat;

/// Cheat collection compiled into the executable.
const BUNDLED_CHEATS: &str = include_str!("../assets/cheats.cht");

/// One named cheat group from a database section.
#[derive(Clone, Debug, Default)]
pub struct CheatCode {
    /// Human description, with `\` tree separators turned into `·`.
    pub name: String,
    /// Optional note attached to the group.
    pub note: String,
    /// Raw code text as written in the database.
    pub raw: String,
    /// Extra value labels (`ExtsN`) for Pro Action Replay selectors.
    pub extras: Vec<(String, String)>,
}

impl CheatCode {
    /// Parse the raw code group into usable cheats.
    ///
    /// Returns the parsed cheats plus any tokens that could not be used (for
    /// example `??` value selectors, which need a choice from the user).
    pub fn to_cheats(&self) -> (Vec<Cheat>, Vec<String>) {
        let (mut cheats, skipped) = expand_group(&self.raw);
        for cheat in &mut cheats {
            cheat.description = self.name.clone();
            cheat.note = self.note.clone();
        }
        (cheats, skipped)
    }
}

/// A game section of the database.
#[derive(Clone, Debug)]
pub struct CheatSection {
    pub prg_crc: u32,
    pub chr_crc: u32,
    pub title: String,
    pub codes: Vec<CheatCode>,
    pub title_key: String,
    pub loose_key: String,
}

/// How confidently a database section belongs to the loaded ROM.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum MatchKind {
    /// Program and character ROM CRCs both matched.
    Crc,
    /// Character ROM matched (some dumps share graphics but not program data).
    Chr,
    /// Normalized title matched exactly.
    Title,
    /// Title matched after ignoring articles such as "the" and "and".
    TitleLoose,
    /// One title contains the other; used only for longer names.
    TitlePartial,
}

impl MatchKind {
    pub fn label(self) -> &'static str {
        match self {
            MatchKind::Crc => "CRC match",
            MatchKind::Chr => "graphics CRC",
            MatchKind::Title => "title match",
            MatchKind::TitleLoose => "title match",
            MatchKind::TitlePartial => "similar title",
        }
    }

    pub fn strong(self) -> bool {
        matches!(self, MatchKind::Crc | MatchKind::Chr | MatchKind::Title)
    }
}

#[derive(Clone, Debug)]
pub struct Match<'a> {
    pub section: &'a CheatSection,
    pub kind: MatchKind,
}

/// A parsed database, ready for lookups.
#[derive(Clone, Debug)]
pub struct CheatDatabase {
    pub sections: Vec<CheatSection>,
    pub source: PathBuf,
    pub version: String,
    pub author: String,
    pub date: String,
    index: HashMap<String, Vec<usize>>,
    loose_index: HashMap<String, Vec<usize>>,
}

impl CheatDatabase {
    pub fn load(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path)
            .map_err(|err| format!("Could not read {}: {err}", path.display()))?;
        let text = String::from_utf8_lossy(&bytes);
        Self::parse(&text, path)
    }

    /// Parse the cheat collection that ships inside the executable.
    pub fn bundled() -> Result<Self, String> {
        Self::parse(BUNDLED_CHEATS, Path::new("cheats.cht"))
    }

    pub fn parse(text: &str, path: &Path) -> Result<Self, String> {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let mut sections: Vec<CheatSection> = Vec::new();
        let mut current: Option<SectionBuilder> = None;
        let mut version = String::new();
        let mut author = String::new();
        let mut date = String::new();
        let mut in_meta = false;

        for raw_line in text.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with("//") || line.starts_with(';') {
                continue;
            }
            if let Some(inner) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                if let Some(builder) = current.take() {
                    if let Some(section) = builder.build() {
                        sections.push(section);
                    }
                }
                in_meta = inner.eq_ignore_ascii_case("meta");
                if let Some((prg, chr)) = parse_signature(inner) {
                    current = Some(SectionBuilder::new(prg, chr));
                }
                continue;
            }

            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let key = key.trim();
            let value = value.trim();
            if in_meta {
                match key.to_ascii_lowercase().as_str() {
                    "version" => version = value.to_string(),
                    "author" => author = value.to_string(),
                    "date" => date = value.to_string(),
                    _ => {}
                }
                continue;
            }
            let Some(builder) = current.as_mut() else {
                continue;
            };
            let lower = key.to_ascii_lowercase();
            if lower == "name" {
                if builder.title.is_empty() {
                    builder.title = value.to_string();
                }
                continue;
            }
            if let Some(index) = lower
                .strip_prefix("code")
                .and_then(|rest| rest.parse::<usize>().ok())
            {
                let (codes, description) = value
                    .split_once(',')
                    .map(|(codes, description)| (codes.trim(), description.trim()))
                    .unwrap_or((value, ""));
                builder.codes.entry(index).or_default().raw = codes.to_string();
                if !description.is_empty() {
                    builder.codes.entry(index).or_default().name = clean_label(description);
                }
                continue;
            }
            if let Some(index) = lower
                .strip_prefix("note")
                .and_then(|rest| rest.parse::<usize>().ok())
            {
                builder.codes.entry(index).or_default().note = clean_label(value);
                continue;
            }
            if let Some(index) = lower
                .strip_prefix("exts")
                .and_then(|rest| rest.parse::<usize>().ok())
            {
                builder.codes.entry(index).or_default().extras = parse_extras(value);
            }
        }
        if let Some(builder) = current.take() {
            if let Some(section) = builder.build() {
                sections.push(section);
            }
        }

        if sections.is_empty() {
            return Err("That file does not contain any cheat sections.".to_string());
        }

        sections.sort_by(|a, b| {
            a.title
                .to_ascii_lowercase()
                .cmp(&b.title.to_ascii_lowercase())
                .then_with(|| a.prg_crc.cmp(&b.prg_crc))
        });

        let mut index: HashMap<String, Vec<usize>> = HashMap::new();
        let mut loose_index: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, section) in sections.iter().enumerate() {
            index.entry(section.title_key.clone()).or_default().push(i);
            loose_index
                .entry(section.loose_key.clone())
                .or_default()
                .push(i);
        }

        Ok(Self {
            sections,
            source: path.to_path_buf(),
            version,
            author,
            date,
            index,
            loose_index,
        })
    }

    pub fn game_count(&self) -> usize {
        self.sections.len()
    }

    pub fn cheat_count(&self) -> usize {
        self.sections
            .iter()
            .map(|section| section.codes.len())
            .sum()
    }

    /// Find database sections that belong to a ROM.
    pub fn matches(&self, prg_crc: u32, chr_crc: u32, names: &[&str]) -> Vec<Match<'_>> {
        let mut hits: Vec<(MatchKind, usize)> = Vec::new();

        for (index, section) in self.sections.iter().enumerate() {
            if prg_crc != 0
                && section.prg_crc == prg_crc
                && (section.chr_crc == chr_crc || chr_crc == 0 && section.chr_crc == 0)
            {
                hits.push((MatchKind::Crc, index));
                continue;
            }
            if section.chr_crc != 0 && section.chr_crc == chr_crc {
                hits.push((MatchKind::Chr, index));
            }
        }

        for name in names {
            let key = title_key(name);
            let loose = loose_key(name);
            if let Some(indices) = self.index.get(&key) {
                for &index in indices {
                    hits.push((MatchKind::Title, index));
                }
            } else if let Some(indices) = self.loose_index.get(&loose) {
                for &index in indices {
                    hits.push((MatchKind::TitleLoose, index));
                }
            } else if key.chars().count() >= 8 {
                for (index, section) in self.sections.iter().enumerate() {
                    let other = &section.title_key;
                    if other.chars().count() >= 8
                        && (other.starts_with(&key) || key.starts_with(other))
                    {
                        hits.push((MatchKind::TitlePartial, index));
                    }
                }
            }
        }

        hits.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        let mut seen = std::collections::HashSet::new();
        let mut matches = Vec::new();
        for (kind, index) in hits {
            if seen.insert(index) {
                matches.push(Match {
                    section: &self.sections[index],
                    kind,
                });
            }
        }
        matches
    }
}

struct SectionBuilder {
    prg_crc: u32,
    chr_crc: u32,
    title: String,
    codes: HashMap<usize, CheatCode>,
}

impl SectionBuilder {
    fn new(prg_crc: u32, chr_crc: u32) -> Self {
        Self {
            prg_crc,
            chr_crc,
            title: String::new(),
            codes: HashMap::new(),
        }
    }

    fn build(self) -> Option<CheatSection> {
        let title = self.title.trim().to_string();
        if title.is_empty() {
            return None;
        }
        let mut codes: Vec<(usize, CheatCode)> = self
            .codes
            .into_iter()
            .filter(|(_, code)| !code.raw.trim().is_empty())
            .collect();
        codes.sort_by_key(|(index, _)| *index);
        let codes: Vec<CheatCode> = codes.into_iter().map(|(_, code)| code).collect();
        if codes.is_empty() {
            return None;
        }
        Some(CheatSection {
            prg_crc: self.prg_crc,
            chr_crc: self.chr_crc,
            title_key: title_key(&title),
            loose_key: loose_key(&title),
            title,
            codes,
        })
    }
}

fn parse_signature(text: &str) -> Option<(u32, u32)> {
    let (prg, chr) = text.split_once('-')?;
    let prg = u32::from_str_radix(prg.trim(), 16).ok()?;
    let chr = u32::from_str_radix(chr.trim(), 16).ok()?;
    Some((prg, chr))
}

fn parse_extras(value: &str) -> Vec<(String, String)> {
    let parts: Vec<&str> = value.split(',').map(str::trim).collect();
    parts
        .chunks(2)
        .filter_map(|pair| match pair {
            [key, label] if !key.is_empty() => Some((key.to_string(), label.to_string())),
            _ => None,
        })
        .collect()
}

/// Turn backslash-separated tree labels into readable separators.
fn clean_label(text: &str) -> String {
    text.replace('\\', " · ").trim().to_string()
}

/// Parse one raw code token into an executable cheat.
pub fn parse_single_code(token: &str) -> Option<Cheat> {
    let token = token.trim();
    if token.is_empty() {
        return None;
    }

    // Pro Action Replay: AAAA-VV, AAAA:VV or AAAAVV.
    if let Some((address, value)) = token.split_once('-') {
        if address.len() == 4 && value.len() == 2 {
            if let (Ok(address), Ok(value)) = (
                u16::from_str_radix(address, 16),
                u8::from_str_radix(value, 16),
            ) {
                return Cheat::parse(&format!("{address:04X}:{value:02X}")).ok();
            }
        }
    }
    if let Some((address, value)) = token.split_once(':') {
        if address.len() <= 4 && value.len() == 2 {
            if let (Ok(address), Ok(value)) = (
                u16::from_str_radix(address, 16),
                u8::from_str_radix(value, 16),
            ) {
                return Cheat::parse(&format!("{address:04X}:{value:02X}")).ok();
            }
        }
    }

    // Multiple Game Genie codes in one group: CODE-CODE-CODE.
    if token.contains('-') {
        let parts: Vec<&str> = token.split('-').collect();
        if parts.len() > 1
            && parts
                .iter()
                .all(|part| (6..=8).contains(&part.len()) && part.chars().all(is_genie_char))
        {
            // The first code is enough to make the group usable; the caller
            // expands the rest through `expand_multi_genie`.
            return Cheat::parse(parts[0]).ok();
        }
    }

    Cheat::parse(token).ok()
}

/// Expand a token that may contain several dash-separated Game Genie codes.
pub fn expand_group(raw: &str) -> (Vec<Cheat>, Vec<String>) {
    let mut cheats = Vec::new();
    let mut skipped = Vec::new();
    for token in raw.split(';') {
        let token = token.trim();
        if token.is_empty() || token.contains("??") {
            if !token.is_empty() {
                skipped.push(token.to_string());
            }
            continue;
        }
        if token.contains('-') {
            let parts: Vec<&str> = token.split('-').collect();
            if parts.len() > 1
                && parts
                    .iter()
                    .all(|part| (6..=8).contains(&part.len()) && part.chars().all(is_genie_char))
            {
                for part in parts {
                    match Cheat::parse(part) {
                        Ok(cheat) => cheats.push(cheat),
                        Err(_) => skipped.push(part.to_string()),
                    }
                }
                continue;
            }
        }
        match parse_single_code(token) {
            Some(cheat) => cheats.push(cheat),
            None => skipped.push(token.to_string()),
        }
    }
    (cheats, skipped)
}

fn is_genie_char(c: char) -> bool {
    "APZLGITYEOXUKSVN".contains(c.to_ascii_uppercase())
}

/// A stable, case-insensitive key for matching titles. Region, revision and
/// dump tags in brackets or parentheses are ignored.
pub fn title_key(text: &str) -> String {
    let text = text.trim();
    let text = text
        .rsplit_once('.')
        .filter(|(_, extension)| extension.len() <= 5)
        .map(|(base, _)| base)
        .unwrap_or(text);
    let mut out = String::with_capacity(text.len());
    let mut parens = 0i32;
    let mut brackets = 0i32;
    for ch in text.chars() {
        match ch {
            '(' => parens += 1,
            ')' => parens = (parens - 1).max(0),
            '[' => brackets += 1,
            ']' => brackets = (brackets - 1).max(0),
            c if parens == 0 && brackets == 0 && c.is_alphanumeric() => {
                for lower in c.to_lowercase() {
                    out.push(lower);
                }
            }
            _ => {}
        }
    }
    out
}

/// Like [`title_key`], but also ignores the articles "the" and "and" so
/// "Legend of Zelda, The" and "The Legend of Zelda" agree.
pub fn loose_key(text: &str) -> String {
    let text = text.trim();
    let text = text
        .rsplit_once('.')
        .filter(|(_, extension)| extension.len() <= 5)
        .map(|(base, _)| base)
        .unwrap_or(text);
    let mut visible = String::with_capacity(text.len());
    let mut parens = 0i32;
    let mut brackets = 0i32;
    for ch in text.chars() {
        match ch {
            '(' => parens += 1,
            ')' => parens = (parens - 1).max(0),
            '[' => brackets += 1,
            ']' => brackets = (brackets - 1).max(0),
            c if parens == 0 && brackets == 0 => visible.push(c),
            _ => {}
        }
    }
    let mut out = String::new();
    for token in visible.split(|c: char| !c.is_alphanumeric()) {
        if token.is_empty() {
            continue;
        }
        let lower = token.to_lowercase();
        if lower == "the" || lower == "and" {
            continue;
        }
        out.push_str(&lower);
    }
    out
}

/// Discover an external `.cht` collection: an explicit path from settings, a
/// file beside the executable, or one in the working directory.
pub fn discover(explicit: Option<&Path>) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(path) = explicit {
        candidates.push(path.to_path_buf());
    }
    let home = crate::config::app_dir();
    for name in ["cheats.cht", "Rnes.cht"] {
        candidates.push(home.join(name));
        candidates.push(home.join("cheats").join(name));
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("cheats.cht"));
        candidates.push(cwd.join("cheats").join("cheats.cht"));
    }
    if let Some(path) = std::env::var_os("RNES_CHEAT_DB") {
        candidates.push(PathBuf::from(path));
    }
    candidates.into_iter().find(|path| path.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"
[Meta]
Author=Gent
Version=Test 1.0
[BF679159-00000000]
Name=Mega Man 2 (U)
Code0=00A2-09,Infinite\Lives
Code1=SXIOPO,Quick jump
Note1=Only on odd frames
[01234567-89ABCDEF]
Name=Another Game (E) (PRG 0)
Code0=00A2-09;00A3-09,Both counters
Code1=0080-??,Choose value
"#;

    #[test]
    fn parses_sections_and_codes() {
        let db = CheatDatabase::parse(SAMPLE, Path::new("cheats.cht")).unwrap();
        assert_eq!(db.game_count(), 2);
        assert_eq!(db.version, "Test 1.0");
        let section = &db.sections[0];
        assert_eq!(section.title, "Another Game (E) (PRG 0)");
        assert_eq!(section.codes.len(), 2);
        assert_eq!(section.codes[0].name, "Both counters");
        let (cheats, skipped) = expand_group(&section.codes[0].raw);
        assert_eq!(cheats.len(), 2);
        assert!(skipped.is_empty());
        assert_eq!(cheats[0].address, 0x00A2);
        assert_eq!(cheats[0].value, 0x09);
        assert_eq!(expand_group(&section.codes[1].raw).0.len(), 0);
    }

    #[test]
    fn matches_by_title_ignoring_tags() {
        let db = CheatDatabase::parse(SAMPLE, Path::new("cheats.cht")).unwrap();
        let hits = db.matches(0, 0, &["Mega Man 2 (USA) [!]", "mega-man-2"]);
        assert!(!hits.is_empty());
        assert_eq!(hits[0].section.title, "Mega Man 2 (U)");
        assert_eq!(hits[0].kind, MatchKind::Title);
    }

    #[test]
    fn matches_loose_titles() {
        let db = CheatDatabase::parse(
            "[00000000-00000000]\nName=Legend of Zelda, The (U)\nCode0=APZLGK,Jump\n",
            Path::new("x"),
        )
        .unwrap();
        let hits = db.matches(0, 0, &["The Legend of Zelda (USA)"]);
        assert!(!hits.is_empty());
        assert_eq!(hits[0].kind, MatchKind::TitleLoose);
    }

    #[test]
    fn parses_multi_genie_codes() {
        let (cheats, skipped) = expand_group("LEXGYAPA-KNEKYEVN");
        assert_eq!(cheats.len(), 2);
        assert!(skipped.is_empty());
        let (cheats, skipped) = expand_group("00B9-??");
        assert!(cheats.is_empty());
        assert_eq!(skipped.len(), 1);
    }

    #[test]
    fn title_keys_drop_region_tags() {
        assert_eq!(
            title_key("Super Mario Bros 3 (U) (PRG 0)"),
            "supermariobros3"
        );
        assert_eq!(
            title_key("1943 - The Battle of Midway (U) [!]"),
            "1943thebattleofmidway"
        );
        assert_eq!(loose_key("Legend of Zelda, The"), "legendofzelda");
    }

    #[test]
    fn bundled_collection_is_available() {
        let db = CheatDatabase::bundled().expect("bundled cheat collection should parse");
        assert!(db.game_count() > 700, "got {} games", db.game_count());
        assert!(db.cheat_count() > 5000, "got {} codes", db.cheat_count());
        let hits = db.matches(0, 0, &["Mega Man 2 (U)"]);
        assert!(
            !hits.is_empty(),
            "bundled collection should know Mega Man 2"
        );
    }
}
