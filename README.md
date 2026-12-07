# sh-vocab · 上海中考考纲词汇

给上海初中生背中考英语考纲词汇的 App。**Rust + Leptos（WASM）**，纯静态，没有后端、没有数据库、没有账号。

- **网页版**（手机/电脑浏览器打开即用，iPhone 用 Safari「添加到主屏幕」当 App，装完离线可背）
- **安卓 APK**（GitHub Actions 云端打 Tauri 包，见 `.github/workflows/`）

词库来自《2024 上海市初中英语考纲词汇用法手册》的 OCR 提取：

| 词库 | 条数 | 说明 |
|---|---|---|
| 考纲单词 | 1785 | 按首字母 A-Z 分 25 个文件，按需加载 |
| 考纲词组 | 346 | 同上 |

进度只存在**你自己的浏览器**里（localStorage），两个档案（我 / 孩子）各自独立。

---

## 本地跑

需要 Rust（1.75+）和 [trunk](https://trunkrs.dev)：

```bash
rustup target add wasm32-unknown-unknown
cargo install trunk            # 或从 GitHub Releases 下预编译包
trunk serve                    # 打开 http://localhost:8080
```

第一次编译 leptos 要几分钟，之后增量很快。

> Windows 上如果报 `LNK1104: 无法打开文件 ...Temp\lnk{...}.tmp`，把 `TMP`/`TEMP` 指到一个普通可写目录再编：
> `export TMP="$(pwd)/../work/tmp" TEMP="$TMP"`

## 词库怎么生成

```bash
python tools/build_decks.py
```

读 `../2024上海市初中英语考纲词汇用法手册_OCR提取.xlsx`，清洗后写到 `data/`：

- `data/index.json` —— 词库清单和分组
- `data/words/A.json … Z.json` —— 每个首字母一个文件
- `data/phrases/A.json …` —— 词组
- `docs/proofread-sample.md` —— 30 条抽样核对清单

音标不是用 OCR 那份（OCR 把 IPA 转写成了 ASCII，`/aekt/` 这种，不能直接用），而是用 CMU 发音词典
（`tools/data/cmudict.dict.gz`）转成英式 DJ 音标：1785 条命中 1777，剩下 8 条退回 OCR 兜底。

## 目录

```
src/
  main.rs       入口
  app.rs        界面（信号 + 三个屏：首页/背诵/错题/设置）
  models.rs     词条、分组、词库索引
  srs.rs        遗忘曲线排程（7 个盒子）
  storage.rs    本地存档（多档案、进度、错题、导入导出）
data/           生成的词库（提交进仓库，部署时随站点一起发）
static/         PWA 图标、manifest、service worker
tools/          词库构建脚本 + IPA 转换 + CMU 词典
docs/           决策记录、设计 spec、抽样核对
```

## 部署

推到 `main` 分支，GitHub Actions 自动 `trunk build --release` 并发布到 GitHub Pages：
<https://alsbania.github.io/sh-vocab/>

第一次需要在仓库 Settings → Pages 里把 Source 设成 **GitHub Actions**。

## 数据与版权

词库内容是上海中考考纲词汇本身（公开发布的考试纲要），书里的例句和讲解属于原书编者。
本仓库只保留「单词 / 音标 / 词性 / 中文释义 / 例句」，不含原书附录表格。仅供个人与家庭学习使用。
