# Coopanion 桌宠全量拆解（供 Polaris 重做桌宠参考）

> 目的：用户指出“不是单独这个走路，是所有的功能”“看看之前伙伴程序咋搞的，全部扒一遍”。
> 本文只做**行为与实现机制的研究**，作为 Polaris 自研重做的依据；不把 Coopanion 的
> AGPL 代码或其大肥鱼贴图（后者不在 AGPL 内）复制进 MIT 的 Polaris。
>
> 参考源码：GitHub `Pal-AI-Lab/Coopanion` → `packages/cortico-world-desktop-pet/`
> （独立时期旧仓库 `Pal-AI-Lab/cortico-world-desktop-pet` 曾是 MIT，并入 Coopanion 后为
> AGPL-3.0；`web/whale/` 贴图由 ChatGPT 按大肥鱼参考图生成后拆件，按 THIRD_PARTY_NOTICES
> 不随 AGPL 授权）。

## 1. 一句话结论

之前的桌宠不是“一套好看的逐帧动画”，而是**Live2D 式分层角色 + 程序化身体物理 + 实时表情 +
完整交互和气泡系统**。走路好看只是结果之一：

- 大肥鱼由 **26 个分件**（头发、脸、裙、手臂、两条整腿、尾巴、鳍、头饰等）和 **12 个 pivot**
  组成，8 套配色 × 3 套服装；
- `kit/rig.js` 用 WebGL 把每个分件铺成网格，经旋转/弯曲变形器链做实时变形；
- 双脚是**独立的腿贴图**，由 `body.js` 用相位差 π 的 sin/cos 目标点驱动，再由
  `whale/figure.js` 把“髋→脚”向量转成腿的旋转 + 抬脚，所以两条腿都真正交替迈步；
- 头发、裙摆、尾巴、鳍、呆毛、头、手臂、眼睛高光都有**弹簧**，跟随转向、拖拽、跳跃和表情；
- 脸不是换一整张图，而是**实时重绘**：眼睑/虹膜/高光/睫毛/眉毛/嘴型/腮红/眼泪分开画，
  支持 19 个表情；
- 身体状态机有 18 个动作，外加触摸、拎起、甩出、落地、眩晕、踩地、灰尘/爱心/音符/睡眠 Z 等
  粒子，以及窗口底边/任务栏/多显示器/点击穿透/悬停按钮/右键菜单/大小滑杆/形象轮盘等；
- 和对话的联动是分层的：**listen/thinking/talkK** 驱动脸和声音，`pet_say`/`pet_ask` 驱动气泡队列，
  运行阶段和工具调用驱动“在思考 / 在看 xxx / 在写 xxx”的状态气泡；不是只切几个动作。

而 Polaris 目前只做到“10 组 AI 生成的 8 帧图集 + 自研 Canvas 2D 播放器 + 点击/拖动 + 简单对话
状态切换”。这不是同一个量级的产品，单靠修某一套走路帧不会让整体观感达到上一版。

## 2. 源码分层（全部读了什么）

