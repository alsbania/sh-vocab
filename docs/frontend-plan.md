# 前端实施方案（Leptos CSR · 四个屏重做）

> 依据：`docs/design-spec.md`（需求与硬约束）、`AGENTS.md`（无路由/无后端/词库是生成物）、
> 现有 `src/{app,models,srs,storage}.rs`。
>
> **视觉方向说明**：三版初稿（包豪斯 / 标杆 / 原研哉）已归档到 `design-demos/_archive/`，**不作为选定方向**，
> 视觉方向由前端（M4）自主决定（见 `docs/direction-approved.md`）。因此本文只锁定**结构、状态、引擎接口和交互机制**，
> 不锁定颜色与字体 token；§4 里的 CSS 参数暂取 `_archive/master.html` 的取值作参考，最终随选定方向调整。
>
> **职责边界**：引擎（词库数据、排程、存档结构）归主代理；本文 §3 列出的引擎缺口需主代理确认后由其实现或授权改动，
> 前端只负责视图层与 `src/session.rs` 这类纯 UI 侧编排。
>
> 本文只做规划，**不改任何 .rs**。落地时按「§5 落地顺序」推进。

---

## 1. 组件拆分

### 1.1 目录结构

```
src/
  main.rs                 不变（mount_to_body(app::App)）
  app.rs                  只留 App 外壳：context 提供、存档 Effect、Screen 分支、tabbar、toast
  models.rs               词库结构（补 §3-A 的字段/函数）
  srs.rs                  排程（补 §3-C）
  storage.rs              存档（补 §3-B）
  session.rs              【新增】队列与「今日计划」引擎，从 app.rs 里搬出来
  audio.rs                【新增】发音（有道 + Web Speech 兜底 + 开关）
  components/
    mod.rs                pub use 各组件
    home.rs               HomeScreen + DayRuler + GroupGrid + DeckSwitch + ProfileSwitch
    study.rs              StudyScreen + FlashCard + RatingBar + CardRuler
    wrong.rs              WrongScreen + WrongRow
    settings.rs           SettingsScreen + GoalStepper + BackupPanel + SpeakToggle
    tabbar.rs             TabBar
    toast.rs              Toast
style/main.css            全部样式（沿用 master.html 的 token，不引入框架）
```

### 1.2 组件清单

| 组件 | 文件 | 负责什么 | 关键 props / 依赖 |
|---|---|---|---|
| `App` | `src/app.rs` | 顶层：`provide_context` 五个信号、`Effect` 落盘、启动拉 `data/index.json`、按 `Screen` 分支渲染、挂 `TabBar` + `Toast` | — |
| `HomeScreen` | `components/home.rs` | 首页一屏：日期行 + 档案切换、今日大数字 + 刻度、A-Z 分组网格、待复习/错题本两个次级入口、「继续背」主按钮 | context：store / deck_id / index / words / actions |
| `DayRuler` | `components/home.rs` | 今日进度条：`goal` 个单位，已完成 / 当前 / 未开始三态。**具体图形随视觉方向定**（初稿里是 20 根墨线） | `done: Memo<u32>`, `goal: Memo<u32>` |
| `GroupGrid` | `components/home.rs` | 25/26 个字母格：字母（衬线）+「已背/总数」，三档墨色表示进度 | `rows: Memo<Vec<GroupRow>>` |
| `DeckSwitch` | `components/home.rs` | 考纲单词 1785 / 考纲词组 346 两个文字按钮，选中加下划线 | `on_switch: Callback<String>` |
| `ProfileSwitch` | `components/home.rs` | 「孩子 | 我」两个词 + 一条竖线，点击切档案 | `on_switch: Callback<String>` |
| `StudyScreen` | `components/study.rs` | 背诵/复习/错题重背共用：顶部 badge（新词/复习/错题）+ `13 / 20` 计数、细刻度、卡片区、底部自评条 | context：session（队列 + 位置 + 模式） |
| `FlashCard` | `components/study.rs` | 一张卡：正面只有单词 + 音标 + 圆形发音按钮；背面词性 + 释义 + 英中例句。**正反两面常驻 DOM**，靠 CSS 3D 翻面 | `word: Word`, `revealed: RwSignal<bool>`, `on_speak: Callback<()>` |
| `RatingBar` | `components/study.rs` | 三档自评「记住了 / 模糊 / 忘了」，未翻面时占位但不可点 | `on_rate: Callback<Rating>`, `revealed: RwSignal<bool>` |
| `CardRuler` | `components/study.rs` | 本轮进度（本轮第几个 / 共几个），图形随视觉方向定 | `pos: Memo<usize>`, `len: Memo<usize>` |
| `WrongScreen` | `components/wrong.rs` | 错题本：标题 + 「共 N 词」+ 列表 + 「一键重背」 | context：store / deck_id / words / actions |
| `WrongRow` | `components/wrong.rs` | 一行：单词 + 音标 + 释义 + 「忘了 N 次」；点行进入单卡重背 | `word: Word`, `lapses: u32`, `on_pick: Callback<String>` |
| `SettingsScreen` | `components/settings.rs` | 设置：档案切换、每日目标、发音开关、备份导出/导入 | context：store / actions |
| `GoalStepper` | `components/settings.rs` | 每日新词 −/＋，步长 5，范围 5..=200 | `value: Memo<u32>`, `on_change: Callback<u32>` |
| `BackupPanel` | `components/settings.rs` | 导出 JSON（Blob 下载）+ 导入（`input[type=file]` 读文本后 `Store::import_json`） | `on_import: Callback<String>` |
| `TabBar` | `components/tabbar.rs` | 底部三格：今日 / 背诵 / 错题；选中态一条 2px 墨线 + 文字变墨色 | `current: Memo<Screen>`, `on_go: Callback<Screen>` |
| `Toast` | `components/toast.rs` | 一次性提示（「这一轮背完了」「今天的量已经做完了」），2.4s 自动消失，可点掉 | `msg: RwSignal<Option<String>>` |

