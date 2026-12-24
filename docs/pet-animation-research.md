# 大肥鱼桌宠动作素材调研（2026-12-22）

## 结论先行

没有找到一份**授权明确、可直接商用、MIT/CC0、且自带大肥鱼 24fps 自然走路**
的现成素材。当前"三帧 flipbook"是许可最干净的选择，但天然做不出自然
的头、手、腿协调动作，用户已明确反馈僵硬。下一步应在下面三条路线中选一条，
不应继续给三帧素材加 CSS 补丁。

## 候选对比

| 来源 | 内容 | 自然走路 | 许可与可用性 | 评价 |
| --- | --- | --- | --- | --- |
| [PC2005-cloud/dsh-pet](https://github.com/PC2005-cloud/dsh-pet) | 115 段透明 VP9 动画（640×360/1280×720 源文件），含东张西望、挥手、伸懒腰、踏步、宅舞、下蹲、踱步、开心跃动 | **没有正常步行**；只有侧身急躁跑、开心小跑、原地左转奔跑、螃蟹走路、原地踏步、踱步张望 | 代码 MIT；**大肥鱼形象/动画 CC BY-NC-SA 4.0**（非商用、署名、相同方式共享） | 动作库整体质量高，适合待机/手/头/全身小动作；不能充当自然步行 |
| [bauerelizabeth07139/dsh-pet-dafeiyu](https://github.com/bauerelizabeth07139/dsh-pet-dafeiyu) | 18 个整身姿态 + 3 个走路帧 `walk1 / walkpass / walk2`；3 帧循环 | 有声明为 walk 的三帧；但 `walk2` 前后腿跨度过大，观感像跑；头部完全静止 | 仓库声明 MIT；角色原型仍涉及大肥鱼 CC BY-NC-SA 4.0 署名 | 目前唯一授权较清楚的整身步行素材；三帧 flipbook 头部/全身僵硬，不能满足要求 |
| [zhouCode/dafeiyu-animation-kit](https://github.com/zhouCode/dafeiyu-animation-kit) | 31 段透明 WebP 图集，24fps，每段 124 帧；含 `walk_left`、`walk_right`、`idle_calm`、`wave`、`stretch`、`dance`、`jump`、`sit`、`think`、`shy` 等 | **有向左走、向右走两套完整 24fps 动画** | 代码 MIT；**美术授权状态未确认**，作者在 `ASSET-NOTICE.md` / `LICENSE-SCOPE.md` 明确写明图片不在 MIT 内、需自行确认授权 | 视觉与动作最匹配；如果用户接受"未明确授权、保留署名、不宣称为自有素材"的风险，可直接作为整套动画库 |
| [PekolandBBQ/Deepseek-Dafeiyu-Chibi-3D-Model](https://github.com/PekolandBBQ/Deepseek-Dafeiyu-Chibi-3D-Model) | 带骨架 Q 版 3D GLB（24.5MB）16 段动画，包含自然走路、收步、裙摆/鲸尾回弹；`previews/maid-walk.webp` 可预览 | **有自然 3D 走路** | 角色模型/GLB：**CC BY-NC-SA 4.0**（非商用、署名、相同方式共享）；场景代码 AGPL-3.0；上游动作采样自 dsh-pet | 动作最自然，但需引入 Three.js/WebGL、体积增大 24.5MB，且改为 3D 渲染，非当前 2D 皮肤架构 |
| [sxie19300-create/dafeiyu-pet](https://github.com/sxie19300-create/dafeiyu-pet) | WebGL2 体积宠物，26 帧图集，含待机/挥手/伸展/走跑等关键帧 | 有走/跑关键帧，但不是连续 24fps 步行序列 | 代码 MIT；**角色/动作素材 CC BY-NC-SA 4.0**（仓库 README 明确写） | 授权比未确认素材清楚，但仍是关键帧驱动，且整体架构是体积网格，不是可直接拆用的步行图集 |
| [hzbill2242301786-cloud/dafeiyu-live2d](https://github.com/hzbill2242301786-cloud/dafeiyu-live2d) | Live2D moc3 + 12 组 motion（idle、idleCute、cheer、crouch、headTilt、legKick、nod、shake、shy、sway、talk、blink） | **无 walk**；只有 legKick/crouch 等局部动作 | 未找到 LICENSE | 不适合步行；Live2D 运行时/授权也需核实 |
| [kiven72/DaFeiYu-ZhuoChong-Alpha](https://github.com/kiven72/DaFeiYu-ZhuoChong-Alpha) | 分层网格 + 头发/衣服弹簧，源自 Coopanion 离线版；含腿、手、头、躯干分层贴图 | 继承 Coopanion 的程序化步行（腿摆动/重心/前倾），理论上有自然步行 | 仓库自称 MIT，但上游 [Pal-AI-Lab/Coopanion](https://github.com/Pal-AI-Lab/Coopanion) 及 `cortico-world-desktop-pet` 为 **AGPL-3.0**；第三方声明与许可证冲突 | 不建议直接并入 MIT 风格的 Polaris；若要取经，只能像 Coopanion 一样参考算法后自行实现 |
| [Betterlol/dafeiyu-sprites](https://github.com/Betterlol/dafeiyu-sprites) | 多动作透明 PNG/图集/WebP（idle、run、attack、sing、dance 等） | 有 `run`，未见 walk；README 说明只有 idle/run 默认循环 | 仓库**无 LICENSE**，README 明确写授权待维护者确认 | 不可用 |
| [LorisYounger/VPet](https://github.com/LorisYounger/VPet) | Apache-2.0 的桌宠引擎；32 类×多种状态动画；可接不同角色 | 有成熟动画系统与步行/移动行为 | 代码 Apache-2.0；**动画文件版权归虚拟主播模拟器制作组，另有授权条款**，不是 Apache 素材 | 不适合直接复用动画；只能参考状态机/动画系统设计 |
| [HeaReah/dafeiyu-pet](https://github.com/HeaReah/dafeiyu-pet) | Q 版 18 段透明 WebM + 成年版 20 段 AI 生成透明 WebM | Q 版名为 `walk.webm` 的其实是上游 `螃蟹走路`；成年版只有 `march-in-place` / `crab-walk`，**没有正常步行** | 代码 MIT；Q 版素材来自 dsh-pet，非 MIT、禁止商用；成年版为发布者用 xAI Grok 生成的 GIF 转 WebM，角色仍按 CC BY-NC-SA 4.0 | 动作多但不是自然走路；成年版画风也变成人形 |
| [gityuanbao/big-fat-fish-live-room](https://github.com/gityuanbao/big-fat-fish-live-room) | `web/stage-media/gait-v2/`：左/右/上/下四方向 `start → loop → stop` 与 8 个转身视频，manifest 记录帧数/时长 | **有一整套方向步态（含起步、循环、停步、转身）** | 代码 MIT，但 README 明确“角色视频和音色不随代码 MIT 许可授予通用商标或素材权利”；未找到可复用的授权 | 步态结构完整，但角色视频授权不允许直接搬进 Polaris |
| [tang7799/dafeiyu-pet](https://github.com/tang7799/dafeiyu-pet) | 30+ 段透明 WebM（bow/bubble/cat/dance/drag/eat/idle/look/pat/sing/sleep/spin/stretch/sway/think/violin 等） | 来自 dsh-pet 的同类动作，**没有正常步行** | README 明确素材来自 dsh-pet，CC BY-NC-SA 4.0 非商用 | 与我们已有的 dsh-pet 动作重复，无新增走路 |
| [zuoyunlai/dsh-pet-plugin](https://github.com/zuoyunlai/dsh-pet-plugin) | 写实风角色包，每个角色带 walk/dance/hair 等 3–6 帧动作 | 有 walk 帧，但角色是写实风不同人物 | MIT 代码与各角色包许可分开 | 不是大肥鱼角色，不适合替换 |

## 参考实现（只有行为参考价值）

[Pal-AI-Lab/Coopanion](https://github.com/Pal-AI-Lab/Coopanion) 的
`packages/cortico-world-desktop-pet/web/kit/body.js` 是 **AGPL-3.0**，
只能参考、不能复制到 Polaris。其 `walk` 模式的关键点：

- 最大速度 `78` 舞台像素/秒；目标距离约 `160` 时起速，`dist * 3 + 14` 限速
- `ramp = min(1, modeT / 0.25)`，约 0.25 秒平滑加速；`lerp(speed, desired, ease(9, dt))`
- 步行相位以 `rate = 2.1`（约 2.1 步/秒）推进，`stride=10`、`lift=8`、`bob=3`、`lean=4°`
- 脚目标按 `phase` 正弦左右摆动并抬脚，身体重心 `bob * abs(sin(phase))`
- 转身不是瞬间镜像：`faceVis` 以 `ease(15, dt)` 过渡到目标朝向
- `run` 才用 `vMax=250`、`rate=4.4`、`lean=11°`；正常走路不使用奔跑参数

### Coopanion 的"大肥鱼"动作为什么自然、来自哪里

Coopanion 内置的 `大肥鱼`（`web/whale`，也就是"之前的程序"里那只）**不是**
从外部开源动作包下载的视频或三帧图，而是项目自带的一套 **Live2D 式分件模型**：

- `web/whale/model.json` + `web/rig/rig.js`：头、刘海、后发、呆毛、裙摆、
  尾巴、鲸鳍、两条手臂、前后腿等部件分别是一张贴图，逐帧经变形器/弹簧计算；
- `web/whale/figure.js` 与 `web/kit/body.js`：走路、跑、跳、张望、挥手、
  坐下、睡觉、跳舞等动作都是**代码实时算出来的**，没有 `walk.webm` 或步行图集；
- `web/whale/` 贴图由 ChatGPT 按参考图生成后拆件；角色原设「溟月」来自
  上善无形，DeepSeek 女仆二创来自 ZipZipPipe；
- 该包整体是 AGPL-3.0；`THIRD_PARTY_NOTICES.md` 明确说 `web/whale/` 贴图
  **不在 AGPL 内**，想在别处使用要自行确认原设与各标志的权利。

所以 Coopanion 走路好看的原因不是"拿到了一份神秘的开源走路视频"，而是它
有带独立腿/手/头/头发的分层模型与程序化步态；我们只换整张图/三帧图，
天然做不到同样的头部和全身协调。

## 对当前 Polaris 实现的评估

- 2026-12-22 已尝试：
  1. `dsh-pet` 的 `侧身急躁跑`：是跑姿，已删除；
  2. `bauerelizabeth` 的 `walk1/walkpass/walk2` 三帧：`walk2` 跨步过大像跑；且三帧循环头部完全不变、腿部只靠换图，整体僵硬；
  3. 用 `walk1` 下半身镜像派生 `walk_opposite` 去掉大跨步：并加 1.3×1.04 缩放匹配宽度，仍只是三帧 flipbook；用户实际看后反馈"全身不好看、僵硬，尤其是头部"。
  4. 用户选“自己搞”后做自研分层 rig：拆 body/head/leg_left/leg_right，头部绕颈独立转动、双腿绕髋旋转；用户反馈“走路很奇怪”，指出头脚有问题。随后撤掉独立头部旋转（头随躯干）和腿部旋转（只做小步幅平移+抬脚），用户仍反馈“还是有问题”，要求再搜全部动作。
  5. 随后改为 **自研 WebGL 网格关节角色**（`src/DafeiyuMeshRig.tsx`）：单张 `walkpass.png` 连续贴图 + 50×62 网格 + 13 根骨骼，CPU 线性混合蒙皮；UI 与真机验证通过，但用户仍觉得脚尖/膝盖/头部和走路观感不对，明确表示“不太喜欢”，并建议用 GPT 生成一些图片。
  6. 按用户建议用 AI 生图生成 9 张 4×2 网格的 8 帧动作图（走路、待机、挥手、欢呼、伸懒腰、跳舞、张望、坐下、拎起），抠绿后切成透明序列图集，由自研 Canvas 2D 播放器播放；走路换成完整逐帧动画。旧的 mesh rig、zhouCode kit、dsh-pet 视频与静态三视图均已从运行时移除。0.2.9 仍 WIP 不发布。
  7. 用户要求“那些动作要与对话联动”后：新增 Rust `pet_set_dialogue` 命令广播 `pet-dialogue-changed`，主窗口 `ChatPage` 和伙伴对话在发送、流式思考、流式正文、完成、失败、等待审批时分别发 listening / thinking / talking / done / error / waiting；PetApp 去掉随机待机动作，映射为 wave / look / talk / cheer / sit / look，完成或失败 2.6 秒后回 idle。为“说话”状态新增第 10 张 AI 生成的 `talk` 8 帧图集；点击桌宠仍触发 wave/cheer，拖动仍显示 drag。真机发送真实消息验证通过。
  8. 用户反复不满意 GPT/自造走路与动作（腿不交替、抽搐、大小不一致、观感怪），明确要求改用网上开源现成方案并写清来处。最终放弃 GPT 图集与自造骨架：直接接入 **vlln/whale-girl**（MIT，Sam Gao；角色 credit ZipZipPipe）的整套 15 张鲸鱼娘状态图，`src/DafeiyuVllnRig.tsx` 只按 manifest 的 frames/fps/playback 切帧；walk 为上游 3 帧 6fps pingpong 正常交替走路。`src/assets/dafeiyu-vlln/NOTICE.md` + 上游 LICENSE 记录来处；旧 `src/assets/dafeiyu-gpt/`、GptRig、分层腿全部删除。UI 回归通过，待真机确认。
  9. 用户仍觉得 vlln 简化 Q 版人物“不对味”，明确表示之前的伙伴程序更好，并同意只要开源、允许改代码就可以直接使用（接受 AGPL 要求）。最终接入 **Coopanion 的 cortico-world-desktop-pet 鲸鱼娘 rig**：原样拷贝 `web/kit/{rig.js,body.js}`、`web/whale/{figure.js,model.json,figure.json,tex/*,feat/*}` 到 `public/coopanion/`，保留上游 AGPL-3.0 与 THIRD_PARTY_NOTICES；新增 `src/DafeiyuWhaleRig.tsx` 适配 PetApp 的 mode（listening/wave、thinking、talk 定时张嘴、done flap+happy、error sad、drag 等），用相机跟随 viewBox 在虚拟宽舞台上持续行走；贴图二创角色 credit 上善无形 / ZipZipPipe，开源二创，保留原作者署名与许可。此前的 GPT 图集、自研网格/分层腿、vlln 状态图全部删除。UI 回归通过（engine=whale、SVG 分件渲染、走路帧变化、方向正确）。
  10. 用户进一步建议“用 GPT 按参考图生成并拆件搞”，以 Polaris 自己的生成素材替换现成贴图、减少版权依赖。已在 `artwork/dafeiyu-rig/` 生成并保存透明版 `master.png`（1024×1536 站立母图）与 `parts.png`（4×2 八件拆件表：完整头部、身体、近/远手臂、近/远腿、尾巴、鳍耳+呆毛），并写出 NOTICE。尚未拆成独立图层接入运行时；当前 0.2.9 WIP 仍使用 Coopanion rig 作为可工作的过渡，下一步是给拆件表切层、设 pivot、补遮挡区并用自研 rig/开源 rig 接入。
  11. 之后按用户“直接使用成熟搞好的”短暂切到 PC2005-cloud/dsh-pet：其走路只有正面朝前的「开心小跑」和侧身歪斜的「螃蟹走路」，用户明确反馈“走路得朝向不对”“宠物得正身走路不往左右斜着走”，并要求“看看之前宠物程序怎么搞的”。核对 Coopanion 源码：`kit/body.js` 的 walk 在脚下计算步幅/抬脚（stride 10px、lift 8px、bob 3px、步频 2.1Hz），`whale/figure.js` 以正面朝向绘制，双腿只在裙下绕髋 hinge 交替、手臂反摆，整身倾斜 `st.body.a = -sway*1.2` 仅约 ±1.2°；不是把整只角色侧过去。PC2005 的视频池没有等价的正身直立步态，因此最终回退恢复 Coopanion 鲸鱼娘成熟 rig（AGPL 代码 + 二创素材单独声明（开源二创，保留原作者署名与许可）），PC2005 素材与适配层移除。这就是“正身走路”的原版做法。
- 因此下一步不应再在三帧素材上叠加 CSS 技巧；三帧素材只能作为许可受限时的保底方案。

## 建议

1. **首选（若用户接受授权风险）**：采用 `zhouCode/dafeiyu-animation-kit` 的
   `walk_left`/`walk_right` + `idle`/`wave`/`stretch`/`dance` 等整身 24fps
   图集，并保留原仓库署名与 `ASSET-NOTICE.md`；不要宣称为 MIT/自有素材。
2. **授权明确但非商用**：采用 `PekolandBBQ` 3D 模型（CC BY-NC-SA 4.0，
   需 Three.js 和 24.5MB GLB），或 `sxie19300-create` 的 CC BY-NC-SA 2D
   关键帧（仍是关键帧，不推荐）。
3. **坚持 MIT/代码许可干净**：保留现有 `dsh-pet` 非走路动作，正常走路改为
   自研程序化骨骼（参照 Coopanion 思路但重新实现），或接受三帧步行的局限；
   这条路线工作量最大，但授权最可控。

## 许可提醒

`PC2005-cloud/dsh-pet` 的代码是 MIT，但大肥鱼角色/动画按
**CC BY-NC-SA 4.0** 使用；`src/assets/dshpet/NOTICE.md` 应按此修正，
README/验收文档不能把动画素材写成 MIT。

## 抓取与重力落地（0.2.9 WIP）

- 地面 = 当前显示器 `work_area()` 的底边（任务栏之上）；窗口创建/恢复、改大小都贴地，水平限制在工作区内。
- 抓取继续用原生 `startDragging()`；它立即返回，不能代表松手。新增 `pet_pointer_down`（Win32 `GetAsyncKeyState(VK_LBUTTON)`）轮询判断左键释放，松手后调用 `pet_start_fall`。
- 下落用物理像素重力（约 `5200 × scale` px/s²、8ms tick、按经过时间算轨迹），落地时水平 clamp 到工作区并把最终位置写入设置；前端 `mood`: `falling → landed`（挤压回弹约 360ms）`→ idle`。
- 拖动期间不触发 `pet_save_position`，避免下落启动时写库/钳制造成卡顿。
- 真机：用 Win32 把窗口抬到 CSS top=400 后触发下落，1400ms 内 rAF 记录 167 帧；窗口从 400 降到 795，350ms 内 26 个位置变化（约 60Hz），落地后 mood 进入 landed→idle。Rust 单测 4 passed。

### 按摔落高度分级疼痛 + Polaris 自制动作表情（0.2.9 WIP）

- 高度比 = fall_distance / 窗口高度：<0.30 soft、<0.85 medium、<1.55 hard、≥1.55 extreme；pet-landed 载荷带 height/ratio/speed/level/settleMs。
- 借用 Coopanion rig 的表情/动作做基础反应（惊讶；shiver+sad；sit+cry；dizzy），再叠加 Polaris 自己写的 FallFx：冲击圈、尘土、汗滴、黄星、蓝泪、红痛标、绕头眩晕星，以及自制表情贴纸（＞﹏＜ / T﹏T / ＠_＠）、摔疼气泡；CSS 变量 --fall-impact 控制挤压幅度，并随等级延长落地摇晃。
- 恢复期暂停走动，结束后回 idle；真机四档抬窗验证与 UI pet-fall-tiers 全通过，Rust 5 passed。

### 转圈疼晕联动 + 动作台词 + 减量美化（0.2.9 WIP）

- 拖动实现改为 Rust 后台线程：`pet_drag_start` 记录窗口外框与真实光标起点，线程每 8ms 用 `GetAsyncKeyState` 检查左键、`GetCursorPos` 读光标、`SetWindowPos` 按光标位移移动窗口（不同步等 Tauri 主循环，保持 WebView 与拖动线程都能工作）；`pet_drag_state` 返回 `{active,done,revolutions,signedDegrees,direction}`。
- 圈数由光标**移动方向**的累计转角计算（窗口跟随光标，所以相对窗口的位移恒定）：每步位移 ≥2.5px 才更新 heading，单次 heading 变化 >2.6rad 视为折返抖动不计；累计角度 /360° 即圈数，顺/逆时针以符号区分，来回摆动不会误计圈数。
- 拖动反馈：≥0.12 圈显示 Polaris 自制旋转星环（3 颗，≥1.4 圈 5 颗）/淡光环/轻摆；≥0.60 圈 rig 进入 dizzy；≥0.70 圈显示 ＠_＠ 贴纸；气泡按 0.18/0.70/1.40/2.25 圈切换「转…转圈圈啦～」→「晕了晕了…别转啦～」→「天旋地转…救命～」→「再转就要吐了…＠_＠」；开始拖动「哇啊——放我下来～」、下落「啊啊啊——！」。速度弧与更大星数已按用户“特效太多”反馈去掉。
- 落地合并规则 `landing_level_with_spin(ratio, spins)`：先按高度得 soft/medium/hard/extreme，spins≥0.25 提升到至少 medium；spins≥0.35 且原等级 hard 及以上 → extreme；spins≥0.75 → extreme；extreme 恢复 3400ms + `(spins/0.75 - 1) × 350ms`（最高 6500ms），spins 非有限值按 0、最多计 8 圈。`PetLanding` 增加 `spinRevolutions`。
- 落地反馈（减量版）：常规仅 1 个冲击圈；medium 3 尘土+1 汗滴+贴纸；hard 再加 3 星+2 泪+1 红痛标+贴纸；extreme 眩晕星环 3 / 5 / 7 颗（按 0/1.4/2.25 圈），旋转周期 2.4s 随圈数降到最低 1.2s；圈数 ≥1.4 使用「天旋地转…救命～」、≥2.25 使用「再转就要吐了…＠_＠」；圈数 ≥1.4 时落地贴纸改「＠﹏＠」；恢复时长随圈数增加。
- 状态动作 + 台词：走路「出去溜达一下～」、思考/等待「让我想想…」、聆听「我在听哦～」、说话「嗯嗯…」、完成「好耶！搞定啦～」、出错「呜…出错了…」；点击/拖动/转圈/下落/落地疼痛原有气泡保留。新增 i18n key ui_495–ui_506（zh-CN 共 500 条）。
- **正常观感统一美化（两个形象、所有状态常驻）**：Polaris 自制的 `.pet-beauty` 在两个形象背后常驻——淡雅柔光光环 `.pet-beauty-aura` + 仅 3 颗 `.pet-beauty-spark` 小星屑；大肥鱼 `.pet-whale-svg` 常驻 `saturate(1.14) contrast(1.035) brightness(1.04)` + 细白轮廓高光 + 淡蓝柔光；小极星 `.pet-art` 常驻 `saturate(1.08)` 等通透配色 + 暖色轮廓光。不改动上游 rig 的分件、贴图、模型；上游署名/许可与“标明改动”见 `THIRD_PARTY_NOTICES.md`。
- 验证：UI `pet-fall-tiers` 精确数量与新增 `pet-spin-beautify` 全过；真机 WebView2 用 SendInput 真实按住并绕 1.5 圈：窗口沿圆轨迹移动（930,795 → 866,709 等），拖动中 spinTier=2、rig=dizzy、气泡「晕了晕了…别转啦～」、SpinFx 1 个/3 颗星/「＠_＠」；松手落地 extreme/dizzy、5 颗眩晕星、3 尘/3 星/2 泪、「＠﹏＠」、「天旋地转…救命～」，screenY 回到地面 795。另真机四组带圈数落地（低摔+0.3 圈→medium/hurt 3 尘约1.61s；低摔+1.5→extreme 5 星约3.73s；低摔+2.4→extreme 7 星约4.17s；硬摔+0.4→extreme 3 星约3.39s）全部通过。`cargo test pet` 6 passed；`pnpm typecheck`、`pnpm i18n:check`、`pnpm ui:check` 全过。