| 层 | 文件（Coopanion 路径省略前缀） | 行数/规模 | 负责什么 |
|---|---|---:|---|
| 身体状态机/物理 | `web/kit/body.js` | 1163 行 | 站/走/跑/跳/看/转/点头/摇头/坐下/睡/眩晕/挥手/鞠躬/发抖/拍翅/跳舞；随机决策；脚步目标；拖拽抛出；触摸粒子；舞台边界 |
| 分件变形渲染器 | `web/kit/rig.js` | ~300 行 | 每分件一个带 UV 的规则网格；`rot`（旋转/缩放/平移）与 `warp`（按 rect 的位移场）变形器树；WebGL1/WebGL2，预乘 alpha，multiply 乘色，丢上下文恢复 |
| 大肥鱼分件模型 | `web/whale/figure.js`、`whale/model.json`、`whale/figure.json` | 911 行 / 26 分件 / 12 pivot | 26 个贴图分件、8 配色、3 服装；live 脸绘制；13 组弹簧；腿的 hinge、发/裙/尾/鳍/呆毛弯曲；18 动作 + 19 表情的词汇表 |
| 形象宿主/沙箱 | `web/body-host.js`、`web/figure-frame.js` | ~18KB / ~9KB | iframe postMessage 协议，身份包只能通过契约收 `set/talk/do/walk/pointer` 等；`listening`/`thinking`/`status`/`hold` 状态交给脸和身体 |
| 桌宠页面/总控 | `web/pet-app.js` | 3060 行 | World WebSocket 连接；台词/提问/确认/打字框队列；逐字气泡；用户话语与聆听气泡；活动状态气泡；悬停按钮/右键菜单/形象轮盘/大小/透明度滑杆；背影柔光；OBS 截帧；`pet_see_self` 截图；指针命中；帧率/动态档 |
| 桌面窗口层 | `host/*.cjs` | Electron 主进程 | 透明、无边框、置顶的全显示器工作区覆盖窗；任务栏自动隐藏/移动；Dock/自动隐藏；Windows 全屏淡出；`setContentProtection`；输入形状（仅身体/气泡/控件可点）；鼠标租约；OBS/肖像截图 |
| World/工具/事件 | `src/tools.ts`、`src/script.ts`、`src/world.ts`、`src/status.ts` 等 | TypeScript | 给 AI 的工具：`pet_say/ask/move_to/act/set/quiet/see_self/alarm_*`；传入 `[touch]` `[voice]` `[typed]` `[answer]` 等事件；词表、形象包、动作计划、工具状态类别 |

## 3. 它家桌宠的完整功能清单

### 3.1 角色表现（“像活的”来源）

- **26 个分件**：`hair_back`、`tail`、`hair_back_curl`、`arm_far`、`leg_back`、`skirt_shadow`、
  `leg_front`、`torso_up`、`hair_front_right`、`arm_far_end_front`、`skirt`、`skirt_sit`、
  `hair_front_left`、`waist_bow_front`、`waist_bow_sit_front`、`arm_near`、`fin_far`、
  `sidelocks`、`face`、`eye_creases`、`brows`、`headdress`、`fin_near`、`bow`、`bangs`、`ahoge`。
  每件有自己的 z 序、parent 变形器、网格密度和（可选）乘色/透明度。
- **12 个 pivot**：body / waist / neck / armNear / armFar / legBack / legFront / tail /
  finNear / finFar / ahoge / head。
- **弹簧**（`figure.js:498-502`）：hair、hairY、bangs、skirt、skirtY、tail、fins、ahoge、
  head、armN、armF、眼睛高光 x/y。走路/转向/被拎起时，发梢、裙摆、尾巴、鳍、呆毛都会滞后、
  回弹；停下后靠阻尼慢慢收住。
- **Live 脸**：两层眼（近/远）、lens/ball/iris/lash/高光、眉毛可弯曲、腮红透明度、
  嘴型贴图 + 线画嘴、眼泪流下、思考圈/惊讶感叹号/问号/怒气/汗滴、爱心的粒子；
  眯眼、闭眼、眨眼、瞳孔跟随 `look` 移动。表情由身体 kit 的 face 定义来（19 个：
  neutral、happy、wink、love、shy、surprised、angry、sad、sleepy、thinking、smug、pout、
  worried、determined、flustered、scared、excited、cry、confused）。
- **18 个动作词**：stand、jump、hop、look、turn、nod、shake、spin、sit、sleep、dizzy、walk、
  run、wave、bow、shiver、flap、dance。另有 `neutral + 18 动作 + 18 表情 = 37` 个词的 manifest
  词汇表（供 AI 调用）。
- **3 套服装 × 8 套配色**（大肥鱼）：maid / cape / crew，deepseek / harness / chatgpt / claude /
  gemini / qwen / kimi / minimax；每套配色一套贴图，切换是 live 换图，不是多套视频。
- **柔光描边/影子/粒子**：背景接近角色颜色时背后有柔光；地面有椭圆阴影；跳跃/跑步有灰尘，
  开心/love 有爱心，思考有圈，困了有 Z，跳舞有音符，摔倒有眼泪/眩晕；不同动态档降级规则。

### 3.2 行走/奔跑的真正做法（为什么两条腿都会迈）

`kit/body.js` 的走路（484-499 行，节选）：