**不拆的**：不给「数字」「标签」这类原子建组件。Leptos 的信号是细粒度的，拆太碎只会让 props 签名变长。

### 1.3 `Screen` 枚举

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen { Home, Study, Wrong, Settings }
```
保持四个值不变（AGENTS.md 明确不引 router）。「设置」不在 tabbar 里，从首页右上角文字入口进（见 §6 Q3）。

---

## 2. 状态归属

### 2.1 放在 `App` 顶层 + `provide_context`

| 信号 | 类型 | 理由 |
|---|---|---|
| `store` | `RwSignal<Store>` | **唯一写入点**。落盘 `Effect` 必须和它同生共死；任何组件写它都会立刻存盘，不能出现第二个副本 |
| `index` | `RwSignal<Option<DeckIndex>>` | 启动拉一次，首页/设置都要读（A-Z 分组总数、词库名） |
| `deck_id` | `RwSignal<String>` | 首页切换词库会重建 words 和 session，跨屏可见 |
| `words` | `RwSignal<Vec<Word>>` | 当前词库全部词条（1785/346）。错题本要按 key 反查释义，背诵要建队列，两屏共用一份，避免重复 fetch |
| `loading` / `err` | `RwSignal<bool>` / `RwSignal<Option<String>>` | 骨架屏和错误条是全局的，不属于任何一屏 |
| `screen` | `RwSignal<Screen>` | tab 切换要跨组件写 |
| `session` | `RwSignal<Option<Session>>` | **关键**：队列 + 当前位置必须活在顶层。现在点「背诵」tab 会重新 `build_queue`，等于把背到一半的进度丢掉；放进顶层后切 tab 只是切视图，卡片停在原地 |
| `toast` | `RwSignal<Option<String>>` | 任何屏都能弹 |
| `actions` | `AppActions`（一组 `Callback`） | 跨屏动作（开始今日、开始错题重背、加一组、切词库、切档案），用 context 传避免 props 钻三层 |

```rust
#[derive(Clone, Copy)]
pub struct AppActions {
    pub start_daily: Callback<()>,      // 建今日队列（到期复习 + 新词到目标）
    pub start_extra: Callback<()>,      // 今日做完后「再加一组」
    pub start_wrong: Callback<()>,      // 错题本一键重背
    pub start_one: Callback<String>,    // 错题本点某一行
    pub switch_deck: Callback<String>,
    pub switch_profile: Callback<String>,
    pub go: Callback<Screen>,
}
```

### 2.2 下沉到组件

| 信号 | 组件 | 理由 |
|---|---|---|
| `revealed` | `StudyScreen` | 纯视图状态，翻没翻面不影响存档；换下一张时重置（见 §4.1） |
| `pressed: RwSignal<Option<Rating>>` | `RatingBar` | 自评按下的 120ms 手感反馈 + 防连点，出了这个组件没人关心 |
| `flipped_at: RwSignal<f64>` | `StudyScreen` | 翻面时间戳，用来吞掉翻面后 250ms 内的误触 |
| `wrong_filter`（全部 / 只看当前词库） | `WrongScreen` | 列表局部筛选 |
| `import_err` | `BackupPanel` | 导入失败的提示只跟这个面板有关 |

### 2.3 用 `Memo` 而不是信号

派生值一律 `Memo::new`，不落信号：`day_plan`（今日数字）、`group_rows`（A-Z 进度）、`wrong_rows`（错题列表带释义）、`can_start`（队列是否为空）。理由：派生值存信号会出现「两个真相」，且 `Memo` 只在依赖变时重算，首页 26 格的计算不会白跑。

### 2.4 为什么用 context 而不是 props

Leptos 的信号是细粒度的，context 传的是**句柄**不是数据，不会引起整棵子树重渲染。这里跨屏共享的信号有 8 个，首页→分组网格→字母格这种三层结构用 props 会让每个组件签名都带 5 个参数；context 一次 `provide_context`、各处 `use_context().expect("App 未提供 store")`。**约定**：context 只放「顶层信号 + actions」，组件自己的状态不许往上塞。

### 2.5 现状里必须改掉的两处

1. `app.rs` 的 `home_stats` 用 `get_untracked()` 读 `deck_id`、`Effect` 里 `store.get()` 落盘——`home_stats` 要改成 `Memo` 并正常依赖 `deck_id`/`store`，否则切词库后首页数字不刷新。
2. `start_session` 每次点 tab 都重建队列。改成：有 `session` 就直接 `go(Study)`，没有才 `start_daily`。

---

## 3. 引擎缺口清单

> 记号：**必需** = 做不出需求里的界面；**建议** = 体验/正确性补强。

### A. `src/models.rs`

| # | 缺口 | 签名 | 级别 | 说明 |
|---|---|---|---|---|
| A1 | `Word` 没有分组信息，A-Z 进度无从算起 | `#[serde(skip)] pub g: String` 加字段 + `impl Word { pub fn tag_group(&mut self, g: &str) }` | 必需 | `load_deck` 每 fetch 完一个 `group.file` 就给这批词打上 `group.key`。用 `skip` 字段不污染 `data/` 的 JSON schema（词库是生成物，不能反向改） |
| A2 | key → (deck, 词) 反解 | `pub fn split_key(key: &str) -> Option<(&str, &str)>` | 必需 | `Profile::wrong` 是**跨词库**的 `Vec<String>`，现在错题本会把词组库的错题也列出来、且用单词库去反查（查不到就显示原始 key）。必须能按 `"words:"` 前缀过滤 |
| A3 | 按 key 建索引 | `pub fn index_by_key<'a>(words: &'a [Word], deck: &str) -> HashMap<String, &'a Word>` | 必需 | 错题本现在是 `words.iter().find(...)`，N 个错题 × 1785 词 = 线性扫；建一次 HashMap 复用 |

