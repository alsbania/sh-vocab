//! 界面层。
//!
//! 这一版是**功能骨架**：把「取词库 → 建队列 → 翻面 → 自评 → 存档」这条链路跑通，
//! 样式极简。视觉层等三版设计稿选定后交给 MiniMax-M4 重做，
//! 换 UI 时只需要替换本文件里的 view 结构，下面的信号和数据流不用动。

use leptos::prelude::*;
use serde::Deserialize;
use wasm_bindgen_futures::spawn_local;

use crate::models::{DeckIndex, Word};
use crate::srs::{self, Rating};
use crate::storage::{Profile, Store, DEFAULT_GOAL, PROFILE_KID, PROFILE_ME};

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
            Ok(mut v) => all.append(&mut v),
            Err(e) => {
                err.set(Some(e));
                loading.set(false);
                return;
            }
        }
    }
    words.set(all);
    loading.set(false);
}

/// 建今天的队列：先排到期复习，再补新词到每日目标
fn build_queue(store: &mut Store, deck_id: &str, words: &[Word]) -> Vec<Word> {
    let now = srs::now_secs();
    let today = srs::today_key();
    let profile = store.profile_mut();
    profile.deck_mut(deck_id).roll_day(&today);

    let dp = profile.deck(deck_id).cloned().unwrap_or_default();
    let goal = profile.goal.max(1) as usize;
    let new_left = goal.saturating_sub(dp.new_today as usize);

    let mut due: Vec<Word> = words
        .iter()
        .filter(|w| {
            dp.get(&w.key(deck_id))
                .map(|s| srs::is_due(s, now))
                .unwrap_or(false)
        })
        .cloned()
        .collect();
    due.sort_by(|a, b| {
        let da = dp.get(&a.key(deck_id)).map(|s| s.due).unwrap_or(0.0);
        let db = dp.get(&b.key(deck_id)).map(|s| s.due).unwrap_or(0.0);
        da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
    });

    let fresh: Vec<Word> = words
        .iter()
        .filter(|w| dp.get(&w.key(deck_id)).is_none())
        .take(new_left)
        .cloned()
        .collect();

    due.extend(fresh);
    due
}