```js
const run = m === 'run';
const vMax = run ? 250 : 78;
strideT = run ? 17 : 10;
liftT   = run ? 15 : 8;
bobT    = run ? 7  : 3;
rate    = run ? 4.4 : 2.1;
leanT   = run ? 11 : 4;
pet.phase += Math.PI * 2 * rate * dt * Math.max(.35, k);
```

每帧脚目标（695-708 行）：

```js
pet.low = pet.sitK * 29 + pet.bob * Math.abs(Math.sin(pet.phase));
const hx = HIPS[i][0];
const hy = HIPS[i][1] + pet.low;
const ph = pet.phase + i * Math.PI;
const sx = hx + pet.stride * Math.sin(ph);
const sy = FOOT_Y - pet.lift * Math.max(0, Math.cos(ph));
feet[i].x = lerp(feet[i].x, sx, ease(40, dt));
feet[i].y = lerp(feet[i].y, sy, ease(40, dt));
```

- 两脚正好相差 π，**一只向前时另一只在后**；抬脚由 `max(0, cos)` 只在摆动相抬；
- 低/中/高速度影响 stride/lift/bob/lean 的振幅和相位速度：起步有 250ms ramp，脚目标 40Hz 缓动，
  停下时相位回到 π 的整数倍，不会突然停在半空；
- 身体有 `bob*abs(sin(phase))` 的上下起伏、4° 前倾；转向用 `faceVis` 的 ease 15 过渡成翻面；
- `figure.js` 把 `[hip, foot]` 变成腿的 `legA`（腿角度）+ `lift`（抬起量），用 hinge warp
  只旋转髋以下部分，所以裙下摆不动；手臂再按对侧腿的角度反向摆动，头发/裙摆/尾巴/鳍受
  `velX`、`lean`、`swing` 弹簧驱动。

**关键点**：不是“画一组左右脚交替的图”，而是“一条整腿精灵 + 髋/脚目标 IK + 相位差”。
逐帧图里看不到的膝盖、脚踝约束，这里是明确算出来的，所以连续、左右对称、速度/抬脚/前倾
可以随移动速度平滑变化。

### 3.3 身体交互（`kit/body.js`）

- **碰一碰**：点按触发 `poke`；悬停/抚摸（缓慢移动）触发 `pet`（purr 音效）；按住拖动触发
  `grab`；松手为 `drop`；快速甩出是 `throw`，高冲量撞边会 `dizzy`/`crash`；
- 拖拽不是“移动窗口”：物理体按指针速度做单摆倾斜（`tiltT = pointer.vx*.035`，弹簧 90/5）、
  下落空气阻力、落地压缩/回弹、脚在空中/被拎起时有单独姿态；有拖拽时的 squeak 音；
- 被拎起时腿和手臂垂落、身体拉长，投掷时尾巴、头发摆动；
- 站/坐/睡/醒/跳/落地都有独立状态，落地有 squash、起跳有预备/压缩；“坐”一会儿可能入睡
  （60% 概率，`sit` 6–9s，`sleep` 有 Z 粒子、呼吸、眼皮下垂）；
- 有地面/可站立的窗口顶/屏幕底边（`opts.bounds` + 窗口几何），可沿真实桌面边缘走，
  被窗口遮挡/在窗口顶站立（Coopanion 的完整 stage/windows 机制），不是只在窗口内部平移；
- 触摸事件有 `part` 命中（耳朵/头等），同部位 2.5s 内合并计数后送给 bot；
- 自动行为有概率表（calm 例：walk 10 / run 0 / look 14 / jump 2 / sit 16 / expr 12 / wait 30；
  roam 正常：walk 28 / run 12 / look 14 / jump 8 / sit 16 / expr 12 / wait 10）；避免连续重复同一动作；
  但对话状态（listening/thinking）优先，会停下听、思考。

### 3.4 对话/语音/气泡/状态（`pet-app.js`）

- **台词气泡**：`pet_say` 可排队，逐字显示（20 字/秒 × 气泡速度），标点停顿，`【词】` 先做动作、
  `<词>` 打到该处做动作；点击气泡可跳到已打完/结束整句；hold 时间可配置；无声音/低动态时有降级；
- **提问气泡**：`pet_ask` 最多 3 个选项 + 自写一格；数字键 1–9 选择，关闭/被新问题替换也回事件；
- **用户话语回显气泡**：打字、识别完成的语音、对话页发来的消息显示为虚线气泡，排在一侧，
  等回答后 0.5s 才淡出，最多 3 条/6 行；识别中的部分用灰色显示；