### B. `src/storage.rs`

| # | 缺口 | 签名 | 级别 | 说明 |
|---|---|---|---|---|
| B1 | A-Z 已背数 | `impl DeckProgress { pub fn group_touched(&self, group: &str) -> usize }` | 必需 | 遍历 `states` 的 key，取词部分首字母（忽略大小写）匹配。**不依赖 `words`**，首页不加载词库也能算（`Group.count` 来自 `index.json`） |
| B2 | `DeckProgress::cursor` 字段现在没人写也没人读 | 要么删掉，要么定义成「下次从哪个字母开始」并写进 `session.rs` | 建议 | 见 §6 Q5：按字母顺序推进，还是随机/按星标？先确认再决定 |
| B3 | 到期数不要分配 `Vec` | `pub fn due_count(&self, now: f64) -> usize` | 建议 | 首页每次渲染都 `due_keys().len()`，会克隆一堆 `String` |
| B4 | 下一次到期时间 | `pub fn next_due_at(&self, now: f64) -> Option<f64>` | 建议 | 「今天没有要复习的了，最快 10 分钟后」这类文案要用（配 `srs::humanize_wait`） |
| B5 | 错题按词库过滤 | `impl Profile { pub fn wrong_in(&self, deck: &str) -> Vec<&str>; pub fn wrong_count_in(&self, deck: &str) -> usize }` | 必需 | 配合 A2 |
| B6 | 跨天清零要覆盖全部词库 | `impl Store { pub fn roll_day_all(&mut self, today: &str) }` | 必需 | 现在 `roll_day` 只在 `build_queue`/`rate` 里对当前词库调。**半夜过后直接打开首页，`new_today` 还是昨天的数**，今日进度会显示错 |
| B7 | 档案切换/列表 | `impl Store { pub fn switch_profile(&mut self, id: &str) -> bool; pub fn profile_ids(&self) -> Vec<String> }` | 必需 | 现在切档案是 `app.rs` 里手写 if/else 翻转 `active_profile`；设置页要列出两个档案让家长选 |
| B8 | 每日目标边界 | `impl Store { pub fn set_goal(&mut self, goal: u32) }`（clamp 到 5..=200） | 建议 | 现在 clamp 逻辑散在两个 `on:click` 里 |
| B9 | 发音开关没地方存 | `Profile` 加 `#[serde(default = "yes")] pub speak: bool` + `impl Store { pub fn speak_on(&self) -> bool; pub fn set_speak(&mut self, on: bool) }` | 必需 | spec 设置页要求「发音开关」；`Store` 是 v1，加 `default` 字段向后兼容旧存档 |
| B10 | 导入后要整体替换并落盘 | `impl Store { pub fn replace_from(txt: &str) -> Result<Store, String> }` | 建议 | 复用现有 `import_json`，外层做「解析成功才替换」，避免坏文件把存档清空 |
| B11 | 坚持天数（家长视角） | `DeckProgress` 加 `pub streak: u32` / `pub last_day: String` | 待定 | spec 硬约束禁止「无用的数字/统计装饰」，但用户画像里家长想看「有没有坚持」。见 §6 Q4 |

