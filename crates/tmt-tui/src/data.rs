// SPDX-License-Identifier: GPL-3.0-only
//! Embedded + external asset catalog loader (`cards`, `world`, `puzzles`, `tutorials`, `i18n`)
//! and 4-locale UI text helpers. Delegates all card stat/arrow rolling directly to `tmt-core`.

use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, error::Error, fs, path::Path};
use tmt_core::{
    CardCatalog, CardInstance, I18nCatalog, Mulberry32, PuzzleCatalog, TutorialCatalog,
    WorldCatalog, WorldNpc, WorldRegion,
};

pub type Result<T> = std::result::Result<T, Box<dyn Error>>;
pub const LOCALES: [&str; 4] = ["zh-CN", "zh-TW", "en", "ja"];

/// Strongly typed 4-locale selector matching `assets/i18n/i18n.v1.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Locale {
    #[default]
    ZhHans,
    ZhHant,
    En,
    Ja,
}

impl Locale {
    #[allow(dead_code)]
    pub const ALL: [Locale; 4] = [Locale::ZhHans, Locale::ZhHant, Locale::En, Locale::Ja];

    pub const fn code(self) -> &'static str {
        match self {
            Locale::ZhHans => "zh-CN",
            Locale::ZhHant => "zh-TW",
            Locale::En => "en",
            Locale::Ja => "ja",
        }
    }

    pub fn from_cli(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "zh-cn" | "zh_cn" | "zh-hans" | "zh" | "cn" => Some(Locale::ZhHans),
            "zh-tw" | "zh_tw" | "zh-hant" | "tw" | "hk" => Some(Locale::ZhHant),
            "en" | "en-us" | "en-gb" => Some(Locale::En),
            "ja" | "ja-jp" | "jp" => Some(Locale::Ja),
            _ => None,
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Locale::ZhHans => Locale::ZhHant,
            Locale::ZhHant => Locale::En,
            Locale::En => Locale::Ja,
            Locale::Ja => Locale::ZhHans,
        }
    }

    pub const fn prev(self) -> Self {
        match self {
            Locale::ZhHans => Locale::Ja,
            Locale::ZhHant => Locale::ZhHans,
            Locale::En => Locale::ZhHant,
            Locale::Ja => Locale::En,
        }
    }

    pub const fn native_name(self) -> &'static str {
        match self {
            Locale::ZhHans => "简体中文",
            Locale::ZhHant => "繁體中文",
            Locale::En => "English",
            Locale::Ja => "日本語",
        }
    }

    #[allow(dead_code)]
    pub const fn short_label(self) -> &'static str {
        match self {
            Locale::ZhHans => "简中",
            Locale::ZhHant => "繁中",
            Locale::En => "EN",
            Locale::Ja => "日本語",
        }
    }
}

/// Inline 4-locale string picker for UI chrome not covered by data catalogs.
#[inline]
pub const fn pick4<'a>(
    locale: Locale,
    zh_hans: &'a str,
    zh_hant: &'a str,
    en: &'a str,
    ja: &'a str,
) -> &'a str {
    match locale {
        Locale::ZhHans => zh_hans,
        Locale::ZhHant => zh_hant,
        Locale::En => en,
        Locale::Ja => ja,
    }
}

/// Complete game data bundle holding all 5 canonical JSON catalogs.
pub struct Data {
    pub cards: CardCatalog,
    pub world: WorldCatalog,
    pub puzzles: PuzzleCatalog,
    pub tutorials: TutorialCatalog,
    pub i18n: I18nCatalog,
}

fn load_asset_text(root: Option<&Path>, relative: &str, embedded: &'static str) -> Result<String> {
    if let Some(root) = root {
        let candidate = root.join(relative);
        if candidate.try_exists()? {
            return Ok(fs::read_to_string(candidate)?);
        }
    }
    Ok(embedded.to_owned())
}

