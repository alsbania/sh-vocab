# 前端待定问题 · 拍板结果

回答 `docs/frontend-plan.md` §6 的 9 个问题。都是主代理（lead）定的，M4 按这里执行。

## 1. 「设置」入口：保持三项 tab，从首页右上角进

理由：孩子每天只走「今日 → 背诵 → 错题」这条线，设置是低频动作。四项 tab 会挤，而且把「设置」和「背单词」放在同一层级本身就不对。
实现：tabbar 三项（今日 / 背诵 / 错题）；首页顶栏右侧一个文字按钮「设置」；设置页里再返回。

## 2. A-Z 分组进度口径：盒子 ≥1 才算「已背」

- 「碰过」（盒子 0，只答过忘了）不算已背，否则孩子点两下「忘了」，进度条也会往前跑，是假进度。
- 分母用 `index.json` 里的 `Group.count`（不用等词库加载完）。
- **`DeckProgress.cursor` 是死字段，正式废弃**：新词按全库顺序取（等价于 A→Z），不需要额外游标。字段留着是为了不破坏旧存档，别再往里写。

## 3. 错题本：只显示当前词库，但顶部给两个数

显示「当前词库 8 个」，切换词库时数字跟着变。词组库和单词库的错题不混在一起展示——一个界面里混两种内容，孩子会懵。
实现：`Profile::wrong_in(deck)` / `wrong_count_in(deck)`，已提供。

## 4. 连续坚持天数：加，但只放设置页

首页不放。理由是 spec 硬约束禁止统计装饰，而「连续 12 天」这种数字放在首页会变成压力。
设置页一行小字：「已连续 12 天」。计算口径：从今天往回数，只要当天 `new_today > 0` 就算一天。

## 5. 「再加一组」：加 5 个

不是加到目标数（那等于当天翻倍）。5 个是「孩子还想背一点」的一步，不是「今天翻倍」。
实现：`session::build_extra(store, deck, words, 5)`。

## 6. 三档按钮上不加间隔提示

按钮上只有「记住了 / 模糊 / 忘了」三个词。理由：加了「1 天后」会让每次点击前多一次阅读，节奏被拖慢。

**唯一例外**：答「忘了」之后，在下一张卡顶部用一行极小的灰字提示「这个 10 分钟后再来」。因为「10 分钟后回来」是反直觉的，需要解释一次。其它两档不提示。

## 7. 新词不按 star 优先，就按词库顺序（A→Z）

理由：孩子对「背到哪儿了」有空间记忆，字母顺序稳定可预期。突然跳到常考词会破坏这个感觉。
`star` 字段留着不进界面（阶段二可以做「只背常考词」的筛选入口）。

## 8. 「待复习」口径：分成两个数

- 主数字 `due`：现在到期、点了就能背的
- 副文案 `soon`：10 分钟内会到期的（就是刚答错那批）

文案：有 soon 时首页显示「待复习 6 · 另有 3 个稍后再考」；没有就只显示主数字。
**不允许**把 soon 直接加进主数字——那会让「待复习」在刚背完时反而变大，孩子会莫名其妙。

## 9. 导入备份：整体覆盖 + 二次确认

导入 = 用备份文件替换整个 `Store`（两个档案都换）。导入前必须弹确认，写清「会覆盖当前两个档案的全部进度」。
实现：`Store::replace_from(txt)` 解析成功才替换；解析失败保留原存档并报错。

---

## 附：引擎侧已实现（M4 直接用，不要再改这些文件的数据结构）

| 文件 | 新增 |
|---|---|
| `src/models.rs` | `Word.g`（分组，`serde(skip)`）、`split_key`、`tag_group`、`index_by_key` |
| `src/storage.rs` | `DeckProgress::{due_count, next_due_at, group_touched}`、`Profile::{wrong_in, wrong_count_in, speak}`、`Store::{switch_profile, profile_ids, set_goal, speak_on, set_speak, roll_day_all, replace_from}` |
| `src/srs.rs` | `date_line()`、`next_wait_hint()` |
| `src/session.rs` | **新模块**：`Session` / `QueueItem` / `ItemKind` / `DayPlan` / `Rated`，`build_daily` / `build_extra` / `build_wrong` / `build_single` / `day_plan` / `apply_rating` / `word_by_key` |
| `src/audio.rs` | **新模块**：`speak(word, enabled)`，有道发音失败退回 Web Speech |

`load_deck` 每读完一个字母文件要调 `models::tag_group(&mut words, &group.key)`，否则 `Word.g` 是空的。
`app.rs` 里原来的 `build_queue` / `rate` 闭包请删掉，改用 `session` 里的函数。
