# 上海中考考纲词汇 · 背单词 App — 决策记录

> 每轮拷打（/grill 深挖）定一条就追加一条：结论 + 理由。未定的列在最后，等下一轮。
> 起始：2026-12-07

## 一、产品定位

**D1. 用户：我自己 + 孩子，两人共用一个 App，不设账号。**
理由：两个人都在这台电脑/这两台手机上用，账号体系带不来收益，只会带来服务器和找回密码的麻烦。
实现：档案（profile）切换，各自独立进度、错题、排程；不引入登录。

**D2. 分发：网页版（PWA）+ 安卓 APK，苹果走 Safari「添加到主屏幕」。**
理由：iOS 上架要 Mac + $99/年 + 审核周期，本机没有 Mac；PWA 在 iOS 能全屏、能离线，体验足够。
架构上留口子：前端是纯静态 WASM，将来要上架时用 Capacitor/Tauri 再包一次即可，不用重写。

**D3. 公开部署，但只放「单词 + 词性 + 中文释义 + 例句」，不动附录表。**
理由：词库整本来自《2024 上海市初中英语考纲词汇用法手册》，附录（不规则动词表、词形转换表等 11 张表）属于出版社编排成果，转载风险最高；核心词条属于考纲本身，属于灰色地带但风险低得多。
另外：词库文件独立成 JSON，随时可替换或替换成别的词表。

**D4. 不做跨设备同步，靠 JSON 备份/恢复。**
理由：纯静态站做同步必须借第三方（Gist token 存浏览器 = 泄露风险；自建后端 = 服务器年费 + 备份责任）。两个人的使用场景是「各自的手机各自背」，不需要同步。

**D5. 发音用有道在线发音，失败时退回浏览器 Web Speech。**
理由：0 体积，音质稳定。`dict.youdao.com/dictvoice` 是 `<audio src>` 直连，不需要 CORS，也不需要 key。离线或接口挂掉时用 Web Speech API 兜底。

**D6. 不做图片助记（不做百词斩的「一张图 + 一个词」）。**
理由：1785 张图的来源、授权、体积（几十 MB）和工期都会翻倍，先靠例句 + 读音把背诵闭环跑通。

## 二、内容与数据

**D7. 词库：考纲单词 1785 条（主库）+ 考纲词组 347 条（副库）。**
来源：`E:\dsh project\english\2024上海市初中英语考纲词汇用法手册_OCR提取.xlsx` 的 `考纲单词` / `考纲词组` 两个 sheet。
字段：单词、音标、词性、中文释义、例句(英)、例句(中)、页码、星标。

**D8. 按首字母 A-Z 分组（26 组），不用书里的「单元」。**
理由：书里只有 2 个单元（单词 / 词组），第二单元是词义辨析讲解，没有词表，当不了分组。
字母分布：A115 B114 C151 D91 E83 F110 G44 H80 I48 J19 K19 L68 M85 N45 O42 P143 Q10 R81 S205 T99 U27 V15 W83 Y6 Z2。

**D9. 默认每日 20 个新词 + 当天到期复习，可改。**
理由：1785 词约 90 天走完，配 20 新词时每天实际 40-60 个（含复习），初中生能承受。孩子档案到量后弹「今日完成」，但允许再加一组，不硬锁。

**D10. 数据清洗：自动清洗 + 抽样核对，App 内保留「报错」按钮兜底。**
要清的东西：音标统一成 `/.../` 且用 `ˈ` 标重音；全角标点统一；序号「1。」→ 数字；释义里的半角分号统一；多音词拆条。
核对方式：抽 30 条人工比对 PDF 原页。

## 三、技术

**D11. 前端：Leptos（Rust → WASM，CSR），纯静态，托管 GitHub Pages。**
理由：和「要写 Rust」一致；CSR 不需要后端；产物是静态文件，GitHub Pages 直接吃。
不用 SSR/hydration（那需要后端或 edge runtime，和「纯静态」冲突）。

