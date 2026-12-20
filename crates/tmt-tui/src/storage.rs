// SPDX-License-Identifier: GPL-3.0-only
//! Atomic local persistence (`storage.rs`) with temporary-file write + `sync_all` + rename
//! and automatic corruption backup.

use crate::data::{Locale, Result};
use crate::input::{AnimSpeed, ControlConfig};
use crate::renderer::halfblock::GraphicsMode;
use crate::theme::ThemeId;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use tmt_core::{AchievementProgress, PuzzleDef, ReplayRecord, TutorialProgress};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DailyHistoryEntry {
    pub best_points: u8,
    pub opponent_points: u8,
    pub won: bool,
    pub attempts: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgressRecord {
    #[serde(default = "default_progress_schema")]
    pub schema_version: u8,
    #[serde(default)]
    pub solved_puzzles: BTreeSet<String>,
    #[serde(default)]
    pub tutorial_progress: TutorialProgress,
    #[serde(default)]
    pub daily_records: BTreeMap<String, DailyHistoryEntry>,
    #[serde(default)]
    pub achievements: AchievementProgress,
    #[serde(default)]
    pub workshop_drafts: Vec<PuzzleDef>,
}

const fn default_progress_schema() -> u8 {
    1
}

impl Default for ProgressRecord {
    fn default() -> Self {
        Self {
            schema_version: 1,
            solved_puzzles: BTreeSet::new(),
            tutorial_progress: TutorialProgress::default(),
            daily_records: BTreeMap::new(),
            achievements: AchievementProgress::default(),
            workshop_drafts: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SettingsRecord {
    #[serde(default)]
    pub locale: Locale,
    #[serde(default)]
    pub theme: ThemeId,
    #[serde(default)]
    pub graphics_mode: GraphicsMode,
    #[serde(default)]
    pub anim_speed: AnimSpeed,
    #[serde(default)]
    pub controls: ControlConfig,
}

impl Default for SettingsRecord {
    fn default() -> Self {
        Self {
            locale: Locale::ZhHans,
            theme: ThemeId::FF9Classic,
            graphics_mode: GraphicsMode::Halfblock,
            anim_speed: AnimSpeed::Normal,
            controls: ControlConfig::default(),
        }
    }
}

pub struct Storage {
    pub root: PathBuf,
}

pub fn default_save_dir() -> PathBuf {
    #[cfg(windows)]
    if let Ok(appdata) = env::var("APPDATA")
        && !appdata.trim().is_empty()
    {
        return PathBuf::from(appdata).join("TetraMasterTUI");
    }
    #[cfg(not(windows))]
    if let Ok(xdg) = env::var("XDG_DATA_HOME")
        && !xdg.trim().is_empty()
    {
        return PathBuf::from(xdg).join("tetra-master-tui");
    }
    if let Ok(home) = env::var("HOME").or_else(|_| env::var("USERPROFILE"))
        && !home.trim().is_empty()
    {
        return PathBuf::from(home).join(".tetra-master-tui");
    }
    PathBuf::from(".tmt-save")
}

pub fn timestamp() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

pub fn write_atomic<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let parent = path.parent().ok_or("save path has no parent")?;
    fs::create_dir_all(parent)?;
    let temporary = parent.join(format!(
        ".{}.{}.{}.tmp",
        path.file_name()
            .ok_or("save path has no file name")?
            .to_string_lossy(),
        std::process::id(),
        timestamp()
    ));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)?;
    let result = (|| -> Result<()> {
        serde_json::to_writer_pretty(&mut file, value)?;
        file.write_all(b"\n")?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temporary, path)?;
        #[cfg(unix)]
        File::open(parent)?.sync_all()?;
        Ok(())
    })();
    if result.is_err() && temporary.try_exists()? {
        let _ = fs::remove_file(&temporary);
    }
    result
}

pub fn backup_corrupt_file(path: &Path) -> io::Result<PathBuf> {
    let backup = path.with_extension(format!("corrupt.{}.json", timestamp()));
    fs::rename(path, &backup)?;
    Ok(backup)
}

impl Storage {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    pub fn read<T: DeserializeOwned>(&self, relative: &str) -> Result<Option<T>> {
        let path = self.root.join(relative);
        if !path.try_exists()? {
            return Ok(None);
        }
        match serde_json::from_reader(File::open(&path)?) {
            Ok(value) => Ok(Some(value)),
            Err(error) => {
                let backup = backup_corrupt_file(&path)?;
                Err(format!(
                    "{}: {error}; backed up to {}",
                    path.display(),
                    backup.display()
                )
                .into())
            }
        }
    }

    pub fn write<T: Serialize>(&self, relative: &str, value: &T) -> Result<()> {
        write_atomic(&self.root.join(relative), value)
    }

    pub fn load_settings(&self) -> (SettingsRecord, Option<String>) {
        match self.read::<SettingsRecord>("settings.json") {
            Ok(Some(rec)) => (rec, None),
            Ok(None) => (SettingsRecord::default(), None),
            Err(err) => (SettingsRecord::default(), Some(err.to_string())),
        }
    }

    pub fn save_settings(&self, settings: &SettingsRecord) -> Result<()> {
        self.write("settings.json", settings)
    }

    pub fn has_career_save(&self) -> bool {
        self.root.join("career.v1.json").exists()
    }

    pub fn load_career<T: DeserializeOwned>(&self) -> (Option<T>, Option<String>) {
        match self.read::<T>("career.v1.json") {
            Ok(val) => (val, None),
            Err(err) => (None, Some(err.to_string())),
        }
    }

    pub fn save_career<T: Serialize>(&self, career: &T) -> Result<()> {
        self.write("career.v1.json", career)
    }

    pub fn reset_career(&self) -> Result<()> {
        let path = self.root.join("career.v1.json");
        if path.try_exists()? {
            fs::remove_file(path)?;
        }
        Ok(())
    }

    pub fn load_progress(&self) -> (ProgressRecord, Option<String>) {
        match self.read::<ProgressRecord>("progress.v1.json") {
            Ok(Some(val)) => (val, None),
            Ok(None) => (ProgressRecord::default(), None),
            Err(err) => (ProgressRecord::default(), Some(err.to_string())),
        }
    }

    pub fn save_progress(&self, progress: &ProgressRecord) -> Result<()> {
        self.write("progress.v1.json", progress)
    }

    pub fn save_replay(&self, record: &ReplayRecord) -> Result<String> {
        let dir = self.root.join("replays");
        fs::create_dir_all(&dir)?;
        let ts = timestamp();
        let slug: String = record
            .metadata
            .label
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .take(18)
            .collect();
        let name = if slug.is_empty() {
            format!("match_{ts}.json")
        } else {
            format!("{ts}_{slug}.json")
        };
        let rel = format!("replays/{name}");
        write_atomic(&self.root.join(&rel), record)?;
        Ok(rel)
    }

    pub fn load_all_replays(&self) -> Vec<(String, ReplayRecord)> {
        let Ok(files) = self.replay_files() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for rel in files {
            let path = self.root.join(&rel);
            match fs::read_to_string(&path) {
                Ok(text) => match ReplayRecord::from_json(&text) {
                    Ok(rec) => out.push((rel, rec)),
                    Err(_) => {
                        let _ = backup_corrupt_file(&path);
                    }
                },
                Err(_) => {
                    let _ = backup_corrupt_file(&path);
                }
            }
        }
        out
    }

    pub fn delete_replay(&self, relative: &str) -> Result<()> {
        let path = self.root.join(relative);
        if path.try_exists()? {
            fs::remove_file(path)?;
        }
        Ok(())
    }

    pub fn reset_all(&self) -> Result<()> {
        for rel in [
            "settings.json",
            "career.v1.json",
            "career.json",
            "progress.v1.json",
            "progress.json",
        ] {
            let path = self.root.join(rel);
            if path.try_exists()? {
                fs::remove_file(path)?;
            }
        }
        let replay_dir = self.root.join("replays");
        if replay_dir.try_exists()? {
            let _ = fs::remove_dir_all(&replay_dir);
        }
        Ok(())
    }

    pub fn replay_files(&self) -> Result<Vec<String>> {
        let dir = self.root.join("replays");
        let mut files = Vec::new();
        if dir.try_exists()? {
            for entry in fs::read_dir(dir)? {
                let entry = entry?;
                if entry.path().extension().is_some_and(|ext| ext == "json")
                    && !entry.file_name().to_string_lossy().contains(".corrupt.")
                {
                    files.push(format!("replays/{}", entry.file_name().to_string_lossy()));
                }
            }
        }
        files.sort_by(|a, b| b.cmp(a));
        Ok(files)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::career::CareerProfile;
    use crate::data::Data;
    use tmt_core::{Mulberry32, ReplayMetadata};

    #[test]
    fn corrupt_saves_and_replays_backup_gracefully_and_recover_defaults() {
        let root = PathBuf::from(format!("target/test_corrupt_{}", timestamp()));
        fs::create_dir_all(root.join("replays")).unwrap();
        let storage = Storage::new(root.clone());

        // Write corrupt JSON to settings, career, progress, and one replay
        fs::write(root.join("settings.json"), "{ invalid json").unwrap();
        fs::write(root.join("career.v1.json"), "not valid json").unwrap();
        fs::write(root.join("progress.v1.json"), "[broken").unwrap();
        fs::write(root.join("replays/corrupt_match.json"), "{ bad replay").unwrap();

        // Also save one valid replay alongside the corrupt replay
        let data = Data::load(None).expect("data");
        let mut rng = Mulberry32::new(777);
        let hands = [
            data.deal_quick_hand(20, &mut rng),
            data.deal_quick_hand(20, &mut rng),
        ];
        let valid_rec = ReplayRecord::new(
            778,
            hands,
            ReplayMetadata {
                label: "Healthy Match".into(),
                opponent_id: None,
                date: Some("2026-12-20".into()),
            },
        );
        let saved_rel = storage.save_replay(&valid_rec).expect("save valid replay");

        let (settings, swarn) = storage.load_settings();
        assert!(swarn.is_some(), "corrupt settings should report warning");
        assert_eq!(settings.locale, Locale::ZhHans);
        assert_eq!(settings.theme, ThemeId::FF9Classic);

        let (career, cwarn) = storage.load_career::<CareerProfile>();
        assert!(cwarn.is_some(), "corrupt career should report warning");
        assert!(career.is_none());

        let (progress, pwarn) = storage.load_progress();
        assert!(pwarn.is_some(), "corrupt progress should report warning");
        assert!(progress.solved_puzzles.is_empty());

        let replays = storage.load_all_replays();
        assert_eq!(
            replays.len(),
            1,
            "healthy replay must survive corrupt sibling"
        );
        assert_eq!(replays[0].0, saved_rel);

        // Verify .corrupt.*.json backup files were created in both root and replays/
        let root_corrupts = fs::read_dir(&root)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains(".corrupt."))
            .count();
        assert_eq!(root_corrupts, 3);

        let replay_corrupts = fs::read_dir(root.join("replays"))
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains(".corrupt."))
            .count();
        assert_eq!(replay_corrupts, 1);

        let _ = fs::remove_dir_all(&root);
    }
}