### C. `src/srs.rs`

| # | 缺口 | 签名 | 级别 | 说明 |
|---|---|---|---|---|
| C1 | 日期行文案 | `pub fn date_line() -> String`（形如 `12月7日 · 周一`） | 必需 | 首页 topbar 要显示日期；现在只有 `today_key()`（`2026-12-07`） |
| C2 | 三档按钮上的间隔提示 | `pub fn next_wait_hint(prev: Option<&WordState>, r: Rating, now: f64) -> String` | 待定 | 「记住了 · 1 天后」这类小字能帮孩子建立预期，但 spec 的按钮文案只有三个词。见 §6 Q6 |

### D. `src/session.rs`（**新增**，把队列逻辑从 `app.rs` 搬出来）

| # | 缺口 | 签名 | 级别 | 说明 |
|---|---|---|---|---|
| D1 | 队列项要带「是不是复习」 | `pub struct QueueItem { pub word: Word, pub kind: ItemKind }`；`pub enum ItemKind { New, Review, Wrong }` | 必需 | 现在靠「`store` 里查得到 state 就算复习」在渲染时现推；错题重背也需要第三种 badge |
| D2 | 会话对象 | `pub struct Session { pub items: Vec<QueueItem>, pub pos: usize, pub mode: Mode }`；`pub enum Mode { Daily, Extra, Wrong, Single }` | 必需 | 配合 §2.1 的顶层 `session` |
| D3 | 建今日队列 | `pub fn build_daily(store: &mut Store, deck: &str, words: &[Word], now: f64, today: &str) -> Session` | 必需（搬迁） | 就是现在的 `build_queue`，改成返回 `Session` 并标 `ItemKind` |
| D4 | 今日计划（首页数字） | `pub struct DayPlan { pub new_done: u32, pub goal: u32, pub new_left: u32, pub due: usize, pub total_left: usize, pub eta_min: u32 }` + `pub fn day_plan(store: &Store, deck: &str, now: f64, today: &str) -> DayPlan` | 必需 | 首页要「还剩 8 个 · 大约 4 分钟」。`eta_min` 按每词 30s 估（可调常量） |
| D5 | 加一组 | `pub fn build_extra(store: &mut Store, deck: &str, words: &[Word], n: usize) -> Session` | 必需 | D9 决策：到量后弹「今日完成」但**允许再加一组，不硬锁** |
| D6 | 错题重背队列 | `pub fn build_wrong(store: &Store, deck: &str, words: &[Word]) -> Session`；单条 `pub fn build_single(store: &Store, deck: &str, words: &[Word], key: &str) -> Session` | 必需 | spec：「可一键重背」。空队列时返回空 `Session`，由 UI 提示 |
| D7 | 自评落库 | `pub fn apply_rating(store: &mut Store, deck: &str, key: &str, r: Rating, now: f64, today: &str) -> Rated`；`pub struct Rated { pub was_new: bool, pub left_wrong: bool }` | 必需（搬迁） | 现在 `rate` 闭包 30 行混在 `app.rs`；搬进来后 UI 只管「下一张」 |
| D8 | 下一张 | `impl Session { pub fn advance(&mut self) -> bool /* 是否还有 */; pub fn current(&self) -> Option<&QueueItem>; pub fn is_done(&self) -> bool }` | 必需 | — |

