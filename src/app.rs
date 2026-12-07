//! 界面层 —— 一个屏只做一件事，主要操作都在屏幕下半部。
//!
//! 1. 首页是唯一入口：背词、错题本、设置都从这里进，没有底部导航。
//! 2. 词库和档案切换放在首页底部，因为这是高频操作；设置页只放每天新词、发音、备份。
//! 3. 加载中 / 没数据 / 做完了 / 离线，每种都有话说，不白屏、不显示 0。
//!
//! 排程、存档、队列规则都在 session.rs / srs.rs / storage.rs，这里只做视图。
//! 颜色、字号、圆角见仓库根目录的 DESIGN.md。

use leptos::prelude::*;
use serde::Deserialize;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{spawn_local, JsFuture};

use crate::audio::speak;
use crate::models::{tag_group, Deck, DeckIndex, Word};
use crate::session::{self, Session};
use crate::srs::{self, Rating};
use crate::storage::Store;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Screen {
    Home,
    Study,
    Wrong,
    Settings,
    Done,
}

async fn fetch_json<T>(url: String) -> Result<T, String>
where
    T: for<'de> Deserialize<'de>,
{
    let resp = gloo_net::http::Request::get(&url)
        .send()
        .await
        .map_err(|_| format!("{url} 没取到，检查一下网络或刷新页面"))?;
    if !resp.ok() {
        return Err(format!("{url} 返回 {}", resp.status()));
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
        err.set(Some(format!("词库里没有「{deck_id}」这一本")));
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

/// 索引 + 当前词库一起载入（首次打开和「重试」都走这）
async fn load_everything(
    deck_id: String,
    index: RwSignal<Option<DeckIndex>>,
    words: RwSignal<Vec<Word>>,
    loading: RwSignal<bool>,
    err: RwSignal<Option<String>>,
) {
    loading.set(true);
    err.set(None);
    let ix = match index.get_untracked() {
        Some(ix) => ix,
        None => match fetch_json::<DeckIndex>("data/index.json".to_string()).await {
            Ok(ix) => {
                index.set(Some(ix.clone()));
                ix
            }
            Err(e) => {
                err.set(Some(e));
                loading.set(false);
                return;
            }
        },
    };
    load_deck(&deck_id, &ix, words, loading, err).await;
}

/// 同字母组内，含非字母字符的词（如 "A.M."）排到纯字母词后面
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

/// 断网了？发音会退回系统语音，界面上给一句提示
fn is_offline() -> bool {
    web_sys::window().map(|w| !w.navigator().on_line()).unwrap_or(false)
}

/// 词库里查不到时给个占位词条，至少不白屏
fn placeholder_word(key: &str) -> Word {
    Word {
        i: 0,
        w: key.split_once(':').map(|(_, w)| w.to_string()).unwrap_or_else(|| key.to_string()),
        p: String::new(),
        ps: "none".to_string(),
        pos: String::new(),
        m: "词库里找不到这个词".to_string(),
        star: false,
        pg: 0,
        ex: Vec::new(),
        g: String::new(),
    }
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
    let round_total = RwSignal::new(0u32);
    let round_forgot = RwSignal::new(0u32);
    let pending_import = RwSignal::new(None::<String>);
    let import_err = RwSignal::new(None::<String>);
    // 首页「已掌握」展开后显示各字母进度
    let az_open = RwSignal::new(false);
    // 上一张答了「忘了」时，下一张顶上给一句提示
    let hint = RwSignal::new(None::<String>);

    // 轻提示：两秒后自己收起
    let show_toast = move |msg: String| {
        toast.set(Some(msg.clone()));
        let cb = wasm_bindgen::closure::Closure::once(move || {
            if toast.get_untracked().as_deref() == Some(msg.as_str()) {
                toast.set(None);
            }
        });
        if let Some(win) = web_sys::window() {
            let f: &js_sys::Function = cb.as_ref().unchecked_ref();
            let _ = win.set_timeout_with_callback_and_timeout_and_arguments_0(f, 2000);
        }
        cb.forget();
    };

    // 任何改动都立刻落盘
    Effect::new(move |_| {
        store.get().save();
    });

    // 打开就翻页：昨天的新词计数归档，首页不会还显示昨天的数
    Effect::new(move |_| {
        let mut s = store.get_untracked();
        s.roll_day_all(&srs::today_key());
        store.set(s);
    });

    // 启动
    Effect::new(move |_| {
        spawn_local(load_everything(
            deck_id.get_untracked(),
            index,
            words,
            loading,
            err,
        ));
    });

    let retry = move || {
        spawn_local(load_everything(
            deck_id.get_untracked(),
            index,
            words,
            loading,
            err,
        ));
    };

    let switch_deck = move |id: String| {
        if deck_id.get_untracked() == id {
            return;
        }
        deck_id.set(id.clone());
        words.set(Vec::new());
        ses.set(Session::default());
        hint.set(None);
        spawn_local(load_everything(id, index, words, loading, err));
    };

    let switch_profile = move |id: String| {
        let mut v = store.get_untracked();
        if v.switch_profile(&id) {
            v.roll_day_all(&srs::today_key());
            store.set(v);
            ses.set(Session::default());
            hint.set(None);
        }
    };

    let enter = move |s: Session| {
        round_total.set(0);
        round_forgot.set(0);
        ses.set(s);
        revealed.set(false);
        hint.set(None);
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
            show_toast("今天的量已经做完了".to_string());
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
            show_toast("这本词库已经背到头了".to_string());
            return;
        }
        enter(q);
    };

    let start_wrong = move || {
        let s = store.get_untracked();
        let did = deck_id.get_untracked();
        let q = session::build_wrong(&s, &did, &words.get_untracked());
        if q.is_empty() {
            show_toast("错题本是空的".to_string());
            return;
        }
        enter(q);
    };

    let start_single = move |key: String| {
        let s = store.get_untracked();
        let did = deck_id.get_untracked();
        enter(session::build_single(&s, &did, &words.get_untracked(), &key));
    };

    // 主按钮：这一轮没做完就接着做，否则开新一轮
    let open_study = move || {
        let cur = ses.get_untracked();
        if !cur.is_empty() && !cur.is_done() {
            revealed.set(false);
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
        round_total.update(|n| *n += 1);
        if r == Rating::Forgot {
            round_forgot.update(|n| *n += 1);
        }
        hint.set(if r == Rating::Forgot {
            Some("刚才那个 10 分钟后再来".to_string())
        } else {
            None
        });

        let mut cur = ses.get_untracked();
        if cur.advance() {
            ses.set(cur);
            revealed.set(false);
        } else {
            ses.set(Session::default());
            revealed.set(false);
            hint.set(None);
            screen.set(Screen::Done);
        }
    };

    // ── 公共状态块 ──────────────────────────────────────────────────
    let loading_block = || {
        view! {
            <section class="screen state">
                <p class="meta">"正在载入词库…"</p>
            </section>
        }
        .into_any()
    };

    let error_block = move || {
        let msg = err.get().unwrap_or_else(|| "出了点问题".to_string());
        view! {
            <section class="screen state">
                <p class="state-title">"词库没载入进来"</p>
                <p class="meta">{msg}</p>
                {is_offline().then(|| view! {
                    <p class="meta">"现在没网。联网后再试，已背的进度都在本机。"</p>
                })}
                <div class="actions">
                    <button class="primary" on:click=move |_| retry()>"再试一次"</button>
                </div>
            </section>
        }
        .into_any()
    };

    let empty_block = move || {
        view! {
            <section class="screen state">
                <p class="state-title">"这本词库是空的"</p>
                <p class="meta">"换一本词库，或者重新载入试试。"</p>
                <div class="actions">
                    <button class="primary" on:click=move |_| retry()>"重新载入"</button>
                </div>
            </section>
        }
        .into_any()
    };

    // ── 首页 ────────────────────────────────────────────────────────
    let home_view = move || {
        if loading.get() && words.get().is_empty() {
            return loading_block();
        }
        if err.get().is_some() {
            return error_block();
        }
        if words.get().is_empty() {
            return empty_block();
        }

        let did = deck_id.get();
        let s = store.get();
        let now = srs::now_secs();
        let plan = session::day_plan(&s, &did, now, &srs::today_key());
        let dp = s.profile().deck(&did).cloned().unwrap_or_default();
        let wrong_cards = session::build_wrong(&s, &did, &words.get_untracked()).len();

        let deck = index.get().and_then(|ix| ix.deck(&did).cloned());
        let total = deck.as_ref().map(|d| d.count).unwrap_or(0);
        let letters: Vec<(String, u32, usize)> = deck
            .as_ref()
            .map(|d| {
                d.groups
                    .iter()
                    .map(|g| (g.key.clone(), g.count, dp.group_touched(&g.key)))
                    .collect()
            })
            .unwrap_or_default();
        let learned: usize = letters.iter().map(|(_, _, n)| *n).sum();
        let decks: Vec<Deck> = index.get().map(|ix| ix.decks.clone()).unwrap_or_default();
        let ids = s.profile_ids();
        let active = s.active_profile.clone();

        let done = plan.total_left == 0;
        let sub = if done {
            if plan.soon > 0 {
                format!("还有 {} 个过一会儿要重考", plan.soon)
            } else {
                "明天再来".to_string()
            }
        } else if plan.due > 0 && plan.new_left > 0 {
            format!("复习 {} · 新词 {} · 约 {} 分钟", plan.due, plan.new_left, plan.eta_min)
        } else if plan.due > 0 {
            format!("都是复习 · 约 {} 分钟", plan.eta_min)
        } else {
            format!("都是新词 · 约 {} 分钟", plan.eta_min)
        };
        let pct = if plan.goal == 0 { 0 } else { (plan.new_done * 100 / plan.goal).min(100) };

        view! {
            <section class="screen home">
                <header class="bar spread">
                    <span class="bar-meta">{srs::date_line()}</span>
                    <button class="bar-btn" on:click=move |_| screen.set(Screen::Settings)>
                        "设置"
                    </button>
                </header>

                <div class="status-wrap">
                <div class="status">
                    {if done {
                        view! { <p class="big solo">"今天背完了"</p> }.into_any()
                    } else {
                        view! { <p class="big"><b>{plan.total_left}</b>" 个要背"</p> }.into_any()
                    }}
                    <p class="meta">{sub}</p>
                    <div class="meter"><i style=format!("width: {pct}%")></i></div>
                    <p class="meta">{format!("今日新词 {} / {}", plan.new_done, plan.goal)}</p>
                    {is_offline().then(|| view! {
                        <p class="meta">"离线中，不影响背词，发音可能没声音"</p>
                    })}
                </div>
                </div>

                <div class="actions">
                    {if done {
                        view! {
                            <button class="primary" on:click=move |_| start_extra()>
                                "再背 5 个"
                            </button>
                        }.into_any()
                    } else {
                        view! {
                            <button class="primary" on:click=move |_| open_study()>
                                {if plan.new_done > 0 { "继续背" } else { "开始背" }}
                            </button>
                        }.into_any()
                    }}
                </div>

                <ul class="rows">
                    <li>
                        <button class="row" on:click=move |_| screen.set(Screen::Wrong)>
                            <span>"错题本"</span>
                            <b>{format!("{} 个", wrong_cards)}</b>
                        </button>
                    </li>
                    <li>
                        <button class="row" on:click=move |_| az_open.update(|v| *v = !*v)>
                            <span>"已掌握"</span>
                            <b>{format!("{} / {}", learned, total)}</b>
                        </button>
                    </li>
                </ul>

                {move || az_open.get().then(|| view! {
                    <div class="az">
                        {letters.iter().map(|(k, count, n)| {
                            let cls = if *count > 0 && n >= &(*count as usize) {
                                "az-cell done"
                            } else if *n > 0 {
                                "az-cell some"
                            } else {
                                "az-cell"
                            };
                            view! {
                                <div class=cls>
                                    <span class="az-l">{k.to_uppercase()}</span>
                                    <span class="az-n">{*n}</span>
                                </div>
                            }
                        }).collect_view()}
                        <p class="meta az-note">"按首字母，字母下面是已背下的词数"</p>
                    </div>
                })}

                <div class="pick">
                    <span>"词库"</span>
                    <div class="seg">
                        {decks.into_iter().map(|d| {
                            let id = d.id.clone();
                            let on = d.id == did;
                            view! {
                                <button class=if on { "on" } else { "" }
                                    on:click=move |_| switch_deck(id.clone())>{d.short}</button>
                            }
                        }).collect_view()}
                    </div>
                </div>
                <div class="pick">
                    <span>"档案"</span>
                    <div class="seg">
                        {ids.into_iter().map(|id| {
                            let id2 = id.clone();
                            let name = s
                                .profiles
                                .get(&id)
                                .map(|p| p.name.clone())
                                .unwrap_or_else(|| id.clone());
                            let on = id == active;
                            view! {
                                <button class=if on { "on" } else { "" }
                                    on:click=move |_| switch_profile(id2.clone())>{name}</button>
                            }
                        }).collect_view()}
                    </div>
                </div>
            </section>
        }
        .into_any()
    };

    // ── 背诵 ────────────────────────────────────────────────────────
    let study_view = move || {
        let cur = ses.get();
        let Some(item) = cur.current().cloned() else {
            return view! {
                <section class="screen state">
                    <p class="state-title">"这一轮没有词了"</p>
                    <div class="actions">
                        <button class="primary" on:click=move |_| screen.set(Screen::Home)>
                            "回首页"
                        </button>
                    </div>
                </section>
            }
            .into_any();
        };
        let did = deck_id.get();
        let all = words.get();
        let w = session::word_by_key(&all, &did, &item.key)
            .cloned()
            .unwrap_or_else(|| placeholder_word(&item.key));
        let pos = cur.position() + 1;
        let len = cur.len();
        let kind = item.kind.label();
        let say_word = w.w.clone();
        let say_on = store.get_untracked().speak_on();
        let word = w.w.clone();
        let ipa = w.p.clone();
        let pos_txt = w.pos.clone();
        let mean = w.m.clone();
        let ex: Vec<(String, String)> =
            w.ex.iter().take(2).map(|e| (e.en.clone(), e.zh.clone())).collect();
        let offline = is_offline() && say_on;

        view! {
            <section class="screen study">
                <header class="bar spread">
                    <button class="bar-btn" on:click=move |_| screen.set(Screen::Home)>
                        "返回"
                    </button>
                    <span class="bar-meta">{format!("{} · {} / {}", kind, pos, len)}</span>
                </header>

                {move || hint.get().map(|t| view! { <p class="meta">{t}</p> })}

                <div class="card" on:click=move |_| revealed.update(|v| *v = !*v)>
                    <div class="card-body">
                        <p class="word">{word}</p>
                        {(!ipa.is_empty()).then(|| view! { <p class="ipa">{ipa}</p> })}
                        <button class="say" on:click=move |ev: web_sys::MouseEvent| {
                            ev.stop_propagation();
                            speak(&say_word, say_on);
                        }>"听发音"</button>

                        {move || revealed.get().then(|| view! {
                            <div class="back">
                                {(!pos_txt.is_empty()).then(|| view! { <p class="pos">{pos_txt.clone()}</p> })}
                                <p class="mean">{mean.clone()}</p>
                                {ex.iter().map(|(en, zh)| view! {
                                    <div class="ex">
                                        <p>{en.clone()}</p>
                                        <p class="zh">{zh.clone()}</p>
                                    </div>
                                }).collect_view()}
                            </div>
                        })}

                        {move || (!revealed.get()).then(|| view! {
                            <p class="meta hint">"先自己回想一下"</p>
                        })}
                    </div>
                </div>

                {offline.then(|| view! { <p class="meta">"离线中，发音可能没声音"</p> })}

                <div class="actions">
                    {move || if revealed.get() {
                        view! {
                            <div class="rate">
                                <button class="ghost" on:click=move |_| rate(Rating::Forgot)>
                                    "忘了"
                                </button>
                                <button class="ghost" on:click=move |_| rate(Rating::Fuzzy)>
                                    "模糊"
                                </button>
                                <button class="primary" on:click=move |_| rate(Rating::Got)>
                                    "记住了"
                                </button>
                            </div>
                        }.into_any()
                    } else {
                        view! {
                            <button class="primary" on:click=move |_| revealed.set(true)>
                                "看答案"
                            </button>
                        }.into_any()
                    }}
                </div>
            </section>
        }
        .into_any()
    };

    // ── 收尾 ────────────────────────────────────────────────────────
    let done_view = move || {
        let n = round_total.get();
        let f = round_forgot.get();
        view! {
            <section class="screen state">
                <p class="big solo">{format!("背完了 {} 个", n)}</p>
                <p class="meta">
                    {if f > 0 {
                        format!("其中 {} 个答了「忘了」，已进错题本", f)
                    } else {
                        "一个都没忘".to_string()
                    }}
                </p>
                <div class="actions">
                    <button class="primary" on:click=move |_| screen.set(Screen::Home)>
                        "回首页"
                    </button>
                    {(f > 0).then(|| view! {
                        <button class="ghost" on:click=move |_| start_wrong()>"重背错题"</button>
                    })}
                </div>
            </section>
        }
        .into_any()
    };

    // ── 错题本 ──────────────────────────────────────────────────────
    let wrong_view = move || {
        if loading.get() && words.get().is_empty() {
            return loading_block();
        }
        if err.get().is_some() {
            return error_block();
        }
        let s = store.get();
        let did = deck_id.get();
        let all = words.get();
        let items: Vec<(String, String, String)> = s
            .profile()
            .wrong_in(&did)
            .into_iter()
            .filter_map(|k| {
                let w = session::word_by_key(&all, &did, &k)?;
                Some((k, w.w.clone(), w.m.clone()))
            })
            .collect();
        let n = items.len();

        view! {
            <section class="screen wrong">
                <header class="bar">
                    <button class="bar-btn" on:click=move |_| screen.set(Screen::Home)>
                        "返回"
                    </button>
                    <span class="bar-title">{format!("错题本 {}", n)}</span>
                </header>

                {if n == 0 {
                    view! {
                        <div class="state-body">
                            <p class="state-title">"还没有错题"</p>
                            <p class="meta">"背词时答「忘了」的词会进这里。"</p>
                        </div>
                    }.into_any()
                } else {
                    view! {
                        <ul class="wlist">
                            {items.into_iter().map(|(k, w, m)| {
                                let k1 = k.clone();
                                let k2 = k.clone();
                                view! {
                                    <li>
                                        <button class="wmain" on:click=move |_| start_single(k1.clone())>
                                            <span class="wtxt">
                                                <b>{w}</b>
                                                <span>{m}</span>
                                            </span>
                                            <span class="wgo">"重背"</span>
                                        </button>
                                        <button class="wout" on:click=move |_| {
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

                {if n > 0 {
                    view! {
                        <div class="actions">
                            <button class="primary" on:click=move |_| start_wrong()>
                                {format!("全部重背 {} 个", n)}
                            </button>
                        </div>
                    }.into_any()
                } else {
                    view! {
                        <div class="actions">
                            <button class="ghost" on:click=move |_| screen.set(Screen::Home)>
                                "回首页"
                            </button>
                        </div>
                    }.into_any()
                }}
            </section>
        }
        .into_any()
    };

    // ── 设置 ────────────────────────────────────────────────────────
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
                show_toast("备份已导入".to_string());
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
        let goal = s.profile().goal;
        let speak_on = s.speak_on();

        view! {
            <section class="screen settings">
                <header class="bar">
                    <button class="bar-btn" on:click=move |_| screen.set(Screen::Home)>
                        "返回"
                    </button>
                    <span class="bar-title">"设置"</span>
                </header>

                <div class="set">
                    <div class="set-row">
                        <span>"每天新词"</span>
                        <span class="stepper">
                            <button class="step" aria-label="减少" on:click=move |_| {
                                let mut v = store.get_untracked();
                                let g = v.profile().goal;
                                v.set_goal(g.saturating_sub(5));
                                store.set(v);
                            }>"−"</button>
                            <b>{goal}</b>
                            <button class="step" aria-label="增加" on:click=move |_| {
                                let mut v = store.get_untracked();
                                let g = v.profile().goal;
                                v.set_goal(g + 5);
                                store.set(v);
                            }>"+"</button>
                        </span>
                    </div>

                    <div class="set-row">
                        <span>"发音"</span>
                        <div class="seg">
                            <button class=if speak_on { "on" } else { "" } on:click=move |_| {
                                let mut v = store.get_untracked();
                                v.set_speak(true);
                                store.set(v);
                            }>"开"</button>
                            <button class=if speak_on { "" } else { "on" } on:click=move |_| {
                                let mut v = store.get_untracked();
                                v.set_speak(false);
                                store.set(v);
                            }>"关"</button>
                        </div>
                    </div>

                    <div class="set-row">
                        <span>"备份"</span>
                        <span class="pair-btns">
                            <button class="btn" on:click=move |_| {
                                let txt = store.get_untracked().export_json();
                                let _ = js_sys::eval(&format!(
                                    "(()=>{{const b=new Blob([{}],{{type:'application/json'}});const a=document.createElement('a');a.href=URL.createObjectURL(b);a.download='sh-vocab-backup.json';a.click();}})()",
                                    serde_json::to_string(&txt).unwrap_or_else(|_| "\"\"".into())
                                ));
                            }>"导出"</button>
                            <button class="btn" on:click=pick_file>"导入"</button>
                        </span>
                    </div>
                </div>
                <input id="import-file" class="hidden-file" type="file"
                    accept=".json,application/json" on:change=on_file />

                {move || import_err.get().map(|e| view! { <p class="err">{e}</p> })}
                {move || pending_import.get().map(|_| view! {
                    <div class="confirm">
                        <p>"导入会覆盖这台设备上两个档案的全部进度，不能撤销。"</p>
                        <div class="pair">
                            <button class="ghost" on:click=move |_| pending_import.set(None)>"取消"</button>
                            <button class="primary" on:click=confirm_import>"覆盖并导入"</button>
                        </div>
                    </div>
                })}

                <p class="meta foot-note">
                    {format!("已连续 {} 天 · 进度只存在这台设备的浏览器里，换手机前先导出", streak)}
                </p>
            </section>
        }
        .into_any()
    };

    view! {
        <main class="app">
            {move || toast.get().map(|t| view! {
                <p class="toast" on:click=move |_| toast.set(None)>{t}</p>
            })}

            {move || {
                let _ = store.get();
                let _ = deck_id.get();
                let _ = index.get();
                let _ = words.get();
                let _ = loading.get();
                let _ = ses.get();
                let _ = revealed.get();
                let _ = err.get();
                match screen.get() {
                    Screen::Home => home_view(),
                    Screen::Study => study_view(),
                    Screen::Wrong => wrong_view(),
                    Screen::Settings => settings_view(),
                    Screen::Done => done_view(),
                }
            }}
        </main>
    }
}
