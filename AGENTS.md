# AGENTS.md · 给接手这个仓库的 agent

## 一句话

Rust/Leptos（WASM，CSR）+ Trunk 的纯静态背单词 App，词库 1785 词 + 346 词组，双档案，遗忘曲线排程，部署 GitHub Pages。

## 改代码前必须知道的三件事

1. **没有后端、没有路由、没有 SSR**。`leptos` 只开 `csr` 特性，`leptos_router` 被故意去掉了——四个屏靠 `Screen` 枚举 + 信号切换，别引入 router。
2. **词库是生成物，不要手改 `data/`**。改 `tools/build_decks.py`，重跑，再看 `docs/proofread-sample.md` 抽检。
3. **音标来自 CMU 词典**（`tools/ipa.py`），不是 OCR 那份。OCR 音标是 ASCII 转写（`/aekt/`），只用作兜底，`Word.ps == "ocr"` 的就是兜底条目。

## 数据流

```
data/index.json ──► DeckIndex ──► 取 deck.groups ──► 逐个 fetch group.file ──► Vec<Word>
                                                        │
浏览器 localStorage ◄── Store ──► Profile ──► DeckProgress ──► states: {"words:ability": {b,due,lapses,seen}}
```

- **键**：`Word::key(deck)` = `"{deck}:{word.lowercase()}"`，进度、错题本全用它
- **存档**：`Store` 是一个 JSON blob，key `sh-vocab.store.v1`，任何改动都会立刻落盘（见 `app.rs` 里的 `Effect`）
- **排程**：`srs::advance` 三档自评 → 盒子 0..6，间隔 `[0,1,2,4,7,15,30]` 天；忘了 10 分钟后重来

## 界面改哪里

`src/app.rs` 的 `App` 组件。所有状态都是信号，`view!` 按 `Screen` 分支。**换视觉只需要替换 `view!` 里的结构 + `style/main.css`，上面的信号和数据流不要动。**

样式全部在 `style/main.css`，没有 CSS 框架，没有 Tailwind。

界面在 2026-12-07 重写过：没有底部导航，五个屏（今天 / 背词 / 完成 / 错题本 / 设置）都从首页进。
视觉规则在仓库根目录的 `DESIGN.md`，结构和交互规则在 `docs/frontend.md`；`docs/_archive/` 里是旧界面的文档，已废弃。

本机没装 trunk 时用 `python tools/build_local.py --debug` 出 `dist/`（cargo + `tools/bin/wasm-bindgen.exe`）。

## 命令

```bash
cargo test                  # 排程/存档/错题单元测试，交差前必跑
trunk serve --open          # 本地开发
trunk build --release       # 出 dist/
python tools/build_decks.py # 重新生成词库
```

改界面之后，除了 `cargo test`，再跑一次浏览器验收（`../work/pw/prove-study.js`，53 项，截图落在 `screenshots/prove/`）。

Windows 上 trunk 需要绝对路径调用（PATH 里有空格目录时 bash 解析不到），且首次编译要把 `TMP`/`TEMP` 指到可写目录，否则 `link.exe` 报 LNK1104。

## 禁忌

- 不要把整本书的附录（不规则动词表、词形转换表等 11 张表）塞进词库——版权决策见 `docs/decisions-vocab-app.md` D3
- 不要引入图片助记（D6 已否决）
- 不要加登录/同步（D4 已否决）
- 不要用 localStorage 存词库本体（1785 条约 500KB，会顶到 5MB 上限）——词库走 fetch + Service Worker 缓存
