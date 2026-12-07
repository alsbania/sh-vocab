//! 遗忘曲线排程。
//!
//! 用固定间隔的「盒子」模型（本质是简化版 SM-2）：
//! 记住了 → 进下一盒，间隔拉长；模糊 → 原地复述，短间隔再来；忘了 → 回 0 号盒，当天再考。
//!
//! 间隔单位是天，0 号盒特殊处理成 10 分钟后重来。

use crate::storage::WordState;

/// 盒子 0..=6 对应间隔（天）
pub const INTERVALS: [f64; 7] = [0.0, 1.0, 2.0, 4.0, 7.0, 15.0, 30.0];

const DAY: f64 = 86_400.0;
/// 忘了以后多久重来（秒）
const RETRY_SECS: f64 = 600.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rating {
    /// 记住了
    Got,
    /// 模糊
    Fuzzy,
    /// 忘了
    Forgot,
}

impl Rating {
    pub fn label(self) -> &'static str {
        match self {
            Rating::Got => "记住了",
            Rating::Fuzzy => "模糊",
            Rating::Forgot => "忘了",
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            Rating::Got => "got",
            Rating::Fuzzy => "fuzzy",
            Rating::Forgot => "forgot",
        }
    }

    pub fn from_slug(s: &str) -> Option<Self> {
        match s {
            "got" => Some(Rating::Got),
            "fuzzy" => Some(Rating::Fuzzy),
            "forgot" => Some(Rating::Forgot),
            _ => None,
        }
    }
}

/// 评测一次之后的新状态
pub fn advance(prev: Option<&WordState>, rating: Rating, now_secs: f64) -> WordState {
    let mut s = prev.cloned().unwrap_or_default();
    s.seen = now_secs;
    match rating {
        Rating::Got => {
            s.r#box = (s.r#box + 1).min(6);
            s.due = now_secs + INTERVALS[s.r#box as usize] * DAY;
        }
        Rating::Fuzzy => {
            s.r#box = s.r#box.max(1);
            let half = (INTERVALS[s.r#box as usize] * DAY) / 2.0;
            s.due = now_secs + half.max(DAY * 0.5);
        }
        Rating::Forgot => {
            s.r#box = 0;
            s.lapses = s.lapses.saturating_add(1);
            s.due = now_secs + RETRY_SECS;
        }
    }
    s
}

/// 这个词会不会被排进「今天要复习」
pub fn is_due(state: &WordState, now_secs: f64) -> bool {
    state.seen > 0.0 && state.due <= now_secs
}

/// 还要多久到期，用于界面文案（已到期返回 0）
pub fn secs_until(state: &WordState, now_secs: f64) -> f64 {
    (state.due - now_secs).max(0.0)
}

/// 人类可读的「还有多久」
pub fn humanize_wait(secs: f64) -> String {
    if secs <= 0.0 {
        return "现在".to_string();
    }
    if secs < 3600.0 {
        return format!("{} 分钟后", (secs / 60.0).round() as i64);
    }
    if secs < DAY {
        return format!("{} 小时后", (secs / 3600.0).round() as i64);
    }
    format!("{} 天后", (secs / DAY).round() as i64)
}

/// 当前秒级时间戳（浏览器 Date.now() / 1000）
pub fn now_secs() -> f64 {
    js_sys::Date::now() / 1000.0
}

/// 当地日期，形如 2026-12-07，用来判断「今天」是否重置
pub fn today_key() -> String {
    let d = js_sys::Date::new_0();
    format!(
        "{:04}-{:02}-{:02}",
        d.get_full_year(),
        d.get_month() + 1,
        d.get_date()
    )
}

/// 首页顶上那行日期，形如「12月7日 · 周一」
pub fn date_line() -> String {
    let d = js_sys::Date::new_0();
    let week = ["周日", "周一", "周二", "周三", "周四", "周五", "周六"];
    let w = week[(d.get_day() as usize).min(6)];
    format!("{}月{}日 · {}", d.get_month() + 1, d.get_date(), w)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: f64 = 1_800_000_000.0;

    #[test]
    fn 记住一次进一号盒第二天再来() {
        let st = advance(None, Rating::Got, NOW);
        assert_eq!(st.r#box, 1);
        assert_eq!(st.due, NOW + DAY);
        assert_eq!(st.seen, NOW);
        assert_eq!(st.lapses, 0);
    }

    #[test]
    fn 连续记住间隔按盒递增() {
        let mut st = WordState::default();
        let mut waits = Vec::new();
        for _ in 0..6 {
            st = advance(Some(&st), Rating::Got, NOW);
            waits.push(((st.due - NOW) / DAY) as i64);
        }
        assert_eq!(waits, vec![1, 2, 4, 7, 15, 30]);
        assert_eq!(st.r#box, 6);
    }

    #[test]
    fn 忘了回零号盒并记一次遗忘() {
        let learned = advance(None, Rating::Got, NOW);
        let st = advance(Some(&learned), Rating::Forgot, NOW);
        assert_eq!(st.r#box, 0);
        assert_eq!(st.lapses, 1);
        assert_eq!(st.due, NOW + 600.0);
        assert_eq!(humanize_wait(st.due - NOW), "10 分钟后");
    }

    #[test]
    fn 模糊不前进且半天后重来() {
        let learned = advance(None, Rating::Got, NOW);
        let st = advance(Some(&learned), Rating::Fuzzy, NOW);
        assert_eq!(st.r#box, 1);
        assert_eq!(st.due, NOW + DAY * 0.5);
    }

    #[test]
    fn 没见过的不算到期() {
        assert!(!is_due(&WordState::default(), NOW));
        let st = advance(None, Rating::Got, NOW);
        assert!(!is_due(&st, NOW));
        assert!(is_due(&st, st.due));
        assert_eq!(secs_until(&st, NOW), st.due - NOW);
        assert_eq!(secs_until(&st, st.due + 5.0), 0.0);
    }

    #[test]
    fn 等待文案分档() {
        assert_eq!(humanize_wait(0.0), "现在");
        assert_eq!(humanize_wait(600.0), "10 分钟后");
        assert_eq!(humanize_wait(3600.0), "1 小时后");
        assert_eq!(humanize_wait(DAY), "1 天后");
    }
}
