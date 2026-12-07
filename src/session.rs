//! 学习会话：把「今天背什么、背到第几个、评完怎么落库」从界面里独立出来。
//!
//! 界面只管三件事：拿 `Session::current()` 显示、调 `apply_rating`、调 `advance`。
//! 队列怎么建、错题怎么进出、今天还剩多少，全在这里。

use crate::models::Word;
use crate::srs::{self, Rating};
use crate::storage::Store;

/// 一张卡片的来源
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemKind {
    /// 新词
    New,
    /// 到期复习
    Review,
    /// 从错题本重背
    Wrong,
}

impl ItemKind {
    pub fn label(self) -> &'static str {
        match self {
            ItemKind::New => "新词",
            ItemKind::Review => "复习",
            ItemKind::Wrong => "错题",
        }
    }
}

#[derive(Clone, Debug)]
pub struct QueueItem {
    pub key: String,
    pub kind: ItemKind,
}

/// 一次背诵的队列
#[derive(Clone, Debug, Default)]
pub struct Session {
    pub items: Vec<QueueItem>,
    pos: usize,
}

impl Session {
    pub fn from_items(items: Vec<QueueItem>) -> Self {
        Self { items, pos: 0 }
    }

    pub fn current(&self) -> Option<&QueueItem> {
        self.items.get(self.pos)
    }

    pub fn position(&self) -> usize {
        self.pos
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn is_done(&self) -> bool {
        self.pos >= self.items.len()
    }

    /// 前进一格，返回是否还有下一张
    pub fn advance(&mut self) -> bool {
        self.pos += 1;
        !self.is_done()
    }
}

/// 首页要显示的一堆数字
#[derive(Clone, Copy, Debug, Default)]
pub struct DayPlan {
    /// 今天已经背了几个新词
    pub new_done: u32,
    /// 目标
    pub goal: u32,
    /// 还差几个到目标
    pub new_left: u32,
    /// 现在就能复习的
    pub due: usize,
    /// 10 分钟内会到期的（刚答错的那些）
    pub soon: usize,
    /// 今天剩下要做的总张数
    pub total_left: usize,
    /// 粗估还要几分钟（每词按 30 秒）
    pub eta_min: u32,
}

/// 每个词平均花多久（秒），用来估时间
const SECS_PER_ITEM: u32 = 30;
/// 「稍后到」的窗口：10 分钟
const SOON_WINDOW: f64 = 600.0;

fn find_word<'a>(words: &'a [Word], deck: &str, key: &str) -> Option<&'a Word> {
    words.iter().find(|w| w.key(deck) == key)
}

fn due_keys_sorted(store: &Store, deck: &str, now: f64) -> Vec<String> {
    let mut keys: Vec<(String, f64)> = store
        .profile()
        .deck(deck)
        .map(|d| {
            d.states
                .iter()
                .filter(|(_, s)| srs::is_due(s, now))
                .map(|(k, s)| (k.clone(), s.due))
                .collect()
        })
        .unwrap_or_default();
    keys.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
    keys.into_iter().map(|(k, _)| k).collect()
}

/// 今天还没碰过的新词（按词库顺序，也就是 A→Z）
fn fresh_keys(store: &Store, deck: &str, words: &[Word], limit: usize) -> Vec<String> {
    let Some(dp) = store.profile().deck(deck) else {
        return words.iter().take(limit).map(|w| w.key(deck)).collect();
    };
    words
        .iter()
        .filter(|w| dp.get(&w.key(deck)).is_none())
        .take(limit)
        .map(|w| w.key(deck))
        .collect()
}

/// 建今天的队列：先排到期复习，再补新词到每日目标。
pub fn build_daily(store: &mut Store, deck: &str, words: &[Word], now: f64, today: &str) -> Session {
    store.roll_day_all(today);
    let goal = store.profile().goal.max(1) as usize;
    let done = store.profile().deck(deck).map(|d| d.new_today as usize).unwrap_or(0);
    let new_left = goal.saturating_sub(done);

    let mut items: Vec<QueueItem> = due_keys_sorted(store, deck, now)
        .into_iter()
        .map(|key| QueueItem { key, kind: ItemKind::Review })
        .collect();
    items.extend(
        fresh_keys(store, deck, words, new_left)
            .into_iter()
            .map(|key| QueueItem { key, kind: ItemKind::New }),
    );
    Session::from_items(items)
}

/// 到量之后再要一组：只给新词，不碰复习。
pub fn build_extra(store: &mut Store, deck: &str, words: &[Word], n: usize) -> Session {
    Session::from_items(
        fresh_keys(store, deck, words, n)
            .into_iter()
            .map(|key| QueueItem { key, kind: ItemKind::New })
            .collect(),
    )
}