/// 有道发音：失败时前端静默忽略（离线场景正常）
fn speak(word: &str) {
    let url = format!(
        "https://dict.youdao.com/dictvoice?audio={}&type=1",
        js_sys::encode_uri_component(word)
    );
    let audio = web_sys::HtmlAudioElement::new_with_src(&url);
    if let Ok(a) = audio {
        let _ = a.play();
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
    let queue = RwSignal::new(Vec::<Word>::new());
    let pos = RwSignal::new(0usize);
    let toast = RwSignal::new(None::<String>);

    // 任何改动都立刻落盘
    Effect::new(move |_| {
        let s = store.get();
        s.save();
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

    // 切词库：重新加载 + 清空队列
    let switch_deck = move |id: String| {
        if deck_id.get_untracked() == id {
            return;
        }
        deck_id.set(id.clone());
        words.set(Vec::new());
        queue.set(Vec::new());
        pos.set(0);
        loading.set(true);
        if let Some(ix) = index.get_untracked() {
            spawn_local(async move {
                load_deck(&id, &ix, words, loading, err).await;
            });
        }
    };

    let start_session = move || {
        let mut s = store.get_untracked();
        let did = deck_id.get_untracked();
        let q = build_queue(&mut s, &did, &words.get_untracked());
        store.set(s);
        if q.is_empty() {
            toast.set(Some("今天的量已经做完了".to_string()));
            return;
        }
        queue.set(q);
        pos.set(0);
        revealed.set(false);
        screen.set(Screen::Study);
    };

    let rate = move |r: Rating| {
        let did = deck_id.get_untracked();
        let Some(w) = queue.get_untracked().get(pos.get_untracked()).cloned() else {
            return;
        };
        let key = w.key(&did);
        let now = srs::now_secs();
        let mut s = store.get_untracked();
        let today = srs::today_key();
        let profile = s.profile_mut();
        profile.deck_mut(&did).roll_day(&today);
        let prev = profile
            .deck(&did)
            .and_then(|d| d.get(&key))
            .cloned();
        let was_new = prev.is_none();
        let st = srs::advance(prev.as_ref(), r, now);
        let profile = s.profile_mut();
        profile.deck_mut(&did).put(&key, st);
        if was_new {
            profile.deck_mut(&did).new_today += 1;
        }
        match r {
            Rating::Got => profile.remove_wrong(&key),
            Rating::Forgot => profile.add_wrong(&key),
            Rating::Fuzzy => {}
        }
        store.set(s);

        let next = pos.get_untracked() + 1;
        if next >= queue.get_untracked().len() {
            screen.set(Screen::Home);
            pos.set(0);
            queue.set(Vec::new());
            toast.set(Some("这一轮背完了".to_string()));
        } else {
            pos.set(next);
            revealed.set(false);
        }
    };

    // 首页进度数字
    let home_stats = move || {
        let did = deck_id.get_untracked();
        let s = store.get();
        let p = s.profile();
        let dp = p.deck(&did).cloned().unwrap_or_default();
        let now = srs::now_secs();
        let due = dp.due_keys(now).len();
        let goal = p.goal.max(1);
        (dp.new_today, goal, due, dp.touched(), p.wrong.len())
    };

    view! {
        <main class="app">
            <header class="bar">
                <span class="brand">"考纲词汇"</span>
                {move || {
                    let s = store.get();
                    view! {
                        <button class="pill" on:click=move |_| {
                            let cur = store.get_untracked().active_profile.clone();
                            let mut v = store.get_untracked();
                            v.active_profile = if cur == PROFILE_ME { PROFILE_KID.to_string() } else { PROFILE_ME.to_string() };
                            store.set(v);
                        }>{
                            let name = s.profile().name.clone();
                            name
                        }</button>
                    }
                }}
            </header>

            {move || err.get().map(|e| view! { <p class="err">{e}</p> })}
            {move || toast.get().map(|t| view! {
                <p class="toast" on:click=move |_| toast.set(None)>{t}</p>
            })}

            {move || match screen.get() {
                Screen::Home => view! {
                    <section class="screen">
                        {
                            let (new_today, goal, due, touched, wrong) = home_stats();
                            view! {
                                <div class="hero">
                                    <p class="hero-num">{format!("{new_today}")}<span class="slash">{format!("/{goal}")}</span></p>
                                    <p class="hero-cap">"今天的新词"</p>
                                </div>
                                <div class="row">
                                    <div class="cell"><b>{format!("{due}")}</b><span>"待复习"</span></div>
                                    <div class="cell"><b>{format!("{touched}")}</b><span>"已接触"</span></div>
                                    <div class="cell"><b>{format!("{wrong}")}</b><span>"错题"</span></div>
                                </div>
                                <button class="primary" on:click=move |_| start_session()>
                                    {if due > 0 { "开始复习" } else { "继续背" }}
                                </button>
                                <div class="deckpick">
                                    {move || index.get().map(|ix| ix.decks.into_iter().map(|d| {
                                        let id = d.id.clone();
                                        let active = deck_id.get() == d.id;
                                        view! {
                                            <button class=if active { "chip on" } else { "chip" }
                                                on:click=move |_| switch_deck(id.clone())>
                                                {format!("{} {}", d.short, d.count)}
                                            </button>
                                        }
                                    }).collect_view())}
                                </div>
                            }.into_any()
                        }
                    </section>
                }.into_any(),

                Screen::Study => view! {
                    <section class="screen study">
                        {move || {
                            let q = queue.get();
                            let i = pos.get();
                            match q.get(i).cloned() {
                                None => view! { <p class="muted">"队列空了"</p> }.into_any(),
                                Some(w) => {
                                    let k = w.key(&deck_id.get_untracked());
                                    let st = store.get().profile().deck(&deck_id.get_untracked()).and_then(|d| d.get(&k).cloned());
                                    let is_review = st.is_some();
                                    let speaker_word = w.w.clone();
                                    view! {
                                        <div class="progress">
                                            <span>{format!("{} / {}", i + 1, q.len())}</span>
                                            <span>{if is_review { "复习" } else { "新词" }}</span>
                                        </div>
                                        <div class="card" class:flip=move || revealed.get()
                                            on:click=move |_| revealed.update(|v| *v = !*v)>
                                            <p class="word">{w.w.clone()}</p>
                                            <p class="ipa">{w.p.clone()}</p>
                                            {(!w.pos.is_empty()).then(|| view! { <p class="pos">{w.pos.clone()}</p> })}
                                            {move || revealed.get().then(|| view! {
                                                <div class="back">
                                                    <p class="meaning">{w.m.clone()}</p>
                                                    <div class="examples">
                                                        {w.ex.iter().cloned().map(|e| view! {
                                                            <div class="ex">
                                                                <p class="en">{e.en}</p>
                                                                <p class="zh">{e.zh}</p>
                                                            </div>
                                                        }).collect_view()}
                                                    </div>
                                                </div>
                                            })}
                                        </div>
                                        <div class="actions">
                                            {if revealed.get() {
                                                view! {
                                                    <button class="btn got" on:click=move |_| rate(Rating::Got)>"记住了"</button>
                                                    <button class="btn fuzzy" on:click=move |_| rate(Rating::Fuzzy)>"模糊"</button>
                                                    <button class="btn forgot" on:click=move |_| rate(Rating::Forgot)>"忘了"</button>
                                                }.into_any()
                                            } else {
                                                view! {
                                                    <button class="btn ghost" on:click=move |_| speak(&speaker_word)>"听发音"</button>
                                                    <button class="btn" on:click=move |_| revealed.set(true)>"看答案"</button>
                                                }.into_any()
                                            }}
                                        </div>
                                    }.into_any()
                                }
                            }
                        }}
                    </section>
                }.into_any(),

                Screen::Wrong => view! {
                    <section class="screen">
                        <h2>"错题本"</h2>
                        {move || {
                            let s = store.get();
                            let did = deck_id.get_untracked();
                            let keys = s.profile().wrong.clone();
                            if keys.is_empty() {
                                return view! { <p class="muted">"还没有错题。答「忘了」的词会进这里。"</p> }.into_any();
                            }
                            let all = words.get();
                            view! {
                                <ul class="wronglist">
                                    {keys.into_iter().map(|k| {
                                        let w = all.iter().find(|w| w.key(&did) == k).cloned();
                                        let k2 = k.clone();
                                        view! {
                                            <li>
                                                <span class="kw">{w.as_ref().map(|x| x.w.clone()).unwrap_or_else(|| k.clone())}</span>
                                                <span class="km">{w.as_ref().map(|x| x.m.clone()).unwrap_or_default()}</span>
                                                <button class="mini" on:click=move |_| {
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
                    </section>
                }.into_any(),

                Screen::Settings => view! {
                    <section class="screen">
                        <h2>"设置"</h2>
                        <div class="field">
                            <span>"每日新词"</span>
                            <div class="stepper">
                                <button on:click=move |_| {
                                    let mut v = store.get_untracked();
                                    let g = v.profile_mut().goal.max(1);
                                    v.profile_mut().goal = g.saturating_sub(5).max(5);
                                    store.set(v);
                                }>"−"</button>
                                <b>{move || store.get().profile().goal}</b>
                                <button on:click=move |_| {
                                    let mut v = store.get_untracked();
                                    let g = v.profile_mut().goal;
                                    v.profile_mut().goal = (g + 5).min(200);
                                    store.set(v);
                                }>"+"</button>
                            </div>
                        </div>
                        <button class="ghost" on:click=move |_| {
                            let txt = store.get_untracked().export_json();
                            let _ = js_sys::eval(&format!(
                                "(()=>{{const b=new Blob([{}],{{type:'application/json'}});const a=document.createElement('a');a.href=URL.createObjectURL(b);a.download='sh-vocab-backup.json';a.click();}})()",
                                serde_json::to_string(&txt).unwrap_or_else(|_| "\"\"".into())
                            ));
                        }>"导出备份"</button>
                        <p class="muted small">"进度只存在这台设备的浏览器里。换手机前先导出。"</p>
                    </section>
                }.into_any(),
            }}

            <nav class="tabs">
                {[Screen::Home, Screen::Study, Screen::Wrong, Screen::Settings].into_iter().map(|s| {
                    view! {
                        <button class:on=move || screen.get() == s
                            on:click=move |_| {
                                if s == Screen::Study {
                                    start_session();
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