impl Data {
    pub fn load(root: Option<&Path>) -> Result<Self> {
        let cards: CardCatalog = serde_json::from_str(&load_asset_text(
            root,
            "data/cards.v1.json",
            include_str!("../../../assets/data/cards.v1.json"),
        )?)?;
        let world: WorldCatalog = serde_json::from_str(&load_asset_text(
            root,
            "data/world.v1.json",
            include_str!("../../../assets/data/world.v1.json"),
        )?)?;
        let puzzles = PuzzleCatalog::from_json(&load_asset_text(
            root,
            "data/puzzles.v1.json",
            include_str!("../../../assets/data/puzzles.v1.json"),
        )?)?;
        let tutorials = TutorialCatalog::from_json(&load_asset_text(
            root,
            "data/tutorials.v1.json",
            include_str!("../../../assets/data/tutorials.v1.json"),
        )?)?;
        let i18n: I18nCatalog = serde_json::from_str(&load_asset_text(
            root,
            "i18n/i18n.v1.json",
            include_str!("../../../assets/i18n/i18n.v1.json"),
        )?)?;

        if cards.schema_version != 1
            || world.schema_version != 1
            || i18n.schema_version != 1
            || cards.cards.len() != 100
            || (0..100).any(|id| cards.get(id).is_none())
            || world.regions.len() != 14
            || world
                .regions
                .iter()
                .map(|region| region.npcs.len())
                .sum::<usize>()
                != 75
            || puzzles.puzzles.len() != 16
            || tutorials.lessons.len() != 5
            || LOCALES
                .iter()
                .any(|locale| !i18n.locales.contains_key(*locale))
        {
            return Err("invalid asset catalog".into());
        }

        Ok(Self {
            cards,
            world,
            puzzles,
            tutorials,
            i18n,
        })
    }

    #[allow(dead_code)]
    pub fn text<'a>(&'a self, locale: Locale, key: &'a str) -> &'a str {
        self.i18n.get(locale.code(), key).unwrap_or(key)
    }

    pub fn card_name(&self, locale: Locale, id: u8) -> &str {
        let Some(species) = self.cards.get(id) else {
            return "???";
        };
        self.i18n
            .get(locale.code(), &format!("card.{}", species.slug))
            .unwrap_or(&species.slug)
    }

    #[allow(dead_code)]
    pub fn region(&self, index: usize) -> &WorldRegion {
        &self.world.regions[index]
    }

    #[allow(dead_code)]
    pub fn npc(&self, region: usize, index: usize) -> &WorldNpc {
        &self.world.regions[region].npcs[index]
    }

    /// Roll a canonical PS1 card instance via `tmt_core::CardSpecies::roll_instance`.
    pub fn roll_card(&self, id: u8, rng: &mut Mulberry32) -> CardInstance {
        self.cards
            .get(id)
            .expect("canonical species")
            .roll_instance(rng)
    }

    /// Deal a balanced 5-card random hand from a tier-capped species pool (for Quick Match / Local 2P).
    pub fn deal_quick_hand(&self, max_species_id: u8, rng: &mut Mulberry32) -> [CardInstance; 5] {
        let cap = u32::from(max_species_id.min(99)) + 1;
        std::array::from_fn(|_| {
            let id = rng.next_u32_bound(cap) as u8;
            self.roll_card(id, rng)
        })
    }

    #[allow(dead_code)]
    pub fn deal_npc(&self, npc: &WorldNpc, rng: &mut Mulberry32) -> [CardInstance; 5] {
        std::array::from_fn(|_| self.roll_card(self.world.draw_species(npc, rng), rng))
    }
}

#[allow(dead_code)]
pub fn region_available(region: &WorldRegion, flags: &BTreeSet<String>) -> bool {
    flags.contains(&region.unlock)
        && region
            .available_until
            .as_ref()
            .is_none_or(|flag| !flags.contains(flag))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_assets_load_all_five_catalogs() {
        let data = Data::load(None).expect("embedded assets");
        assert_eq!(data.cards.cards.len(), 100);
        assert_eq!(data.world.regions.len(), 14);
        assert_eq!(
            data.world
                .regions
                .iter()
                .map(|region| region.npcs.len())
                .sum::<usize>(),
            75
        );
        assert_eq!(data.puzzles.puzzles.len(), 16);
        assert_eq!(data.tutorials.lessons.len(), 5);
        assert_eq!(data.i18n.locales.len(), 4);
        assert!(LOCALES.iter().all(|locale| {
            data.i18n
                .locales
                .get(*locale)
                .is_some_and(|entries| entries.len() == 688)
        }));
    }

    #[test]
    fn roll_card_delegates_identically_to_core() {
        let data = Data::load(None).expect("embedded assets");
        let mut r1 = Mulberry32::new(42);
        let mut r2 = Mulberry32::new(42);
        for id in [0u8, 12, 65, 99] {
            let from_data = data.roll_card(id, &mut r1);
            let from_core = data.cards.get(id).unwrap().roll_instance(&mut r2);
            assert_eq!(from_data, from_core);
        }
    }
}