### E. `src/audio.rs`（**新增**）

| # | 缺口 | 签名 | 级别 | 说明 |
|---|---|---|---|---|
| E1 | 发音兜底 | `pub fn speak(word: &str, enabled: bool)` | 必需 | 现在只有有道 `dictvoice`；D5 决策要求失败时退回 Web Speech。`enabled=false` 直接 return（配合 B9） |
| E2 | web-sys 特性缺口 | `Cargo.toml` 的 `web-sys` features 要加：`SpeechSynthesis`, `SpeechSynthesisUtterance`, `Blob`, `Url`, `HtmlInputElement`, `File`, `FileList`, `FileReader` | 必需 | 导入备份要读文件；Blob/Url 导出备份（现在是用 `js_sys::eval` 拼字符串，建议换成类型安全写法） |

### F. `src/app.rs` 里的实现缺口（不改数据，只列）

- `FlashCard` 现在**条件渲染**背面（`revealed.then(|| ...)`），做不了 3D 翻面（背面元素翻面瞬间才创建）。必须改成正反两面常驻。
- `rate` 换下一张时没有防连点，快速连点会跳过词。
- 键盘快捷键（空格翻面、1/2/3 自评）设计稿里有，Leptos 侧用 `window_event_listener(ev::keydown, ...)` 补。

---

## 4. 交互实现方案（Leptos + 纯 CSS，零 JS 动画库）

### 4.1 卡片翻面

**结构**：正反两面都是常驻 DOM，靠 `rotateY` 翻。

```rust
#[component]
fn FlashCard(word: Word, revealed: RwSignal<bool>, on_speak: Callback<()>) -> impl IntoView {
    let speaker = word.w.clone();
    view! {
        <div class="card-stage">
            <div class="deck-edge"></div>
            <div class="deck-edge b2"></div>
            <article class="card" class:is-flipped=move || revealed.get()
                     role="button" tabindex="0" aria-pressed=move || revealed.get().to_string()
                     on:click=move |_| revealed.update(|v| *v = !*v)
                     on:keydown=move |e| {
                         if e.key() == "Enter" || e.key() == " " { e.prevent_default(); revealed.update(|v| *v = !*v); }
                     }>
                <div class="face front">
                    <h1 class="word">{word.w.clone()}</h1>
                    <div class="pron">
                        <span class="ipa">{word.p.clone()}</span>
                        <button class="say" on:click=move |ev| {
                            ev.stop_propagation();          // 不要顺带翻面
                            on_speak.run(());
                        }>"读"</button>
                    </div>
                    <div class="flip-hint">"轻点卡片翻面"</div>
                </div>
                <div class="face back">
                    // 词性 / 释义 / 例句；长内容在 face 内 overflow-y:auto
                </div>
            </article>
        </div>
    }
}
```

**CSS**（参数取自 `_archive/master.html` 作参考，最终随选定视觉方向调整）：

```css
/** CSS 参数取自 _archive/master.html 作参考，最终随选定视觉方向调整 */
.card-stage{ perspective:1500px; perspective-origin:50% 42%; }
.card{ transform-style:preserve-3d; transition:transform .62s cubic-bezier(.52,.04,.24,1); }
.card.is-flipped{ transform:rotateY(180deg); }
.face{ position:absolute; inset:0; backface-visibility:hidden; -webkit-backface-visibility:hidden; overflow-y:auto; }
.face.back{ transform:rotateY(180deg); }
```