/// 错题本整本重背（只取当前词库里还在错题本上的）
pub fn build_wrong(store: &Store, deck: &str, words: &[Word]) -> Session {
    let keys = store.profile().wrong_in(deck);
    let items = keys
        .into_iter()
        .filter(|k| find_word(words, deck, k).is_some())
        .map(|key| QueueItem { key, kind: ItemKind::Wrong })
        .collect();
    Session::from_items(items)
}

/// 错题本里点一条重背
pub fn build_single(store: &Store, deck: &str, words: &[Word], key: &str) -> Session {
    let _ = (store, deck);
    let _ = words;
    Session::from_items(vec![QueueItem { key: key.to_string(), kind: ItemKind::Wrong }])
}

/// 首页数字
pub fn day_plan(store: &Store, deck: &str, now: f64, _today: &str) -> DayPlan {
    let profile = store.profile();
    let goal = profile.goal.max(1);
    let dp = profile.deck(deck).cloned().unwrap_or_default();
    let new_done = dp.new_today;
    let new_left = goal.saturating_sub(new_done);

    let due = dp.states.values().filter(|s| srs::is_due(s, now)).count();
    let soon = dp
        .states
        .values()
        .filter(|s| s.seen > 0.0 && s.due > now && s.due <= now + SOON_WINDOW)
        .count();
    let total_left = due + new_left as usize;
    let eta_min = ((total_left as u32) * SECS_PER_ITEM + 59) / 60;

    DayPlan { new_done, goal, new_left, due, soon, total_left, eta_min }
}

/// 自评一次之后的结果
#[derive(Clone, Debug)]
pub struct Rated {
    /// 这个词之前没碰过（算今天的新词）
    pub was_new: bool,
    /// 这个词刚从错题本里出来
    pub left_wrong: bool,
    /// 下次什么时候再来，界面上的小字用
    pub next_wait: String,
    /// 下一次到期的时间戳
    pub next_due: f64,
}

/// 落库：更新盒子、今日计数、错题本
pub fn apply_rating(
    store: &mut Store,
    deck: &str,
    key: &str,
    rating: Rating,
    now: f64,
    today: &str,
) -> Rated {
    store.roll_day_all(today);
    let was_wrong = store.profile().wrong.iter().any(|k| k == key);

    let (was_new, next_due) = {
        let profile = store.profile_mut();
        let dp = profile.deck_mut(deck);
        let prev = dp.get(key).cloned();
        let was_new = prev.is_none();
        let st = srs::advance(prev.as_ref(), rating, now);
        let next_due = st.due;
        dp.put(key, st);
        if was_new {
            dp.new_today += 1;
        }
        (was_new, next_due)
    };

    let profile = store.profile_mut();
    match rating {
        Rating::Got => profile.remove_wrong(key),
        Rating::Forgot => profile.add_wrong(key),
        Rating::Fuzzy => {}
    }

    Rated {
        was_new,
        left_wrong: was_wrong && rating == Rating::Got,
        next_wait: srs::humanize_wait((next_due - now).max(0.0)),
        next_due,
    }
}