- **聆听状态**：`pet.listening=true` → 脸变成 listening（歪头、眼睛睁大/高光变化），气泡里有
  识别中的字，语音输入开启时身体倾听、自动播报让位；
- **思考状态**：`pet.thinking=true` → 眼睛 look up、头上冒思考圈/点（除非状态气泡已显示）；
- **说话**：`talkK` 让嘴形随音节开合（说话逐字/环境声音），`talk()` 还会改变嘴型；
- **状态气泡**：接入 Core 的 run phase 和工具调用：思考 0.6s 后才显示「在想」三点；读文件
  「在看 · 文件名」、写文件「在写/在改/在补记 · 文件名」、删文件、存附件、看屏幕、鼠标/键盘、
  等待倒计时、闹钟等；同一气泡在对话出现时立即让位，对话结束后恢复；至少有 1.2s 停留；
  包含“只在文件名/数量变化时就原地更新，换类时轻弹”的细节。
- **语音/发声**：`speech.js` 把文字按语言转成音节/音素念出来（不是直接用 TTS 音频），
  `sound.js` 生成各种音效、按角色位置做立体声 pan；有语音输入（按住/切换）、麦克风、识别结果/
  失败，和气泡联动；
- **AI 工具和事件**：见 README 的表：`pet_say/ask/move_to/act/set/quiet/see_self/alarm_*`。
  事件包括 speech / typed / answer / touch / figure / holiday / alarm / settings / guide 等，
  且有去抖/合并/优先级。

### 3.5 桌面窗口/控件

- 透明无边框置顶覆盖窗盖住一块显示器工作区，Windows 上还覆盖任务栏 3 DIP；自动隐藏任务栏
  升降时地面跟着升降（每 15ms 读取任务栏位置；Explorer 重启每 0.5s 重新找）；
- 鼠标只在身体/气泡/控件可点，其他区域点击穿透（Windows 输入形状 + 鼠标租约）；
  按住“暂停穿透”键或输入框/菜单/滑杆时自动借回点击；
- 悬停身体旁出现按钮（打字、语音输入、走动、夜间模式、声音、隐藏、大小、透明度、装扮、
  电脑操作等，最多 6 个，两侧竖排）；右键菜单左侧运行控制；0.45s 悬停提示；
- 大小/透明度滑杆显示在头顶（跟身体移动、0.3s 展开收起、钉住规则）；形象轮盘收藏；
- 拖到另一块显示器就切换窗口；多显示器/自动隐藏/全屏淡出/隐藏截屏/OBS 透明叠加/
  `pet_see_self` 自拍；WebGL 不可用或页面重载时的回退与重连；页面每帧/闲置帧率控制；
- 窗口打开时从屏幕顶掉到底边；关菜单时才继续走；鼠标悬停时“停步看”；这些细节都是
  “像宠物”而不是“一个悬浮窗”的关键。

### 3.6 形象包和世界工具

- 形象包 manifest：`figure.json`、`api`、`vocab`、`axes`（配色/服装/配件）、`presets`、`sounds`、
  `can`、`moves`；形象代码放在沙箱 iframe，只通过 postMessage 契约交互；
- 宿主 `body-host.js` 负责探针/API 兼容、加载、错误显示、重连；换形象有 `swap-motion.js`
  的弹簧大小/淡入淡出；每个形象独立记大小；收藏与导入的包支持；
- `src/tools.ts` 把词表暴露给 AI；bot 用 `pet_act/pet_say` 指定动作、表情和说话，动作和表情
  能组合在对话里；`pet_set` 等能改外观/习惯；还有电脑操作（`cua`）和提醒（`alarm`）。

## 4. Polaris 现状对比（0.2.9 WIP）