**D12. 安卓 APK：Tauri v2，由 GitHub Actions 云端打包。**
理由：本机没有 JDK / Android SDK / NDK（约 10GB），本地打不了包；GitHub 的 runner 自带 Android SDK/NDK，推 tag 出 APK，从 Actions 下载。
代价：本地不能直接 adb 调试安卓包，靠 CI 日志 + 网页端调 UI。

**D13. 存储：浏览器 localStorage（小数据）+ IndexedDB（词库缓存）。**
理由：和 n1pass 一致，零依赖；1785 条词库约 2-3MB，塞 localStorage 会顶到 5MB 上限，词库必须放 IndexedDB 或走 Service Worker 缓存。

**D14. Rust 工具链已就绪**：rustc/cargo 1.100，node 24.19，git 2.56。缺：`wasm32-unknown-unknown` target（需 `rustup target add`）、`trunk` 或 `wasm-pack`（需装）。

## 四、协作

**D15. 前端 UI 交给 MiniMax Code 的 MiniMax-M4，headless 调用。**
落地方式（本机实测通过）：
- 包：`@minimax-ai/code@0.8.4`，装在 `work/mc`
- 启动：`node work/mc/node_modules/@minimax-ai/code/cli.js exec --model minimax/MiniMax-M4 ...`
- 必须设 `MINIMAX_DATA_DIR` 到工作区内，否则写 `~/.minimax` 被沙箱拒绝
- `mcode.exe` 的 npm 包装脚本处理不了带空格的路径，一律用 node 直调 cli.js
- 已用 MiniMax 账号登录（cn 区）

**D16. 交付节奏：先出网页原型（能背 A 组一部分词）→ 验收 UI → 再补全词库、排程、APK。**
理由：避免半个月后才发现方向错。

## 五、待定

- 仓库名（用户要求不能叫 `english`，太笼统）
- GitHub 建仓方式：用 alsbania 账号 API 建（需要 token），还是用户手动建好给 URL
- 艾宾浩斯排程的具体间隔（1/2/4/7/15 天 vs SM-2）
- UI 风格方向（三选一，走花叔 Design 流程出三版初稿）
- 词库 JSON 的最终 schema（字段名、是否压缩、是否需要分包按字母懒加载）

## 六、落地后补记（第二轮）

**D17. 安卓包用 Tauri v2 在 GitHub Actions 云端打包，产物用仓库密钥签名。**
理由：本机没有 JDK / Android SDK / NDK，本地打不了；云端 runner 自带 SDK，配 NDK 27 即可。
Tauri 默认产出 `unsigned` 包，手机装不上，所以流水线里 `zipalign` + `apksigner` 签一次。
密钥（PKCS12，10 年有效期）存在 Actions Secrets，不进仓库；换密钥或丢密钥都要先卸载旧包才能装新包。

**D18. CI 上不装第三方 Android 环境 action。**
`android-actions/setup-android@v3` 在 2025 之后的 runner 上会去找已废弃的 `tools` 包然后失败；
`ubuntu-latest` 自带 SDK，`sdkmanager` 用绝对路径调即可。

**D19. 音标在 CMU 词典转写之上又修了三处。**
- 重音落点按「合法音节首辅音簇」判断：`activity` 是 `/ækˈtɪvəti/`，不是 `/æˈktɪvəti/`
- 词尾 `-ty/-y` 的次重音降级：`ability` 是 `/əˈbɪləti/`，不是 `/əˈbɪləˌtiː/`
- AA 按后面跟不跟 r 分 ɒ / ɑː，BATH 词表单独换成 ɑː
1785 条全部有音标，来源分布：CMU 1777 + 人工修正 8，无兜底条目。

**D20. 首次打开第一张卡不是 "A.M."。**
含非字母字符的词在同字母组内排到后面，只在 Rust 侧排序，不改词库文件。