/// 把 key 换成词条（错题本、卡片渲染都要）
pub fn word_by_key<'a>(words: &'a [Word], deck: &str, key: &str) -> Option<&'a Word> {
    find_word(words, deck, key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::srs::{advance, Rating};

    const NOW: f64 = 1_800_000_000.0;
    const DAY: f64 = 86_400.0;
    const TODAY: &str = "2026-12-07";

    fn words() -> Vec<Word> {
        ["ability", "able", "about", "above"]
            .iter()
            .map(|w| Word {
                i: 0,
                w: (*w).to_string(),
                p: "/x/".into(),
                ps: "cmu".into(),
                pos: "n.".into(),
                m: "释义".into(),
                star: false,
                pg: 0,
                ex: Vec::new(),
                g: "A".into(),
            })
            .collect()
    }

    fn keys(s: &Session) -> Vec<String> {
        s.items.iter().map(|i| i.key.clone()).collect()
    }

    #[test]
    fn 今日队列先复习后排新词且只补到目标() {
        let mut store = Store::default();
        store.set_goal(5);
        // 昨天背过的 ability 已经到期；able 还没到期
        store.profile_mut().deck_mut("words").put(
            "words:ability",
            advance(None, Rating::Got, NOW - 2.0 * DAY),
        );
        store.profile_mut().deck_mut("words").put(
            "words:able",
            advance(None, Rating::Got, NOW),
        );

        let s = build_daily(&mut store, "words", &words(), NOW, TODAY);
        let k = keys(&s);
        assert_eq!(k, vec!["words:ability", "words:about", "words:above"]);
        assert_eq!(s.items[0].kind, ItemKind::Review);
        assert_eq!(s.items[1].kind, ItemKind::New);
        assert_eq!(s.len(), 3);
        assert!(!s.is_done());
    }

    #[test]
    fn 到量后额外一组只给没碰过的新词() {
        let mut store = Store::default();
        let w = words();
        crate::session::apply_rating(&mut store, "words", &w[0].key("words"), Rating::Got, NOW, TODAY);
        let s = build_extra(&mut store, "words", &w, 2);
        assert_eq!(keys(&s), vec!["words:able", "words:about"]);
        assert!(s.items.iter().all(|i| i.kind == ItemKind::New));
    }

    #[test]
    fn 自评落库_新词只计一次且错题进出正确() {
        let mut store = Store::default();
        let r1 = apply_rating(&mut store, "words", "words:ability", Rating::Forgot, NOW, TODAY);
        assert!(r1.was_new);
        assert!(!r1.left_wrong);
        assert_eq!(r1.next_wait, "10 分钟后");
        let dp = store.profile().deck("words").unwrap();
        assert_eq!(dp.new_today, 1);
        assert_eq!(dp.get("words:ability").unwrap().lapses, 1);
        assert_eq!(store.profile().wrong, vec!["words:ability"]);

        // 同一个词再评一次不算新词
        let r2 = apply_rating(&mut store, "words", "words:ability", Rating::Got, NOW + 60.0, TODAY);
        assert!(!r2.was_new);
        assert!(r2.left_wrong);
        assert_eq!(store.profile().deck("words").unwrap().new_today, 1);
        assert!(store.profile().wrong.is_empty());
        assert_eq!(r2.next_due, NOW + 60.0 + DAY);
    }

    #[test]
    fn 模糊不进错题也不清零计数() {
        let mut store = Store::default();
        apply_rating(&mut store, "words", "words:ability", Rating::Fuzzy, NOW, TODAY);
        assert!(store.profile().wrong.is_empty());
        assert_eq!(store.profile().deck("words").unwrap().new_today, 1);
        assert_eq!(
            store.profile().deck("words").unwrap().get("words:ability").unwrap().r#box,
            1
        );
    }

    #[test]
    fn 跨天背词会先把昨天归档() {
        let mut store = Store::default();
        {
            let dp = store.profile_mut().deck_mut("words");
            dp.day = "2026-12-06".into();
            dp.new_today = 3;
        }
        apply_rating(&mut store, "words", "words:ability", Rating::Got, NOW, TODAY);
        let dp = store.profile().deck("words").unwrap();
        assert_eq!(dp.new_today, 1);
        assert_eq!(dp.day, TODAY);
        assert_eq!(dp.history.get("2026-12-06"), Some(&3));
    }

    #[test]
    fn 错题本只收当前词库且只收词库里还存在的词() {
        let mut store = Store::default();
        store.profile_mut().add_wrong("words:ability");
        store.profile_mut().add_wrong("words:gone");
        store.profile_mut().add_wrong("phrases:a bit");
        let s = build_wrong(&store, "words", &words());
        assert_eq!(keys(&s), vec!["words:ability"]);
        assert_eq!(s.items[0].kind, ItemKind::Wrong);
    }

    #[test]
    fn 首页数字按今日目标与到期数计算() {
        let mut store = Store::default();
        store.set_goal(5);
        crate::session::apply_rating(&mut store, "words", "words:ability", Rating::Got, NOW, TODAY);
        // 刚答对：不在今天到期，新词 1/5
        let plan = day_plan(&store, "words", NOW + 60.0, TODAY);
        assert_eq!(plan.new_done, 1);
        assert_eq!(plan.new_left, 4);
        assert_eq!(plan.due, 0);
        assert_eq!(plan.total_left, 4);
        // 第二天到期：复习 1 + 新词 4
        let plan = day_plan(&store, "words", NOW + DAY + 1.0, TODAY);
        assert_eq!(plan.due, 1);
        assert_eq!(plan.total_left, 5);
        assert_eq!(plan.eta_min, 3); // 5 个 × 30 秒
    }

    #[test]
    fn 队列走完就结束() {
        let mut store = Store::default();
        store.profile_mut().add_wrong("words:ability");
        let mut s = build_wrong(&store, "words", &words());
        assert_eq!(s.current().map(|i| i.key.as_str()), Some("words:ability"));
        assert!(!s.advance());
        assert!(s.is_done());
        assert!(s.current().is_none());
    }
}
