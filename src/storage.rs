//! 本地存档：全部进度存在浏览器 localStorage，一个 JSON blob，多档案。
//!
//! 结构：
//! ```json
//! { "v":1, "active_profile":"me",
//!   "profiles": {
//!     "me":  { "name":"我",   "decks": { "words": {...}, "phrases": {...} } },
//!     "kid": { "name":"孩子", "decks": { ... } } } }
//! ```

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use web_sys::window;

pub const STORE_KEY: &str = "sh-vocab.store.v1";
pub const PROFILE_ME: &str = "me";
pub const PROFILE_KID: &str = "kid";
pub const DEFAULT_GOAL: u32 = 20;

/// 单个词的记忆状态
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct WordState {
    /// 盒子编号 0..=6
    #[serde(rename = "b", default)]
    pub r#box: u8,
    /// 下次到期时间（秒级时间戳）
    #[serde(default)]
    pub due: f64,
    /// 忘了几次
    #[serde(default)]
    pub lapses: u32,
    /// 上次出现时间
    #[serde(default)]
    pub seen: f64,
}

/// 一本词库的进度
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct DeckProgress {
    /// key = "words:ability"
    #[serde(default)]
    pub states: BTreeMap<String, WordState>,
    /// 每本书背到 A-Z 的哪个位置：字母 -> 已背条数
    #[serde(default)]
    pub cursor: BTreeMap<String, usize>,
    /// 今天新背了几个
    #[serde(default)]
    pub new_today: u32,
    /// new_today 属于哪一天
    #[serde(default)]
    pub day: String,
}

impl DeckProgress {
    /// 跨天就把今天的新词计数清零
    pub fn roll_day(&mut self, today: &str) {
        if self.day != today {
            self.day = today.to_string();
            self.new_today = 0;
        }
    }

    pub fn get(&self, key: &str) -> Option<&WordState> {
        self.states.get(key)
    }

    pub fn put(&mut self, key: &str, st: WordState) {
        self.states.insert(key.to_string(), st);
    }

    /// 这本书里已经碰过的词数
    pub fn touched(&self) -> usize {
        self.states.len()
    }

    /// 到期要复习的 key
    pub fn due_keys(&self, now: f64) -> Vec<String> {
        self.states
            .iter()
            .filter(|(_, s)| s.seen > 0.0 && s.due <= now)
            .map(|(k, _)| k.clone())
            .collect()
    }
}

/// 一个档案（我 / 孩子）
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Profile {
    pub name: String,
    #[serde(default)]
    pub decks: BTreeMap<String, DeckProgress>,
    #[serde(default = "default_goal")]
    pub goal: u32,
    /// 错题本：key 列表，按加入顺序
    #[serde(default)]
    pub wrong: Vec<String>,
}

fn default_goal() -> u32 {
    DEFAULT_GOAL
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            name: String::new(),
            decks: BTreeMap::new(),
            goal: DEFAULT_GOAL,
            wrong: Vec::new(),
        }
    }
}

impl Profile {
    pub fn deck_mut(&mut self, deck: &str) -> &mut DeckProgress {
        self.decks.entry(deck.to_string()).or_default()
    }

    pub fn deck(&self, deck: &str) -> Option<&DeckProgress> {
        self.decks.get(deck)
    }

    pub fn add_wrong(&mut self, key: &str) {
        if !self.wrong.iter().any(|k| k == key) {
            self.wrong.push(key.to_string());
        }
    }

    pub fn remove_wrong(&mut self, key: &str) {
        self.wrong.retain(|k| k != key);
    }
}

/// 整个存档
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Store {
    #[serde(default = "one")]
    pub v: u32,
    #[serde(default)]
    pub active_profile: String,
    #[serde(default)]
    pub profiles: BTreeMap<String, Profile>,
}

fn one() -> u32 {
    1
}

impl Default for Store {
    fn default() -> Self {
        let mut profiles = BTreeMap::new();
        profiles.insert(
            PROFILE_ME.to_string(),
            Profile { name: "我".to_string(), ..Default::default() },
        );
        profiles.insert(
            PROFILE_KID.to_string(),
            Profile { name: "孩子".to_string(), ..Default::default() },
        );
        Self { v: 1, active_profile: PROFILE_ME.to_string(), profiles }
    }
}

impl Store {
    pub fn load() -> Self {
        let raw = window()
            .and_then(|w| w.local_storage().ok().flatten())
            .and_then(|s| s.get_item(STORE_KEY).ok().flatten());
        match raw {
            Some(txt) => serde_json::from_str(&txt).unwrap_or_default(),
            None => Self::default(),
        }
    }

    pub fn save(&self) {
        if let Some(storage) = window().and_then(|w| w.local_storage().ok().flatten()) {
            if let Ok(txt) = serde_json::to_string(self) {
                let _ = storage.set_item(STORE_KEY, &txt);
            }
        }
    }

    /// 导出成可读 JSON（备份用）
    pub fn export_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".to_string())
    }

    /// 从备份恢复
    pub fn import_json(txt: &str) -> Result<Self, String> {
        let store: Store = serde_json::from_str(txt).map_err(|e| format!("备份文件读不了：{e}"))?;
        if store.profiles.is_empty() {
            return Err("备份里没有任何档案".to_string());
        }
        Ok(store)
    }

    pub fn profile(&self) -> &Profile {
        self.profiles
            .get(&self.active_profile)
            .or_else(|| self.profiles.values().next())
            .expect("至少有一个档案")
    }

    pub fn profile_mut(&mut self) -> &mut Profile {
        let key = if self.profiles.contains_key(&self.active_profile) {
            self.active_profile.clone()
        } else {
            self.profiles.keys().next().cloned().unwrap_or_else(|| PROFILE_ME.to_string())
        };
        self.profiles.entry(key).or_default()
    }
}
