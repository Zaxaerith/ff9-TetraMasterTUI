// SPDX-License-Identifier: GPL-3.0-only
//! Layered `.px v3` sprite loader supporting embedded sprites (`build.rs`),
//! external `--assets-dir` overrides, `--original-art-only` filtering, and `Ctrl+R` hot reload.

use crate::{data::Result, embedded::EMBEDDED_PX3, renderer::px3::Sprite};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

pub struct Sprites {
    map: BTreeMap<String, Sprite>,
    override_root: Option<PathBuf>,
    original_art_only: bool,
}

impl Sprites {
    pub fn load(root: Option<&Path>, original_art_only: bool) -> Result<Self> {
        let mut sprites = Self {
            map: BTreeMap::new(),
            override_root: root.map(Path::to_path_buf),
            original_art_only,
        };
        sprites.reload()?;
        Ok(sprites)
    }

    pub fn reload(&mut self) -> Result<usize> {
        let mut map = BTreeMap::new();
        for &(key, text) in EMBEDDED_PX3 {
            let sprite = Sprite::parse(text).map_err(|error| format!("{key}: {error}"))?;
            if !self.original_art_only || sprite.is_original() {
                map.insert(key.to_owned(), sprite);
            }
        }
        if let Some(root) = &self.override_root {
            let path = root.join("sprites");
            if path.try_exists()? {
                Self::visit(&path, &path, self.original_art_only, &mut map)?;
            } else if root.try_exists()? {
                Self::visit(root, root, self.original_art_only, &mut map)?;
            }
        }
        let count = map.len();
        self.map = map;
        Ok(count)
    }

    fn visit(
        root: &Path,
        dir: &Path,
        original_art_only: bool,
        map: &mut BTreeMap<String, Sprite>,
    ) -> Result<()> {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            if entry.file_type()?.is_dir() {
                Self::visit(root, &path, original_art_only, map)?;
            } else if path.extension().is_some_and(|ext| ext == "px") {
                let key = path
                    .strip_prefix(root)?
                    .to_string_lossy()
                    .replace('\\', "/");
                let sprite = Sprite::parse(&fs::read_to_string(&path)?)
                    .map_err(|error| format!("{key}: {error}"))?;
                if !original_art_only || sprite.is_original() {
                    map.insert(key, sprite);
                }
            }
        }
        Ok(())
    }

    pub fn get(&self, key: &str) -> Option<&Sprite> {
        self.map.get(key)
    }

    /// Resolve a card species sprite, automatically falling back to the 4 original DMCA-safe
    /// category card faces (`ui/fallback_{monster,summon,weapon,airship}.px`) when adapted art
    /// is stripped (`--original-art-only`).
    pub fn card_or_fallback(&self, species_id: u8, sprite_key: &str) -> Option<&Sprite> {
        self.map.get(sprite_key).or_else(|| {
            let fallback_key = match species_id {
                0..=55 => "ui/fallback_monster.px",
                56..=69 => "ui/fallback_summon.px",
                70..=79 => "ui/fallback_weapon.px",
                _ => "ui/fallback_airship.px",
            };
            self.map.get(fallback_key)
        })
    }

    /// Resolve the Gaia world map, falling back to `maps/ff9_world_fallback.px` if present.
    pub fn world_map(&self) -> Option<&Sprite> {
        self.map
            .get("maps/ff9_world.px")
            .or_else(|| self.map.get("maps/ff9_world_fallback.px"))
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    #[allow(dead_code)]
    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    #[allow(dead_code)]
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.map.keys().map(String::as_str)
    }
}