| 能力 | Coopanion 桌宠 | Polaris 当前 | 差距/影响 |
|---|---|---|---|
| 角色结构 | 26 分件、12 pivot、8 配色×3 服装、网格变形器、13 组弹簧 | 10 张 GPT 8 帧图集，固定平面绘制 | 无局部活动、无回弹、头发/裙/尾/手不会随动作惯性摆动 |
| 行走 | 双腿完整精灵 + 相位差 π 的髋→脚目标 + 抬脚/起伏/前倾/重心，手臂反向摆 | 8 帧图集顺序播放（只一条腿有向前动作），窗口 0.30×高/s 平移 | 用户直接指出“右腿没有往前、走路怪、像原地走”；根本原因是图集本身不对且无 IK |
| 表情 | 19 种实时脸，眼/嘴/眉/泪/腮红/高光分件 | 每个图集固定表情 | 无法“听/想/说/喜/难过/疑惑” |
| 动作 | 18 个动作 + 跳跃/摔倒/落座等物理；触摸/拖拽/抛出/眩晕/摸头 | 点击 wave/cheer、拖动 drag、对话状态 6 种、走路 | 交互和状态机几乎为空 |
| 对话联动 | listen/thinking/talkK + 表情/动作词 + 状态气泡 + 台词/提问/用户气泡队列 | 发送/思考/回复/完成/失败切换 6 个固定图集；无嘴型、无表情、无状态气泡 | 用户说“动作要和对话联动”——目前只是浅层换图 |
| 气泡 | 逐字台词/提问/答案/确认/用户回显/聆听/状态，优先级和队列完整 | 单击时固定“嗯？”样气泡 2.8s | 不会说、不会问、不会显示“在干什么” |
| 语音 | 桌宠麦克风收音、按住/切换说话、识别结果回显、音节发声、音效 pan | 主窗口有语音输入和朗读，与桌宠动作基本无关 | 上一版“能说能听能冒泡”的体验全部缺失 |
| 交互控件 | 悬停按钮、右键菜单、大小/透明度滑杆、形象轮盘、收藏、拖动/抛出 | 一个隐藏按钮、单击/拖动 | 操作面极窄 |
| 桌面集成 | 全工作区覆盖、任务栏升降、多显示器、点击穿透/输入形状、柔光、OBS、自拍 | 112–320 方形置顶宠物窗，基础拖动 | 不像“桌面上的伙伴”，只像小窗口里的 GIF |
| 外观/装扮 | 8 配色 × 3 服装 + 导入形象包 + 收藏/独立大小 | 星/大肥鱼两个皮肤；10 张图集 | 形象丰富度差距大 |
| 工具/事件 | 37 词 AI 动作语言、say/ask/move/act/set/quiet/see_self/alarm、全事件流 | 对话状态单向事件 `pet_set_dialogue` | AI 不能主动指挥桌宠 |

### 4.1 我们做错的方向

1. 在用户说“每个关节都能活动”之后，最初做了自研 WebGL 网格蒙皮（`DafeiyuMeshRig`），
   但权重、脚踝、膝轴和头部比例都只对单张贴图做局部变形，视觉一直不自然，最终被用户否定。
2. 随后改为 AI 生成的 8 帧图集。图集本身可爱、清晰，但**用预先画好的帧替代程序化骨架**，
   回到“换图”本质：腿不对称、脚不会根据位移速度调整、身体没有惯性、没有表情层。
3. 我们只关注“走路帧”，没有同步把**表情、交互、气泡、语音、状态、控件、桌面行为**补齐，
   而上一版伙伴的好感来自整套系统，不是单一动作。
4. 当前 walk 图集经放大检查：一条腿始终伸直在前，另一条只做后抬/摆动，确实没有交替
   “左前→右前”的两个半步；用户指出“原地往前走”也与窗口平移速度和腿部动作幅度不匹配、
   以及图集本身没有两个完整步相有关（窗口位移本身不是从腿部动作推算的）。

## 5. 重做建议（Polaris 自研，按阶段；先不做单点补丁）

### Phase A — 角色基础（最优先，解决“假/僵/怪”）

1. **重画/生成可拆件的大肥鱼母图**：一张站立、正面 3/4 的大图；按 Coopanion 的分件思路
   自研拆成：后发、前发、刘海、头饰/蝴蝶结、脸、眼睛（左右）、眉毛、嘴、腮红、躯干/裙子、
   围裙、左右臂（上/下）、两条整腿（带袜/鞋）、尾巴、鳍、呆毛、裙坐姿版本等。
   每个被遮住的地方用补画方式填好（Coopanion 明确说“每个部件遮住的部分是同一母图修出来的”）；
   零件必须能独立旋转/弯曲，不依赖逐帧图集。
