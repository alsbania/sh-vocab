//! 界面层 —— 方向「刻度尺」。
//!
//! 视觉母题：遗忘曲线是一把尺，七个刻度 = 七个记忆盒子（当天 / 1 / 2 / 4 / 7 / 15 / 30 天）。
//! 规格见 docs/design-decision.md，三版初稿见 design-demos/m4/。
//!
//! 这里只做视图：拿 session 的结果画界面，把点击交回 session / storage。
//! 排程、存档结构、队列规则都在 session.rs / srs.rs / storage.rs，本文件不改它们。

use leptos::prelude::*;
use serde::Deserialize;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{spawn_local, JsFuture};

use crate::audio::speak;
use crate::models::{tag_group, DeckIndex, Word};
use crate::session::{self, ItemKind, Session};
use crate::srs::{self, Rating};
use crate::storage::{DeckProgress, Store, WordState, PROFILE_KID, PROFILE_ME};

/// 七个盒子的刻度标签，顺序对应 srs::INTERVALS
const BOX_LABELS: [&str; 7] = ["当天", "1 天", "2 天", "4 天", "7 天", "15 天", "30 天"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Screen {
    Home,
    Study,
    Wrong,
    Settings,
}

impl Screen {
    fn label(self) -> &'static str {
        match self {
            Screen::Home => "首页",
            Screen::Study => "背诵",
            Screen::Wrong => "错题",
            Screen::Settings => "设置",
        }
    }
}

/// A–Z 里一组的进度：浅柱 = 这组多少词，深柱 = 背下来多少
struct GroupStat {
    key: String,
    count: u32,
    learned: usize,
}

async fn fetch_json<T>(url: String) -> Result<T, String>
where
    T: for<'de> Deserialize<'de>,
{
    let resp = gloo_net::http::Request::get(&url)
        .send()
        .await
        .map_err(|e| format!("请求 {url} 失败：{e}"))?;
    if !resp.ok() {
        return Err(format!("请求 {url} 返回 {}", resp.status()));
    }
    resp.json::<T>()
        .await
        .map_err(|e| format!("解析 {url} 失败：{e}"))
}

/// 把一本词库的所有字母文件拼起来
async fn load_deck(
    deck_id: &str,
    index: &DeckIndex,
    words: RwSignal<Vec<Word>>,
    loading: RwSignal<bool>,
    err: RwSignal<Option<String>>,
) {
    let Some(deck) = index.deck(deck_id) else {
        err.set(Some(format!("词库里没有 {deck_id}")));
        loading.set(false);
        return;
    };
    let mut all: Vec<Word> = Vec::new();
    for g in &deck.groups {
        match fetch_json::<Vec<Word>>(g.file.clone()).await {
            Ok(mut v) => {
                tag_group(&mut v, &g.key);
                all.append(&mut v);
            }
            Err(e) => {
                err.set(Some(e));
                loading.set(false);
                return;
            }
        }
    }
    tidy_order(&mut all);
    words.set(all);
    loading.set(false);
}

/// 同字母组内，含非字母字符的词（如 "A.M."）排到纯字母词后面。
/// 只动 Rust 侧的展示顺序，不改 data/，也不打乱 A→Z 的分组顺序。
fn tidy_order(words: &mut [Word]) {
    let mut i = 0;
    while i < words.len() {
        let g = words[i].g.clone();
        let mut j = i;
        while j < words.len() && words[j].g == g {
            j += 1;
        }
        words[i..j].sort_by_key(|w| !w.w.chars().all(|c| c.is_ascii_alphabetic()));
        i = j;
    }
}