**要点**
1. `on_speak` 按钮必须 `stop_propagation`，否则点发音会顺带翻面（现在 `speak` 按钮在卡片外，没这个问题；挪进卡片后会出现）。
2. `revealed` 的重置：**不要用 `Effect` 监听 `pos`**，直接让卡片子树随 `pos` 重建——`StudyScreen` 里 `{move || session.get().and_then(|s| s.current().cloned()).map(|it| view!{ <FlashCard .../> })}`，`pos` 变了整个 `FlashCard` 节点被替换，新节点的 `revealed` 是新的 `false`，CSS 入场动画自动重播。
3. `prefers-reduced-motion: reduce` 时把 `transition:transform` 换成 `opacity` 交叉淡入，不做 3D。
4. 背面例句可能有 4 条（`about` 就是），背面 `.face` 要能内部滚动，`touch-action: pan-y`；翻面后滚动位置自然从顶部开始（新节点）。
5. 换卡不要复用「翻回」动画：自评后直接换节点（见第 2 点），避免翻回过程中背面残留上一张的内容。

### 4.2 三档自评的手感

**布局**：自评条**始终占位**（高度固定 54px），未翻面时 `opacity:0; pointer-events:none`，翻面后延迟 120ms 淡入上移。这样翻面不会引起底部跳动，拇指位置不变。

```css
.ratings{ height:54px; display:grid; grid-template-columns:repeat(3,1fr);
          opacity:0; transform:translateY(7px); pointer-events:none;
          transition:opacity .34s ease .12s, transform .34s cubic-bezier(.2,.7,.3,1) .12s; }
.ratings.on{ opacity:1; transform:none; pointer-events:auto; }
.rate{ touch-action:manipulation; user-select:none; -webkit-tap-highlight-color:transparent;
       transition:background .16s, color .16s; }
.rate:active, .rate.is-pressed{ background:var(--ink); color:var(--sheet); }
```

**Leptos 侧三件事**：

```rust
let pressed = RwSignal::new(None::<Rating>);
let flipped_at = RwSignal::new(0.0f64);

// 翻面时记时间戳
let flip = move || { flipped_at.set(js_sys::Date::now()); revealed.update(|v| *v = !*v); };

let rate = move |r: Rating| {
    if pressed.get_untracked().is_some() { return; }                 // 1. 防连点
    if js_sys::Date::now() - flipped_at.get_untracked() < 250.0 { return; } // 2. 吞掉翻面后的误触
    pressed.set(Some(r));                                           // 3. 按下反馈 120ms
    let now = srs::now_secs();
    // 落库 + 下一张（session.rs 的 apply_rating / Session::advance）
    spawn_local(async move { /* 120ms 后 */ pressed.set(None); });
};
```

**要点**
1. 三个按钮**等宽等高**、整条贴底（tabbar 之上），符合「主要操作在屏幕下半部」；文字 `letter-spacing:.14em`。
2. 不用颜色区分三档（设计方向只有一个强调色）：三档靠**位置 + 文字**，按下时统一反白。位置固定 → 肌肉记忆。
3. 120ms 的按下反馈用 CSS `.is-pressed`（信号驱动 class），不用 `setTimeout` 动画库；`spawn_local` 里 `gloo_timers::future::TimeoutFuture::new(120).await` 即可（要加 `gloo-timers` 依赖），或直接让「换卡」在 120ms 后发生，反馈时间由 CSS transition 承担。
4. 「忘了」的词进错题本（`Profile::add_wrong` 已有），并按 D7 的 `Rated` 返回值决定要不要给一句轻提示（建议不给，保持安静）。

### 4.3 底部 tab 切换

**做法**：无路由，`screen` 信号 + `match` 分支 + 挂载淡入。

```rust
{move || match screen.get() {
    Screen::Home     => view!{ <HomeScreen/> }.into_any(),
    Screen::Study    => view!{ <StudyScreen/> }.into_any(),
    Screen::Wrong    => view!{ <WrongScreen/> }.into_any(),
    Screen::Settings => view!{ <SettingsScreen/> }.into_any(),
}}
```

```css
@keyframes screen-in{ from{ opacity:0; } to{ opacity:1; } }
.screen{ animation:screen-in .2s ease both; }
.tab{ position:relative; color:var(--ink-3); transition:color .18s; }
.tab i{ position:absolute; top:-1px; left:50%; width:16px; height:2px; transform:translateX(-50%);
        background:transparent; transition:background .22s; }
.tab.is-active{ color:var(--ink); }
.tab.is-active i{ background:var(--ink); }
```