2. **自研分层渲染器**：Canvas 2D 或 WebGL；每个分件一个网格 + 旋转/局部 warp 变形器树；
   先实现 `rot`、`scale/translate`、按矩形衰减的 `warp`；支持 z 序、透明度、乘色阴影。
3. **角色物理**：头/发/刘海/裙/尾/鳍/呆毛/手臂/眼睛高光弹簧；根节点 bob/lean/squash/tilt；
   令每个动作都带惯性，而不是逐帧硬切。
4. **步态**：两条独立整腿 + 髋→脚目标（sin/cos 相位差 π，stride/lift/rate 随速度变化）；
   脚目标缓动；身体 bob/lean；手臂反向摆；左右转身用 faceVis 平滑翻面。
   先做到“两条腿都交替、脚步和位移匹配”，再谈跑步。

### Phase B — 表情与身体状态

- 实时脸绘制：眼睛开合、瞳孔/虹膜/高光、眉毛、嘴型、腮红、眼泪、思考圈/问号/感叹号；
  表情至少覆盖 neutral/happy/shy/surprised/sad/thinking/sleepy/confused/cry/love 等。
- 身体模式：stand/idle、walk、run、look、turn、nod、shake、jump、hop、sit、sleep、wave、bow、
  dance、drag/drop/throw/land/dizzy、poked/pet；动作词可被对话/事件调用。
- 拖拽和触摸：按住拖动、抛出、落地、眩晕、摸头 purr、戳一戳；点击命中部位（头/耳/手）；
  粒子（爱心、思考点、睡眠 Z、音符、灰尘、泪滴）和地面阴影。

### Phase C — 对话/语音/气泡

- 对话阶段驱动：listening 歪头注意，thinking 眼睛上移+思考圈，talking 嘴型逐字开合（TTS 节奏），
  done cheer，error 低落/坐下；**表情和动作也可以由 AI 通过词表调用**（`pet_say` 的 `【词】`/`<词>`）。
- 气泡：台词队列、逐字显示、提问选项、用户回显、聆听中间结果、确认卡片；优先级/去抖/关闭。
- 状态气泡：按运行阶段和工具调用显示「在想 / 在看 xxx / 在写 xxx / 在等待」等；思考 0.6s 延迟、
  至少 1.2s、对话优先。
- 语音：TTS 朗读与嘴型/说话动画同步；语音输入时 listening 状态；音效；用户说话回显。
- 让 `pet_set_dialogue` 只作为底层信号之一；实际表情/动作由更细的 `pet_say`/`pet_act`/状态事件组合。

### Phase D — 桌面体验与控制

- 悬停按钮/右键菜单：打字、语音、走动/安静、声音、隐藏、大小/透明度、装扮、收藏；
- 点击穿透：在非身体/非气泡/非控件区域让鼠标穿透（Tauri 端可做 transparent + hit test / window
  区域输入形状；先做简单版本：整窗不穿透 + 空白区域鼠标事件穿透）；
- 多显示器/任务栏/底边适配：Polaris 自己的桌宠窗口可做成覆盖当前显示器底部的透明窄条
  （或全工作区覆盖），行走沿底边、坐时腿在任务栏上；至少不局限在小方框；
- 形象/配色/收藏、大小/透明度持久化，动态档（减少动态、低帧率）；
- 可选：柔光描边、OBS/截图、自拍等后置。

### 需要用户确认的方向

如果用户更希望**直接使用 Coopanion 的开源桌宠实现**（含 AGPL 代码、其 ChatGPT 生成的大肥鱼
分件贴图），那是一条更快的路，但会把 Polaris 相应部分带入 AGPL/素材授权边界；当前文档和
后续实现按“只参考、Polaris 自研”的原则准备。相反，如果用户接受在该桌宠部分改用 AGPL 并
直接移植其 rig，可另行明确。

## 6. 本次实际改动

- 只新增这份拆解文档；未复制 Coopanion 代码/素材，未更改当前 0.2.9 WIP 运行时。
- 目前不能声称已修好走路/表情/全部功能；下一步应先用分层角色替换现在的 8 帧图集，再逐项
  补齐 Phase B–D。
