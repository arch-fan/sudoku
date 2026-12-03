//! Everything that survives a restart: settings, statistics and the game in
//! progress. Serialized as JSON into `localStorage` on the web, or a file in
//! the OS app-data directory natively. No server involved.

use serde::{Deserialize, Serialize};
use sudoku_core::{Difficulty, Game};

use crate::i18n::Lang;

const SAVE_VERSION: u32 = 1;

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub lang: Lang,
    pub theme: usize,
    pub mistake_limit: bool,
    pub show_timer: bool,
    pub highlight_same: bool,
    /// Vibrate on moves (Android only: iOS has no web vibration API).
    pub haptics: bool,
    /// Keep the screen on while a game is being played.
    pub keep_awake: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            lang: crate::platform::preferred_lang(),
            theme: 0,
            mistake_limit: true,
            show_timer: true,
            highlight_same: true,
            haptics: true,
            keep_awake: true,
        }
    }
}

/// A finished (won) game.
#[derive(Clone, Serialize, Deserialize)]
pub struct Record {
    pub score: u32,
    pub time_secs: u64,
    pub mistakes: u8,
    /// Tactic steps asked for (serialized under its old name).
    pub hints: u8,
    /// Unix timestamp (seconds, UTC).
    pub date: i64,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DifficultyStats {
    pub played: u32,
    pub won: u32,
    pub total_time: u64,
    pub best_time: Option<u64>,
    pub best_score: u32,
    /// Best games, highest score first.
    pub records: Vec<Record>,
}

impl DifficultyStats {
    pub fn win_rate(&self) -> f32 {
        if self.played == 0 { 0.0 } else { self.won as f32 / self.played as f32 }
    }
    pub fn avg_time(&self) -> Option<u64> {
        (self.won > 0).then(|| self.total_time / self.won as u64)
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Stats {
    pub per: [DifficultyStats; 5],
    pub streak: u32,
    pub best_streak: u32,
}

/// Outcome of recording a win, used to celebrate.
pub struct WinInfo {
    pub best_score: bool,
    pub best_time: bool,
}

impl Stats {
    pub fn get(&self, d: Difficulty) -> &DifficultyStats {
        &self.per[d.index()]
    }

    pub fn total_wins(&self) -> u32 {
        self.per.iter().map(|s| s.won).sum()
    }

    pub fn record_start(&mut self, d: Difficulty) {
        self.per[d.index()].played += 1;
    }

    pub fn record_loss(&mut self) {
        self.streak = 0;
    }

    pub fn record_win(&mut self, game: &Game) -> WinInfo {
        let s = &mut self.per[game.difficulty().index()];
        let t = game.elapsed_secs;
        let info = WinInfo {
            best_score: game.score > s.best_score,
            best_time: s.best_time.is_none_or(|b| t < b),
        };
        s.won += 1;
        s.total_time += t;
        s.best_time = Some(s.best_time.map_or(t, |b| b.min(t)));
        s.best_score = s.best_score.max(game.score);
        s.records.push(Record {
            score: game.score,
            time_secs: t,
            mistakes: game.mistakes,
            hints: game.tactics_used,
            date: chrono::Utc::now().timestamp(),
        });
        s.records.sort_by(|a, b| b.score.cmp(&a.score).then(a.time_secs.cmp(&b.time_secs)));
        s.records.truncate(25);
        self.streak += 1;
        self.best_streak = self.best_streak.max(self.streak);
        info
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SaveData {
    pub version: u32,
    pub settings: Settings,
    pub stats: Stats,
    /// Game in progress, restored on launch.
    pub current: Option<Game>,
}

impl SaveData {
    pub fn load() -> SaveData {
        let Some(json) = crate::platform::read_save() else { return SaveData::default() };
        let (data, intact) = Self::parse(&json);
        if !intact {
            // The next `store` overwrites the save: keep what couldn't be read.
            crate::platform::backup_save(&json);
        }
        data
    }

    /// Reads a save. When it doesn't parse as a whole (another version's format,
    /// a damaged file), each section is read on its own, so one unreadable part,
    /// typically the game in progress, doesn't take the records and settings
    /// with it. The flag is `false` when something had to be dropped.
    fn parse(json: &str) -> (SaveData, bool) {
        if let Ok(data) = serde_json::from_str::<SaveData>(json) {
            return (data, true);
        }
        let Ok(serde_json::Value::Object(mut sections)) = serde_json::from_str(json) else {
            return (SaveData::default(), false);
        };
        fn section<T: serde::de::DeserializeOwned + Default>(
            sections: &mut serde_json::Map<String, serde_json::Value>,
            key: &str,
        ) -> T {
            sections.remove(key).and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default()
        }
        let data = SaveData {
            version: SAVE_VERSION,
            settings: section(&mut sections, "settings"),
            stats: section(&mut sections, "stats"),
            current: section(&mut sections, "current"),
        };
        (data, false)
    }

    pub fn store(&mut self) {
        self.version = SAVE_VERSION;
        match serde_json::to_string(self) {
            Ok(json) => crate::platform::write_save(&json),
            Err(err) => eprintln!("failed to serialize save: {err}"),
        }
    }
}

/// `dd/mm/yyyy · hh:mm` in local time.
pub fn format_date(ts: i64) -> String {
    use chrono::TimeZone;
    match chrono::Local.timestamp_opt(ts, 0) {
        chrono::LocalResult::Single(dt) => dt.format("%d/%m/%Y · %H:%M").to_string(),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> SaveData {
        let mut data = SaveData::default();
        data.settings.theme = 2;
        data.settings.mistake_limit = false;
        data.stats.best_streak = 7;
        data.stats.per[1].won = 3;
        data.stats.per[1].records.push(Record { score: 1234, time_secs: 300, mistakes: 1, hints: 0, date: 0 });
        data.current = Some(Game::new(sudoku_core::generate(Difficulty::Easy, 7)));
        data
    }

    #[test]
    fn a_valid_save_loads_intact() {
        let json = serde_json::to_string(&sample()).unwrap();
        let (loaded, intact) = SaveData::parse(&json);
        assert!(intact);
        assert!(loaded.current.is_some());
        assert_eq!(loaded.stats.per[1].records[0].score, 1234);
    }

    #[test]
    fn an_unreadable_game_does_not_take_the_records_with_it() {
        let mut json = serde_json::to_value(sample()).unwrap();
        json["current"] = serde_json::json!({ "givens": "from another version" });
        let (loaded, intact) = SaveData::parse(&json.to_string());
        assert!(!intact);
        assert!(loaded.current.is_none());
        assert_eq!(loaded.settings.theme, 2);
        assert!(!loaded.settings.mistake_limit);
        assert_eq!(loaded.stats.best_streak, 7);
        assert_eq!(loaded.stats.per[1].records[0].score, 1234);
    }

    #[test]
    fn unreadable_records_do_not_take_the_settings_with_them() {
        let mut json = serde_json::to_value(sample()).unwrap();
        json["stats"] = serde_json::json!("corrupt");
        let (loaded, intact) = SaveData::parse(&json.to_string());
        assert!(!intact);
        assert_eq!(loaded.settings.theme, 2);
        assert_eq!(loaded.stats.best_streak, 0);
        assert!(loaded.current.is_some());
    }

    #[test]
    fn garbage_gives_a_fresh_save() {
        let (loaded, intact) = SaveData::parse("not json {");
        assert!(!intact);
        assert!(loaded.current.is_none());
        assert_eq!(loaded.stats.total_wins(), 0);
    }
}
