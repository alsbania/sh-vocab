//! 本地存档：全部进度存在浏览器 localStorage，一个 JSON blob，多档案。
//!
//! 结构：
//! ```json
//! { "v":1, "active_profile":"me",
//!   "profiles": {
//!     "me":  { "name":"我",   "decks": { "words": {...}, "phrases": {...} } },
//!     "kid": { "name":"孩子", "decks": { ... } } } }
//! ```

use std::collections::{BTreeMap, BTreeSet};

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
    /// 每天新背了几个的历史：日期 -> 个数。跨天时由 roll_day 归档，
    /// 只留最近 400 天，用来算「已连续 N 天」。
    #[serde(default)]
    pub history: BTreeMap<String, u32>,
}

impl DeckProgress {
    /// 跨天就把今天的新词计数清零；清零前先把昨天记进 history
    pub fn roll_day(&mut self, today: &str) {
        if self.day.is_empty() {
            // 刚建出来的条目：今天才第一次计数，不能当成「昨天」清零
            self.day = today.to_string();
            return;
        }
        if self.day != today {
            if !self.day.is_empty() && self.new_today > 0 {
                self.history.insert(self.day.clone(), self.new_today);
            }
            self.day = today.to_string();
            self.new_today = 0;
            while self.history.len() > 400 {
                let oldest = self.history.keys().next().cloned();
                match oldest {
                    Some(k) => {
                        self.history.remove(&k);
                    }
                    None => break,
                }
            }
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

    /// 到期数（不分配 Vec，首页每次渲染都调）
    pub fn due_count(&self, now: f64) -> usize {
        self.states
            .values()
            .filter(|s| s.seen > 0.0 && s.due <= now)
            .count()
    }

    /// 下一次到期的时间戳（全都背熟了也可能没有）
    pub fn next_due_at(&self, now: f64) -> Option<f64> {
        self.states
            .values()
            .filter(|s| s.seen > 0.0 && s.due > now)
            .map(|s| s.due)
            .fold(None, |acc: Option<f64>, d| Some(acc.map_or(d, |a| a.min(d))))
    }

    /// 某个首字母分组里「已背」的词数：盒子 ≥1 才算真的背下来了，
    /// 只答过「忘了」（盒子 0）的不算，免得进度虚高。
    pub fn group_touched(&self, group: &str) -> usize {
        let g = group.to_lowercase();
        self.states
            .iter()
            .filter(|(k, s)| s.r#box >= 1 && key_letter(k).map(|l| l == g).unwrap_or(false))
            .count()
    }
}

/// 从 `"words:ability"` 里取出首字母（小写）
fn key_letter(key: &str) -> Option<String> {
    let word = key.split_once(':').map(|(_, w)| w).unwrap_or(key);
    word.chars().next().map(|c| c.to_lowercase().to_string())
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
    /// 发音开关
    #[serde(default = "default_true")]
    pub speak: bool,
}

fn default_true() -> bool {
    true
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
            speak: true,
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

    /// 只在某本词库里的错题（key 的冒号前是词库 id）
    pub fn wrong_in(&self, deck: &str) -> Vec<String> {
        self.wrong
            .iter()
            .filter(|k| k.starts_with(deck) && k[deck.len()..].starts_with(':'))
            .cloned()
            .collect()
    }

    pub fn wrong_count_in(&self, deck: &str) -> usize {
        self.wrong_in(deck).len()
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

    /// 换档案；id 不存在返回 false
    pub fn switch_profile(&mut self, id: &str) -> bool {
        if self.profiles.contains_key(id) {
            self.active_profile = id.to_string();
            true
        } else {
            false
        }
    }

    /// 所有档案 id，按「我 → 孩子」的固定顺序
    pub fn profile_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.profiles.keys().cloned().collect();
        ids.sort_by_key(|id| match id.as_str() {
            PROFILE_ME => 0,
            PROFILE_KID => 1,
            _ => 9,
        });
        ids
    }

    /// 每日目标，夹到 5..=200
    pub fn set_goal(&mut self, goal: u32) {
        self.profile_mut().goal = goal.clamp(5, 200);
    }

    pub fn speak_on(&self) -> bool {
        self.profile().speak
    }

    pub fn set_speak(&mut self, on: bool) {
        self.profile_mut().speak = on;
    }

    /// 所有词库的「今天」一起翻页。半夜过后直接打开首页不会还显示昨天的数。
    pub fn roll_day_all(&mut self, today: &str) {
        let profile = self.profile_mut();
        for dp in profile.decks.values_mut() {
            dp.roll_day(today);
        }
    }

    /// 已连续背了几天：从 today 往回数，只要那天任意一本词库有新词（new_today > 0）就算一天，
    /// 断一天就停。今天还没归档的计数（day / new_today）也算数。
    pub fn streak_days(&self, today: &str) -> u32 {
        let profile = self.profile();
        let mut active: BTreeSet<String> = BTreeSet::new();
        for dp in profile.decks.values() {
            for (day, n) in &dp.history {
                if *n > 0 {
                    active.insert(day.clone());
                }
            }
            if !dp.day.is_empty() && dp.new_today > 0 {
                active.insert(dp.day.clone());
            }
        }
        let mut n = 0u32;
        let mut cur = today.to_string();
        while active.contains(&cur) && n < 3650 {
            n += 1;
            match prev_day(&cur) {
                Some(p) => cur = p,
                None => break,
            }
        }
        n
    }

    /// 从备份整体替换（解析成功才替换，坏文件不会把存档清空）
    pub fn replace_from(txt: &str) -> Result<Store, String> {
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

/// 「2026-12-07」往前退一天，返回「2026-12-06」。交给浏览器的 Date 处理跨月跨年。
fn prev_day(day: &str) -> Option<String> {
    let mut it = day.split('-');
    let y: u32 = it.next()?.parse().ok()?;
    let m: i32 = it.next()?.parse().ok()?;
    let d: i32 = it.next()?.parse().ok()?;
    let date = js_sys::Date::new_with_year_month_day(y, m - 1, d);
    date.set_date(date.get_date() - 1);
    Some(format!(
        "{:04}-{:02}-{:02}",
        date.get_full_year(),
        date.get_month() + 1,
        date.get_date()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 换天清零前把昨天记进历史() {
        let mut dp = DeckProgress { day: "2026-12-06".into(), new_today: 5, ..Default::default() };
        dp.roll_day("2026-12-07");
        assert_eq!(dp.new_today, 0);
        assert_eq!(dp.day, "2026-12-07");
        assert_eq!(dp.history.get("2026-12-06"), Some(&5));
    }

    #[test]
    fn 同一天不清零() {
        let mut dp = DeckProgress { day: "2026-12-07".into(), new_today: 5, ..Default::default() };
        dp.roll_day("2026-12-07");
        assert_eq!(dp.new_today, 5);
    }

    // 回归：新档案第一天 day 还是空的，第二次评分不能把当天计数当成「昨天」清零
    #[test]
    fn 新档案第一天连续两次评分都计数() {
        let mut store = Store::default();
        let today = "2026-12-07";
        crate::session::apply_rating(
            &mut store,
            "words",
            "words:ability",
            crate::srs::Rating::Got,
            1_800_000_000.0,
            today,
        );
        crate::session::apply_rating(
            &mut store,
            "words",
            "words:able",
            crate::srs::Rating::Got,
            1_800_000_060.0,
            today,
        );
        let dp = store.profile().deck("words").unwrap();
        assert_eq!(dp.new_today, 2);
        assert_eq!(dp.day, today);
        assert!(dp.history.is_empty());
    }

    #[test]
    fn 每日目标夹在五到两百之间() {
        let mut store = Store::default();
        store.set_goal(1);
        assert_eq!(store.profile().goal, 5);
        store.set_goal(500);
        assert_eq!(store.profile().goal, 200);
        store.set_goal(30);
        assert_eq!(store.profile().goal, 30);
    }

    #[test]
    fn 错题按词库隔离且去重() {
        let mut p = Profile::default();
        p.add_wrong("words:ability");
        p.add_wrong("words:ability");
        p.add_wrong("phrases:a bit");
        assert_eq!(p.wrong_in("words"), vec!["words:ability"]);
        assert_eq!(p.wrong_in("phrases"), vec!["phrases:a bit"]);
        assert_eq!(p.wrong_count_in("words"), 1);
        p.remove_wrong("words:ability");
        assert!(p.wrong_in("words").is_empty());
    }

    #[test]
    fn 坏备份不会变成空存档() {
        assert!(Store::replace_from("{不是 json").is_err());
        assert!(Store::replace_from(r#"{"v":1,"profiles":{}}"#).is_err());
        let ok = Store::replace_from(r#"{"profiles":{"me":{"name":"我","goal":30}}}"#).unwrap();
        assert_eq!(ok.profile().goal, 30);
    }

    #[test]
    fn 换档案只认存在的档案() {
        let mut store = Store::default();
        assert!(store.switch_profile(PROFILE_KID));
        assert_eq!(store.active_profile, PROFILE_KID);
        assert!(!store.switch_profile("nobody"));
        assert_eq!(store.active_profile, PROFILE_KID);
        assert_eq!(store.profile_ids(), vec![PROFILE_ME, PROFILE_KID]);
    }
}