**要点**
1. 只挂载当前屏（不四屏常驻）：WASM 体积和首屏 DOM 都更小；淡入用 CSS `@keyframes` 挂在 `.screen` 上，节点新建即播，不需要 `transitionend`。
2. 点「背诵」tab 的语义：**有 `session` 就 `go(Study)`（保留位置），没有才 `start_daily`**；队列为空则 `toast("今天的量已经做完了")` 并留在原屏。
3. 切走再切回 `Study`，卡片位置和翻面状态保持（`session` 在顶层，见 §2.1）。
4. 选中指示不要用背景色块或 emoji 图标（spec 禁止 emoji 当图标）；用一条线或字重变化，具体随视觉方向定。
5. 底部安全区：`.tabbar{ padding-bottom: env(safe-area-inset-bottom); }`；iPhone 上 `100dvh` + `viewport-fit=cover`（`index.html` 已有）。

---

## 5. 落地顺序（每步都能 `trunk build --release` 通过）

1. **引擎层**：`models.rs` A1–A3、`storage.rs` B1/B3/B5/B6/B7/B9、`session.rs` D1–D8、`audio.rs` E1、`Cargo.toml` E2。此时 `app.rs` 仍能编译（只把 `build_queue`/`rate` 换成调用 `session.rs`）。
2. **外壳**：`App` 收敛为 context + `Screen` 分支 + `TabBar` + `Toast`；`app.rs` 从 ~600 行降到 ~150 行。
3. **四屏组件**：`components/{home,study,wrong,settings}.rs`。视觉方向定稿后，把 token 与版式写进 `style/main.css`（§4 的交互机制不变，只换数值与配色）。
4. **交互打磨**：翻面、自评手感、键盘快捷键、`prefers-reduced-motion`。
5. **验收**：390×844 第一屏不溢出；正文 ≥14px、标签 ≥12px、对比度 ≥4.5:1；不用紫渐变 / emoji 图标 / 圆角卡片 + 左侧彩边。

---

## 6. 我不确定的地方（需要人确认）

1. **「设置」入口放哪？** 三版初稿的 tabbar 都只有「今日 / 背诵 / 错题」三项，而 spec 要求有设置屏。我的方案是：tabbar 保持三项，设置从首页右上角一个文字入口进。**要不要改成四项 tab？**（家长找设置更直观，但 tabbar 会变挤。）
2. **A-Z 分组进度怎么算「已背」？** 我按「该字母下 `states` 里有记录的词数 / `Group.count`」。备选是「盒子 ≥1 才算已背」（把「忘了」的词排除）。**哪个口径？** 另外 `DeckProgress::cursor` 现在是死字段，要不要真的按字母顺序推进新词（现在是全库顺序取前 N 个未学的，等于隐式按 A→Z）？
3. **错题本是跨词库还是分词库？** `Profile::wrong` 现在是跨词库的 key 列表，UI 只能按当前词库过滤显示。**要不要显示「单词 8 · 词组 2」两个数，还是只显示当前词库？**
4. **要不要「连续坚持天数」？** 家长视角想看「有没有坚持」，但 spec 硬约束禁止无用的统计装饰。**加还是不加？** 加的话放首页还是设置页？
5. **今日目标到量后的行为？** D9 说「弹今日完成，允许再加一组」。**「加一组」是加 5 个还是加到目标数？** 我在 D5 里留了 `n` 参数，默认按 10。
6. **三档按钮上要不要显示下次间隔？**（`记住了 · 1 天后` / `忘了 · 10 分钟后`）设计稿上只有三个词。**加了会不会违反「别啰嗦」？**
7. **新词排序**：现在是词库顺序（A→Z）。**要不要把 `star: true`（常考词）优先？** 需求没提，但数据里有这个字段。
8. **「待复习」口径**：现在只算 `due <= now` 的词，答「忘了」的词 10 分钟后才回到队列。**首页「待复习 6」要不要包含这些 10 分钟内会到期的？**（否则会出现「刚背完忘了 3 个，首页待复习仍是 0」的困惑。）
9. **导入备份的交互**：导入是**覆盖**当前存档（两个档案都换）还是只合并缺失档案？覆盖的话要不要二次确认？