/// 七个盒子里各有多少词（首页那把尺）
fn box_counts(dp: &DeckProgress) -> [usize; 7] {
    let mut out = [0usize; 7];
    for s in dp.states.values() {
        out[(s.r#box as usize).min(6)] += 1;
    }
    out
}

#[component]
pub fn App() -> impl IntoView {
    let store = RwSignal::new(Store::load());
    let index = RwSignal::new(None::<DeckIndex>);
    let deck_id = RwSignal::new(String::from("words"));
    let words = RwSignal::new(Vec::<Word>::new());
    let loading = RwSignal::new(true);
    let err = RwSignal::new(None::<String>);
    let screen = RwSignal::new(Screen::Home);
    let revealed = RwSignal::new(false);
    let ses = RwSignal::new(Session::default());
    let toast = RwSignal::new(None::<String>);
    let flash = RwSignal::new(None::<String>);

    // 轻提示：1.5 秒后自己收起。连续触发时只收掉自己那条，不误伤后一条
    let flash_for = move |msg: String| {
        flash.set(Some(msg.clone()));
        let cb = wasm_bindgen::closure::Closure::once(move || {
            if flash.get_untracked().as_deref() == Some(msg.as_str()) {
                flash.set(None);
            }
        });
        if let Some(win) = web_sys::window() {
            let f: &js_sys::Function = cb.as_ref().unchecked_ref();
            let _ = win.set_timeout_with_callback_and_timeout_and_arguments_0(f, 1500);
        }
        cb.forget();
    };
    let pending_import = RwSignal::new(None::<String>);
    let import_err = RwSignal::new(None::<String>);

    // 任何改动都立刻落盘
    Effect::new(move |_| {
        let s = store.get();
        s.save();
    });

    // 打开就翻页：昨天的新词计数归档进历史，首页不会还显示昨天的数
    Effect::new(move |_| {
        let mut s = store.get_untracked();
        s.roll_day_all(&srs::today_key());
        store.set(s);
    });

    // 启动：拿词库索引，再加载当前词库
    Effect::new(move |_| {
        spawn_local(async move {
            match fetch_json::<DeckIndex>("data/index.json".to_string()).await {
                Ok(ix) => {
                    index.set(Some(ix.clone()));
                    load_deck(&deck_id.get_untracked(), &ix, words, loading, err).await;
                }
                Err(e) => {
                    err.set(Some(e));
                    loading.set(false);
                }
            }
        });
    });

    let switch_deck = move |id: String| {
        if deck_id.get_untracked() == id {
            return;
        }
        deck_id.set(id.clone());
        words.set(Vec::new());
        ses.set(Session::default());
        loading.set(true);
        if let Some(ix) = index.get_untracked() {
            spawn_local(async move {
                load_deck(&id, &ix, words, loading, err).await;
            });
        }
    };

    let enter = move |s: Session| {
        ses.set(s);
        revealed.set(false);
        screen.set(Screen::Study);
    };

    // 今日队列：先到期复习，再补新词
    let start_daily = move || {
        let mut s = store.get_untracked();
        let did = deck_id.get_untracked();
        let q = session::build_daily(
            &mut s,
            &did,
            &words.get_untracked(),
            srs::now_secs(),
            &srs::today_key(),
        );
        store.set(s);
        if q.is_empty() {
            toast.set(Some("今天的量已经做完了".to_string()));
            return;
        }
        enter(q);
    };

    // 到量之后再要一组：只给新词
    let start_extra = move || {
        let mut s = store.get_untracked();
        let did = deck_id.get_untracked();
        let q = session::build_extra(&mut s, &did, &words.get_untracked(), 5);
        store.set(s);
        if q.is_empty() {
            toast.set(Some("这本词库已经背到头了".to_string()));
            return;
        }
        enter(q);
    };

    let start_wrong = move || {
        let s = store.get_untracked();
        let did = deck_id.get_untracked();
        let q = session::build_wrong(&s, &did, &words.get_untracked());
        if q.is_empty() {
            toast.set(Some("错题本是空的".to_string()));
            return;
        }
        enter(q);
    };

    let start_single = move |key: String| {
        let s = store.get_untracked();
        let did = deck_id.get_untracked();
        enter(session::build_single(&s, &did, &words.get_untracked(), &key));
    };

    // 底部「背诵」：有没做完的一轮就接着做，否则开新一轮
    let open_study = move || {
        let cur = ses.get_untracked();
        if !cur.is_empty() && !cur.is_done() {
            screen.set(Screen::Study);
        } else {
            start_daily();
        }
    };

    let rate = move |r: Rating| {
        let cur = ses.get_untracked();
        let Some(item) = cur.current().cloned() else {
            return;
        };
        let did = deck_id.get_untracked();
        let mut s = store.get_untracked();
        session::apply_rating(
            &mut s,
            &did,
            &item.key,
            r,
            srs::now_secs(),
            &srs::today_key(),
        );
        store.set(s);

        let mut cur = ses.get_untracked();
        if cur.advance() {
            ses.set(cur);
            revealed.set(false);
        } else {
            ses.set(Session::default());
            revealed.set(false);
            screen.set(Screen::Home);
            toast.set(Some("这一轮背完了".to_string()));
        }
    };

    // 首页要画的全部数字
    let home = move || {
        let did = deck_id.get();
        let s = store.get();
        let now = srs::now_secs();
        let plan = session::day_plan(&s, &did, now, &srs::today_key());
        let dp = s.profile().deck(&did).cloned().unwrap_or_default();
        let wrong = s.profile().wrong_count_in(&did);
        let touched = dp.touched();
        let boxes = box_counts(&dp);
        let (groups, total) = index
            .get()
            .and_then(|ix| ix.deck(&did).map(|d| (d.groups.clone(), d.count)))
            .unwrap_or_default();
        // 固定铺满 A–Z 26 个槽位：词库里没有的字母（比如 X）也留一个空槽，
        // 轴标签始终是完整的 26 个字母，孩子能逐个念出来。
        let stats: Vec<GroupStat> = ('A'..='Z')
            .map(|c| {
                let key = c.to_string();
                match groups.iter().find(|g| g.key.eq_ignore_ascii_case(&key)) {
                    Some(g) => GroupStat { key, count: g.count, learned: dp.group_touched(&g.key) },
                    None => GroupStat { key, count: 0, learned: 0 },
                }
            })
            .collect();
        (plan, wrong, touched, total, boxes, stats)
    };

    // 当前这张卡
    let current = move || -> Option<(Word, ItemKind, Option<WordState>, usize, usize)> {
        let cur = ses.get();
        let item = cur.current().cloned()?;
        let did = deck_id.get();
        let all = words.get();
        let w = session::word_by_key(&all, &did, &item.key).cloned()?;
        let s = store.get();
        let st = s.profile().deck(&did).and_then(|d| d.get(&item.key)).cloned();
        Some((w, item.kind, st, cur.position(), cur.len()))
    };

    let home_view = move || {
        let (plan, wrong, touched, total, boxes, stats) = home();
        let ticks = (plan.goal as usize).clamp(1, 40);
        let filled = if plan.goal as usize <= 40 {
            plan.new_done as usize
        } else {
            (plan.new_done as usize * 40) / plan.goal as usize
        };
        let maxc = stats.iter().map(|g| g.count).max().unwrap_or(1).max(1);
        let maxb = boxes.iter().copied().max().unwrap_or(1).max(1);
        let left_line = if plan.new_left > 0 {
            format!("还剩 {} 个 · 约 {} 分钟", plan.new_left, plan.eta_min)
        } else {
            "今天的量做完了".to_string()
        };
        let (label, sub) = if plan.due > 0 {
            (format!("先复习 {} 张", plan.due), format!("还剩 {} 个新词", plan.new_left))
        } else if plan.new_left > 0 {
            ("继续背".to_string(), format!("还剩 {} 个", plan.new_left))
        } else {
            ("再背 5 个".to_string(), "今天的量已经做完了".to_string())
        };
        view! {
            <section class="screen">
                <p class="cap">{format!("{} · 今天的新词", srs::date_line())}</p>
                <p class="big">{plan.new_done}<i>{format!(" / {}", plan.goal)}</i></p>
                <p class="left">{left_line}</p>
                <div class="ruler">
                    {(0..ticks).map(|i| {
                        let cls = if i < filled { "on" } else { "" };
                        view! { <span class=cls></span> }
                    }).collect_view()}
                </div>
                <div class="scale">
                    <span>{format!("已背 {}", plan.new_done)}</span>
                    <span>{format!("目标 {}", plan.goal)}</span>
                </div>

                <div class="box">
                    {if boxes.iter().all(|n| *n == 0) {
                        view! {
                            <>
                                <h3>"遗忘曲线"</h3>
                                <p class="note">"背过的词会按 1 / 2 / 4 / 7 / 15 / 30 天回到这里"</p>
                            </>
                        }.into_any()
                    } else {
                        view! {
                            <>
                                <h3>{format!("遗忘曲线 · {} 个词在尺上的位置", touched)}</h3>
                                <div class="ticks">
                                    {boxes.iter().enumerate().map(|(b, n)| {
                                        let h = 4 + (56 * (*n)) / maxb;
                                        let cls = if *n > 0 { "has" } else { "" };
                                        view! {
                                            <div class=cls style={format!("height:{h}px")}>
                                                <em>{*n}</em><b>{BOX_LABELS[b]}</b>
                                            </div>
                                        }
                                    }).collect_view()}
                                </div>
                            </>
                        }.into_any()
                    }}
                </div>

                <div class="az">
                    {stats.iter().map(|g| {
                        let h = 6 + (38 * g.count) / maxc;
                        let pct = if g.count > 0 { (g.learned as u32 * 100 / g.count).min(100) } else { 0 };
                        view! {
                            <div>
                                <u style={format!("height:{h}px")}><s style={format!("height:{pct}%")}></s></u>
                            </div>
                        }
                    }).collect_view()}
                </div>
                <div class="azlab">
                    {stats.iter().map(|g| view! { <span>{g.key.to_uppercase()}</span> }).collect_view()}
                </div>
                <div class="scale">
                    <span>"A–Z · 26 组"</span>
                    <span>{format!("已背 {} / {}", touched, total)}</span>
                </div>

                <div class="decks">
                    {move || index.get().map(|ix| ix.decks.into_iter().map(|d| {
                        let id = d.id.clone();
                        let active = deck_id.get() == d.id;
                        view! {
                            <button class=if active { "pill on" } else { "pill" }
                                on:click=move |_| switch_deck(id.clone())>
                                {format!("{} {}", d.name, d.count)}
                            </button>
                        }
                    }).collect_view())}
                </div>
                {move || loading.get().then(|| view! { <p class="note">"正在载入词库…"</p> })}

                <div class="foot">
                    <div class="pair">
                        <button on:click=move |_| screen.set(Screen::Wrong)>
                            "错题本 "<b>{wrong}</b>
                        </button>
                        <button on:click=move |_| start_daily()>
                            "待复习 "<b>{plan.due}</b>
                            {(plan.soon > 0).then(|| view! {
                                <small>{format!("另有 {} 个 10 分钟后再考", plan.soon)}</small>
                            })}
                        </button>
                    </div>
                    <button class="go" on:click=move |_| {
                        if plan.total_left > 0 { start_daily(); } else { start_extra(); }
                    }>{label}<em>{sub}</em></button>
                </div>
            </section>
        }
        .into_any()
    };

    let study_view = move || {
        let Some((w, kind, st, i, len)) = current() else {
            return view! {
                <section class="screen">
                    <p class="muted">"队列空了"</p>
                </section>
            }
            .into_any();
        };
        let next = match &st {
            Some(s) => format!("下次 {}", srs::humanize_wait(srs::secs_until(s, srs::now_secs()))),
            None => "第一次见".to_string(),
        };
        let boxi = st.as_ref().map(|s| s.r#box as usize).unwrap_or(0);
        let say1 = w.w.clone();
        let w2 = w.clone();
        view! {
            <section class="screen">
                <div class="study-top">
                    <span class="tag">{kind.label()}</span>
                    <span>{format!("{} / {}", i + 1, len)}</span>
                </div>
                <div class="card" on:click=move |_| revealed.update(|v| *v = !*v)>
                    <p class="word">{w.w.clone()}</p>
                    // 词组没有音标（p 为空）时不渲染这一行，免得单词和「听发音」之间空一块
                    {(!w.p.is_empty()).then(|| view! { <p class="ipa">{w.p.clone()}</p> })}
                    <button class="say" on:click=move |ev: web_sys::MouseEvent| {
                        ev.stop_propagation();
                        let on = store.get_untracked().speak_on();
                        speak(&say1, on);
                    }>"听发音"</button>
                    <div class="mini">
                        {(0..7).map(|b| {
                            let cls = if b == boxi { "here" } else { "" };
                            view! { <i class=cls></i> }
                        }).collect_view()}
                        <span>{next}</span>
                    </div>
                    {move || revealed.get().then(|| view! {
                        <div class="back">
                            {(!w2.pos.is_empty()).then(|| view! { <p class="pos">{w2.pos.clone()}</p> })}
                            <p class="mean">{w2.m.clone()}</p>
                            {w2.ex.iter().map(|e| view! {
                                <div class="ex">
                                    <p class="en">{e.en.clone()}</p>
                                    <p class="zh">{e.zh.clone()}</p>
                                </div>
                            }).collect_view()}
                        </div>
                    })}
                    {move || (!revealed.get()).then(|| view! {
                        <p class="hint">"先自己回想，再点一下看答案"</p>
                    })}
                </div>
                <div class="foot">
                    {move || {
                        if revealed.get() {
                            view! {
                                <div class="rate">
                                    <button class="got" on:click=move |_| rate(Rating::Got)>"记住了"</button>
                                    <button on:click=move |_| rate(Rating::Fuzzy)>"模糊"</button>
                                    <button class="forgot" on:click=move |_| rate(Rating::Forgot)>"忘了"</button>
                                </div>
                            }.into_any()
                        } else {
                            // 正面底部只留「看答案」整宽一个；发音用音标下面那个，不重复
                            view! {
                                <div class="rate">
                                    <button class="got" on:click=move |_| revealed.set(true)>"看答案"</button>
                                </div>
                            }.into_any()
                        }
                    }}
                </div>
            </section>
        }
        .into_any()
    };

    let wrong_view = move || {
        let s = store.get();
        let did = deck_id.get();
        let keys = s.profile().wrong_in(&did);
        let all = words.get();
        let n = keys.len();
        let items: Vec<(String, Option<Word>)> = keys
            .into_iter()
            .map(|k| {
                let w = session::word_by_key(&all, &did, &k).cloned();
                (k, w)
            })
            .collect();
        view! {
            <section class="screen">
                <p class="cap">{format!("错题本 · {n} 个词")}</p>
                {move || if items.is_empty() {
                    view! { <p class="muted">"还没有错题。答「忘了」的词会进这里。"</p> }.into_any()
                } else {
                    view! {
                        <ul class="wl">
                            {items.iter().map(|(k, w)| {
                                let k2 = k.clone();
                                let k3 = k.clone();
                                let label = w.as_ref().map(|x| x.w.clone()).unwrap_or_else(|| k.clone());
                                let mean = w.as_ref().map(|x| x.m.clone()).unwrap_or_default();
                                view! {
                                    <li>
                                        <b>{label}</b>
                                        <span>{mean}</span>
                                        <button on:click=move |_| start_single(k3.clone())>"重背"</button>
                                        <button on:click=move |_| {
                                            let mut v = store.get_untracked();
                                            v.profile_mut().remove_wrong(&k2);
                                            store.set(v);
                                        }>"移出"</button>
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                    }.into_any()
                }}
                <div class="foot">
                    <button class="go" on:click=move |_| start_wrong()>
                        {format!("一键重背 · {n} 个词")}
                    </button>
                </div>
            </section>
        }
        .into_any()
    };

    // 导入备份：先挑文件、读文本，二次确认之后才覆盖
    let pick_file = move |_: web_sys::MouseEvent| {
        if let Some(el) = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.get_element_by_id("import-file"))
        {
            let input: web_sys::HtmlInputElement = el.unchecked_into();
            input.click();
        }
    };

    let on_file = move |ev: web_sys::Event| {
        let Some(target) = ev.target() else { return };
        let input: web_sys::HtmlInputElement = target.unchecked_into();
        let Some(file) = input.files().and_then(|l| l.get(0)) else { return };
        input.set_value("");
        spawn_local(async move {
            match JsFuture::from(file.text()).await {
                Ok(v) => match v.as_string() {
                    Some(txt) => {
                        import_err.set(None);
                        pending_import.set(Some(txt));
                    }
                    None => import_err.set(Some("读不出文件内容".to_string())),
                },
                Err(_) => import_err.set(Some("读文件失败".to_string())),
            }
        });
    };

    let confirm_import = move |_: web_sys::MouseEvent| {
        let Some(txt) = pending_import.get_untracked() else { return };
        match Store::replace_from(&txt) {
            Ok(new) => {
                store.set(new);
                ses.set(Session::default());
                pending_import.set(None);
                import_err.set(None);
                toast.set(Some("备份已导入".to_string()));
            }
            Err(e) => {
                pending_import.set(None);
                import_err.set(Some(e));
            }
        }
    };

    let settings_view = move || {
        let s = store.get();
        let streak = s.streak_days(&srs::today_key());
        let ids = s.profile_ids();
        let active = s.active_profile.clone();
        let goal = s.profile().goal;
        let speak_on = s.speak_on();
        view! {
            <section class="screen">
                <p class="cap">"设置"</p>
                <div class="field">
                    <span>"档案"</span>
                    <span class="topact">
                        {ids.into_iter().map(|id| {
                            let id2 = id.clone();
                            let name = s.profiles.get(&id).map(|p| p.name.clone()).unwrap_or_else(|| id.clone());
                            let on = id == active;
                            view! {
                                <button class=if on { "pill on" } else { "pill" }
                                    on:click=move |_| {
                                        let mut v = store.get_untracked();
                                        v.switch_profile(&id2);
                                        store.set(v);
                                    }>{name}</button>
                            }
                        }).collect_view()}
                    </span>
                </div>
                <div class="field">
                    <span>"每日新词"</span>
                    <div class="stepper">
                        <button on:click=move |_| {
                            let mut v = store.get_untracked();
                            let g = v.profile().goal;
                            v.set_goal(g.saturating_sub(5));
                            store.set(v);
                        }>"−"</button>
                        <b>{goal}</b>
                        <button on:click=move |_| {
                            let mut v = store.get_untracked();
                            let g = v.profile().goal;
                            v.set_goal(g + 5);
                            store.set(v);
                        }>"+"</button>
                    </div>
                </div>
                <div class="field">
                    <span>"发音"</span>
                    <button class=if speak_on { "pill on" } else { "pill" } on:click=move |_| {
                        let mut v = store.get_untracked();
                        let cur = v.speak_on();
                        v.set_speak(!cur);
                        store.set(v);
                    }>{if speak_on { "开" } else { "关" }}</button>
                </div>
                <div class="field">
                    <span>"备份"</span>
                    <span class="topact">
                        <button class="pill" on:click=move |_| {
                            let txt = store.get_untracked().export_json();
                            let _ = js_sys::eval(&format!(
                                "(()=>{{const b=new Blob([{}],{{type:'application/json'}});const a=document.createElement('a');a.href=URL.createObjectURL(b);a.download='sh-vocab-backup.json';a.click();}})()",
                                serde_json::to_string(&txt).unwrap_or_else(|_| "\"\"".into())
                            ));
                        }>"导出备份"</button>
                        <button class="pill" on:click=pick_file>"导入备份"</button>
                    </span>
                </div>
                <input id="import-file" class="hidden-file" type="file"
                    accept=".json,application/json" on:change=on_file />
                {move || import_err.get().map(|e| view! { <p class="err">{e}</p> })}
                {move || pending_import.get().map(|_| view! {
                    <div class="confirm">
                        <p>"导入备份会覆盖当前两个档案的全部进度，且不能撤销。"</p>
                        <div class="pair">
                            <button on:click=move |_| pending_import.set(None)>"取消"</button>
                            <button class="forgot" on:click=confirm_import>"覆盖并导入"</button>
                        </div>
                    </div>
                })}
                <div class="field">
                    <span>"坚持"</span>
                    <span class="streak">{format!("已连续 {} 天", streak)}</span>
                </div>
                <p class="note">"进度只存在这台设备的浏览器里。换手机前先导出。"</p>
                <div class="foot">
                    <button class="go" on:click=move |_| screen.set(Screen::Home)>"回到首页"</button>
                </div>
            </section>
        }
        .into_any()
    };

    view! {
        <main class="app">
            <header class="top">
                <span class="brand">"考纲词汇"</span>
                <span class="topact">
                    {move || {
                        let name = store.get().profile().name.clone();
                        view! {
                            <button class="pill" on:click=move |_| {
                                let mut v = store.get_untracked();
                                let next = if v.active_profile == PROFILE_ME { PROFILE_KID } else { PROFILE_ME };
                                v.switch_profile(next);
                                let to = v.profile().name.clone();
                                store.set(v);
                                flash_for(format!("已切换到 {to}"));
                            }>{format!("档案：{name}")}</button>
                        }
                    }}
                    <button class="pill" class:on=move || screen.get() == Screen::Settings
                        on:click=move |_| screen.set(Screen::Settings)>"设置"</button>
                </span>
            </header>

            {move || err.get().map(|e| view! { <p class="err">{e}</p> })}
            {move || toast.get().map(|t| view! {
                <p class="toast" on:click=move |_| toast.set(None)>{t}</p>
            })}
            {move || flash.get().map(|t| view! {
                <p class="toast flash">{t}</p>
            })}

            {move || {
                // 四个屏都读同一批信号：任何改动都重画当前屏
                let _ = store.get();
                let _ = deck_id.get();
                let _ = index.get();
                let _ = words.get();
                let _ = loading.get();
                let _ = ses.get();
                let _ = revealed.get();
                match screen.get() {
                    Screen::Home => home_view(),
                    Screen::Study => study_view(),
                    Screen::Wrong => wrong_view(),
                    Screen::Settings => settings_view(),
                }
            }}

            <nav class="seg">
                {[Screen::Home, Screen::Study, Screen::Wrong].into_iter().map(|s| {
                    view! {
                        <button class:on=move || screen.get() == s
                            on:click=move |_| {
                                if s == Screen::Study {
                                    open_study();
                                } else {
                                    screen.set(s);
                                }
                            }>{s.label()}</button>
                    }
                }).collect_view()}
            </nav>
        </main>
    }
}
