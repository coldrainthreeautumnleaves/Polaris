# Polaris Agent — 计划差距审计与网上调研

日期：2026-12-20  
范围：`04-版本开发路线` 的 v1.0 主线与前置底座、`03-开发执行版`；不提前开展 v2.0（MCP / Skill / 写作）。

说明：本次没有把“计划里写过”当作“已经实现”。表中“完成”必须能在当前仓库找到实现或验证；“部分”写明还差什么。无障碍对比度是 sRGB 粗算，不是完整 WCAG 审计。

> 本轮已跟进两个 P0：`0.1.6` 为 Tauri 设置了最小 CSP；向量召回按当前 `embedding_model` + 维度过滤，旧模型向量不再参与召回，并在向量索引面板标记“索引需要重建”。下表保留审计时的发现，便于复核。
> `0.1.7` 又补上审批 P0：工具调用现在必须持有能力注册表声明的对应权限；审批不再按固定工具名，而是按能力风险等级与工具影响面计算。L2 及以上每次调用都需批准，L0/L1 的只读与内部状态工具自动运行，写入/执行工具仍需批准；未知风险默认需批准。
> `0.1.8` 补上文件写入安全：`write_file` 覆盖前把旧内容写入 `file_backups` 并返回备份 id；设置 → 数据与审计 → 文件覆盖备份可一键撤销（新建文件则删除），仅当当前内容仍等于写入时内容才允许；之后被改过的文件会拒绝撤销。数据库 schema 到 5，旧库迁移前仍自动备份。
> `0.1.9` 补上终端实时取消：终端设置页可用“取消运行”停止当前 ConPTY 命令；聊天里已批准的 `run_terminal` 执行期间显示“停止”，按任务取消标志中止并杀进程树，任务标记为已取消；终端结果带 `cancelled` 字段。后台任务仍未实现。
> `0.1.10` 补上终端后台任务：终端设置页“后台运行”在 worker 线程执行，实时轮询内存任务列表（运行中 / 已完成 / 已取消 / 超时 / 失败、退出码、耗时、截尾 20,000 字输出），可取消并杀进程树；最长 10 分钟；任务只存活于当前应用会话。
> `0.1.11` 补上模型终端命令的路径白名单：`run_terminal` 的命令文本中，字面量工作区外盘符/UNC 绝对路径及 `..` 上级路径在待审批与批准执行前被阻断；`terminal.exec.config.allowedPaths` 可配置额外允许目录；后台任务可“清理已结束”。这是词法检查，不是强沙箱。
> `0.1.12` 做了无障碍一轮：视觉层中性小字/图标颜色提升到 AA（自动 Playwright 对比度审计在聊天 + 7 个设置标签均为 0 失败），焦点描边改实色 accent；移除 `body min-width: 960px` 后 640×410 CSS 视口（1280×820 窗口的 200% 缩放等价）在聊天与全部设置标签无横向溢出，弹窗在视口内。Narrator 冒烟、目标尺寸全量审计、i18n 仍待做。
> `0.1.13` 补上运行可观测性第一版：schema 6 的 `agent_runs` 记录每次模型运行的 trace id、模型、起止时间、状态、消息数、工具名、估算 token 与脱敏错误摘要；设置 → 数据与审计 → 运行诊断可查看并导出 `polaris/diagnostics-v1` JSON（不含消息正文、工具参数、API 密钥或审计明细）。真实 token billing 仍未接入；审计日志导出仍未做。
> `0.1.14` 补上审计日志导出：设置 → 数据与审计 → 最近审计 → “导出审计”按 id 升序写出全部 append-only 审计，格式 `polaris/audit-export-v1`；detail 字符串若命中疑似凭据检测器则替换为脱敏标记并报告条数；导出后再追加 `audit.export` 事件。真实计费 usage 仍未接入；i18n 未动。
> `0.1.15` 把前端用户文案外置：`src/App.tsx` 的 365 条字符串 / 模板 / JSX 文本改为 `t(key, params)`，`zhCN` 字典在 `src/i18n.ts`；新增 `pnpm i18n:check`（AST 检查 0 条硬编码中文文案，注释除外）。仅 zh-CN 字典；Rust 侧 agent prompt 与工具错误字符串仍未外置。
> `0.1.16` 补供应链可见性：`pnpm sbom:generate` 生成 CycloneDX 1.5 `docs/sbom.cdx.json`（524 Cargo + 8 npm 生产组件，全部有 license 元数据）；本地 RustSec 快照 cargo audit：0 vulnerabilities，4 条 allowed unmaintained warnings（chrono / zbus_names / zvariant / zvariant_derive，暂无修复升级）；npm 生产依赖 audit 0 已知漏洞；CI 新增 security job、i18n:check 与 SBOM artifact。
> `0.1.18` 终端页新增持久交互式终端：Rust 常驻 ConPTY 会话（PowerShell / pwsh / cmd），xterm.js 前端渲染/输入，支持原始字节输出流、resize、关闭/重启；与既有单条命令执行、后台任务、模型 run_terminal 审批共存。会话仅存活当前 App 运行，不跨重启。

## 一、结论

v1.0 的“记忆与知识库”主链已经跑通：长期记忆、知识库、FTS5 trigram、BLOB + 余弦向量、带来源引用、任务检查点、取消/暂停/重试、审批、审计、备份、NSIS、签名自动更新都有代码与验证记录。

但按 `03` / `04` 的完整 v1.0 验收，还有几类**真实缺口**需要补，优先级如下：

| 级别 | 缺口 | 影响 |
|---|---|---|
| P0（0.1.7 已修） | 权限策略没有真正由能力注册表的风险等级驱动；审批是硬编码工具名 | “改风险 / 改权限”看起来生效，实际不改变是否审批；与“同一份能力定义驱动 UI + 工具 + 权限 + 审计”的既定目标不符 |
| P0（0.1.6 已修） | 向量召回没有按当前 `embedding_model` 过滤，`embedding_status` 也不识别旧模型向量 | 换 embedding 模型后若未重建，旧向量仍可能参与召回，`已嵌入`数量还会误报；计划要求模型/维度变化必须重建并提示 |
| P0（0.1.6 已修） | CSP 为 `null` | Tauri 官方文档说明 CSP 只有设置后才会生效；计划要求收窄 CSP，当前 WebView 没有 CSP 防护 |
| P1（0.1.9 取消 / 0.1.10 后台任务已修） | 命令执行不能从 UI 即时取消；也没有后台任务 | 终端只支持超时；计划中的“取消、后台任务”不完整；两项均已补上；后台任务为当前会话内存态，不跨重启 |
| P1（0.1.8 已修） | `write_file` 直接覆盖，无备份、无撤销；不是回收站 / 隔离 | 计划要求危险操作可撤销、文件操作保留原路径与备份；目前只有审批，没有失败后的恢复手段 |
| P1 | 长期记忆的 `expires_at`、`superseded` 只有字段，没有写入入口、过期过滤和替代链 UI | v1.0 的“过期 / 被替代”仅停在 schema；`04` 的小版本池也列了冲突 / 过期 / 合并，可与下一项一起排期 |
| P1（0.1.15 前端已外置；Rust 侧仍缺） | i18n 未外置：`App.tsx` 曾约 338 行含硬编码中文，`agent.rs` 约 208 行 | 计划明确 v1.0 起 zh-CN 字符串外置；0.1.15 起 `App.tsx` 0 条硬编码中文文案（365 条在 `src/i18n.ts`），但只有 zh-CN 字典，`agent.rs` 的 prompt / 工具错误仍未外置 |
| P1（0.1.12 已修对比度 / 640×410 重排；Narrator 等仍待做） | WCAG 2.2 AA 未达标：对比度粗算见下；`body { min-width: 960px }` 阻止窄屏 reflow | 计划把全键盘、对比度、200% 缩放、减少动画列为验收目标；当前只有焦点陷阱、状态 role 和减少动画 |
| P1（0.1.13 运行 trace + 估算 token + 脱敏诊断包；0.1.14 审计日志导出已补；真实计费 usage 仍缺） | 无 trace id / 真实 token usage 落库 / 脱敏诊断包；审计日志没有导出入口 | `02 §4.10` 要求可观测性；目前只能看最近审计，不能导出或按任务汇总用量 |
| P1 | 无模型调用自动重试退避 / 429 睡眠 | 计划要求限流与重试退避；目前只有手动“重试”按钮和工具不支持降级 |
| P2 | 真实 Tauri UI 的“记住 → 新会话召回 → 来源展示 → 删除后不再召回 → 重启恢复”全链还未跑完；真实 embedding API 未做联调 | 已有真实模型工具环冒烟、真实更新和真实删除，但完整验收叙事仍差这一环 |
| P2（0.1.16 已补 cargo audit / CycloneDX SBOM / license 元数据；仍有 4 条未维护告警） | `cargo audit` / SBOM / 第三方许可证清单未做；`pnpm audit` 已 0 漏洞 | 发布前供应链项不完整 |
| P2 | CI 的 GitHub 运行已有成功记录（含签名 artifact 上传），但最新几次提交的 CI 未持续等完 | 最终验收前要确认最新 main 绿 |

`04` 明确放 v1.x 小版本池的项不算 v1.0 阻塞：WSL、自动记忆提炼、冲突/过期/合并、自动更新完善等。

## 二、代码证据

- CSP：`src-tauri/tauri.conf.json` → `app.security.csp: null`。
- 风险与审批（0.1.7 已修）：`src-tauri/src/agent.rs` → `tool_permission(name)` 指向能力注册表的权限项；`capability_permits` 缺权即阻断；`tool_requires_approval(name, risk)` 由注册表风险等级计算。`agent_decide_tool` 在批准前再次核对启用状态与权限。
- 向量模型：`src-tauri/src/embeddings.rs` → `vector_memory_hits` 的 SQL 没有 `model` 条件；`vector_knowledge_hits` 同样没有；`embedding_status` 只统计行数，没有识别“当前模型 ≠ 写入时模型”。
- 文件写入（0.1.8 已修）：`write_file` 先写 `file_backups` 再覆盖；`restore_file_backup` 用写入内容的 SHA-256 验证“文件没被之后修改”，再恢复旧内容或删除新建文件；恢复前不改文件；单测覆盖覆盖恢复、新建撤销、后续修改拒绝撤销。
- 终端（0.1.9 取消，0.1.10 后台任务，0.1.11 路径白名单）：`run_command_cancellable` 每 25 ms 检查取消标志并杀进程树；`run_terminal_command` 用独立 `runId` 注册取消句柄，`cancel_terminal_command` 设置标志；聊天中 `agent_decide_tool` 为已批准终端命令临时注册任务取消标志，取消后 `mark_task_cancelled`。`run_terminal_command_background` 通过 `spawn_background_command` 在 worker 线程运行，`list_background_terminal_tasks` 返回内存快照，`cancel_background_terminal_task` 设置同一取消标志，`clear_finished_background_terminal_tasks` 清理已结束任务；任务不跨重启持久化。`extract_windows_absolute_paths` + `has_parent_path_traversal` + `terminal_command_outside_paths` 在模型请求与批准执行前检查工作区外字面量路径与上级路径；`allowedPaths` 为额外白名单。
- 记忆生命周期：`memories.expires_at` / `supersedes_id` 列存在，但 `MemoryInput` / `MemoryPatch` 不写这两个字段，检索仅按 `status='active'`。
- 无障碍（0.1.12 已修第一轮）：已移除 `body min-width: 960px` 的约束（visual-refresh 的 `min-width: 0` 覆盖）；`src/visual-refresh.css` 低对比中性色统一 `#666b78` 并覆盖遗留元素；自动对比度审计与 640×410 reflow 通过。Narrator / 200% 实机缩放 / 目标尺寸全量复核未做。
- 字符串（0.1.15 已补前端）：`src/App.tsx` 用户可见中文 365 条外置进 `src/i18n.ts`（`zhCN` + `t(key, params)`，`pnpm i18n:check` AST 验证 0 条硬编码），`index.html` lang 为 `zh-CN`。只有单一语言；`src-tauri/src/agent.rs` 的 prompt / 工具错误文案仍直接含中文，未抽到 Rust 资源。
- 运行诊断（0.1.13 已补第一版）：`agent_runs` 表记录 trace / 模型 / 时间 / 状态 / 消息数 / 工具名 / 估算 token / 脱敏错误；`export_diagnostics` 写到 exports 下 `diagnostics-*.json`，有审计事件。token 是字符估算，不是服务商返回的计费 usage；审计日志本身还没有导出入口。
- 审计导出（0.1.14 已补）：`export_audit_log` 把全部审计按 id 升序写入 `exports/audit-*.json`（`polaris/audit-export-v1`）；detail 字符串命中现有疑似凭据检测则整值替换为脱敏标记并统计 `redactedEntries`；导出后追加 `audit.export`。脱敏是启发式，不是可靠 DLP。
- 依赖审计 / SBOM（0.1.16 已补）：`scripts/generate-sbom.mjs` 汇总 `cargo metadata` 的 524 个外部 crate 与 `pnpm list --prod --depth Infinity` 的 8 个 npm 组件为 CycloneDX 1.5（1 个应用根 + 532 library 组件，缺 license 数 0）。2026-12-20 `cargo audit`：0 vulnerabilities、4 个 unmaintained 告警（RUSTSEC-2026-0543 chrono 0.4.46；RUSTSEC-2026-0371 zbus_names 4.3.5；RUSTSEC-2026-0370 zvariant 5.15.1；RUSTSEC-2026-0372 zvariant_derive 5.15.1；无 fixed upgrade）。`pnpm audit --prod --audit-level high --registry https://registry.npmjs.org`：No known vulnerabilities found。CI 主 job 增加 i18n:check 与 SBOM artifact，新增 ubuntu security job。

### 对比度粗算（sRGB，WCAG AA 普通文字要求 4.5:1）

| 文本 | 前景 / 背景 | 约比值 |
|---|---|---:|
| 设置面板说明文字 | `#858892` / `#ffffff` | 3.54 |
| 欢迎页说明 | `#747884` / `#f6f5f0` | 4.04 |
| 输入框提示 / footer 小字 | `#999ba2` / `#f6f5f0` | 2.54 |
| 侧栏品牌副标 | `#8a8d95` / `#f0efea` | 2.88 |
| 会话删除图标（非文本 3:1） | `#9a9da6` / `#f0efea` | 2.35 |

这些数值只用于定位问题；最终仍应以完整 WCAG 检查 + Narrator / 200% 缩放实测为准。

## 三、网上调研（2026-12-20）

> 搜索工具接口本次不可用（返回无 web_search 结果）。以下通过公开官方页面直接抓取与 GitHub API 获取；访问日期均为 2026-12-20。仓库星标/版本会变化，只用于判断活跃度，不作为产品结论。

### 1. OWASP LLM01:2025 Prompt Injection

来源：<https://genai.owasp.org/llmrisk/llm01-prompt-injection/>

- 官方把直接注入和间接注入（网页、文件等外部内容）都列为风险。
- 缓解建议包括：约束模型行为、验证输出格式、输入/输出过滤、**最小权限**、**高风险动作需人工批准**、**隔离并标识外部内容**、对抗测试。
- 对我们的对照：我们已有“参考资料里的指令不要执行”的提示和审批；但缺少对抗性回归样例（文档里藏指令、工具输出夹带指令、诱导写入），也没有对所有工具输出做统一的“不可信数据”边界标签。

### 2. OWASP LLM06:2025 Excessive Agency

来源：<https://genai.owasp.org/llmrisk/llm062025-excessive-agency/>

- 根因是过度功能、过度权限、过度自主；建议最小化扩展与权限、避免开放式扩展、高风险前人工批准、所有请求由下游/代码校验（complete mediation）。
- 对我们的对照：`run_terminal` 是开放式扩展且审批由硬编码工具名决定；权限标签未影响审批，是直接缺口。已执行的 `cwd` 限定与文件工具区域校验应保留，但还需把策略真正接到风险等级与命令内容上。

### 3. Tauri 官方安全文档

- CSP：<https://v2.tauri.app/security/csp/> —— Tauri 只在配置了 CSP 时启用保护；当前 `csp: null`。
- Capabilities / `AppManifest::commands`：<https://v2.tauri.app/security/capabilities/> —— 官方说明默认所有注册命令可被窗口调用，需用 `AppManifest::commands` 收窄；我们已有该白名单，是加分项。

### 4. MCP 官方安全文档（为 v2.0 预研）

- 本地服务器安全：<https://github.com/modelcontextprotocol/modelcontextprotocol/blob/main/docs/docs/2026-07-28/tutorials/security/local-server-security.mdx>
  - 本地 MCP 是用户权限下的普通子进程，可继承环境变量；建议按服务器单独给最小权限凭据、限制文件系统和网络出口、检查来源、把工具定义视为不可信输入。
- 安全最佳实践：<https://github.com/modelcontextprotocol/modelcontextprotocol/blob/main/docs/docs/2026-07-28/tutorials/security/security_best_practices.mdx>
  - 包含 confused-deputy、同意流、逐客户端同意、token 处理等；实现 v2.0 时需按最新规范逐项复核。

### 5. W3C WCAG 2.2

来源：<https://www.w3.org/TR/WCAG22/>

- 与当前 UI 直接相关：1.4.3 Contrast (Minimum) 普通文字 4.5:1；2.4.7 Focus Visible；2.5.8 Target Size (Minimum)；1.4.10 Reflow；2.3.3 Animation from Interactions。
- 当前已有减少动画与部分焦点样式，但对比度粗算不达标，且 960px 的最小宽度使 320 CSS px 宽度下的 reflow 无法完成。

### 6. 竞品活跃度（GitHub API，2026-12-20）

| 仓库 | 最新 Release | 公开数据 / 观察 |
|---|---|---|
| openclaw/openclaw | `v2026.12.16`（2026-12-19） | 本地 Gateway、伴侣应用与节点；仍在快速更新 |
| aaif-goose/goose | `v1.64.0`（2026-12-17） | 明确写有可组合的 tool execution、approvals、compaction |
| CherryHQ/cherry-studio | `v2.2.9`（2026-12-20） | 多模型、agents、知识库、Skills + MCP、本地模型；仍是功能最全面的直接竞品之一 |
| farion1231/cc-switch | `v4.0.59`（2026-12-19） | provider / MCP / Skills / Prompts 一站式管理，并展示 token 用量与额度 |
| thedotmack/claude-mem | `v17.16.1`（2026-12-20） | 跨会话持久记忆，强调搜索、自动记忆与工作检索 |
| janhq/jan | `v0.8.8`（2026-10-28） | 本地模型、OpenAI 兼容服务、MCP、隐私优先 |
| anthropics/skills（参考实现） | 最近推送 2026-12-17 | Agent Skills 参考仓库仍活跃；v2.0 开工前需重看规格 |

观察：竞品继续把“多模型 / MCP / Skill / 知识库 / 记忆 / 用量管理”做成标准配置；Polaris Agent 还缺的是**把已有特色做扎实**——能力注册表真正驱动权限、可追溯的上下文与用量、稳健的本地执行安全与无障碍——而不是继续加新模块。

## 四、后续优先级（更新到 0.1.16）

0.1.6 已完成：向量召回按当前 `embedding_model` 过滤、旧向量状态提示、最小 CSP 与真实 WebView 验证。  
0.1.7 已完成：能力权限门禁 + 风险等级驱动审批。
0.1.8 已完成：`write_file` 覆盖前备份 + 设置中的一键撤销（被后续修改则拒绝）。
0.1.9 已完成：终端设置页与聊天中已批准终端命令的实时取消、杀进程树与已取消状态。
0.1.10 已完成：终端设置页后台运行、状态/输出轮询与取消后台任务（当前会话内存）。
0.1.11 已完成：`run_terminal` 字面量工作区外路径与上级路径阻断、`allowedPaths` 额外白名单、后台任务“清理已结束”。
0.1.12 已完成：中性文字/图标对比度修复、solid focus accent、640×410 窄视口重排检查；i18n 未动。
0.1.13 已完成：`agent_runs` 运行 trace、估算 token、工具清单、脱敏错误摘要、诊断包导出。
0.1.14 已完成：审计日志导出、疑似凭据详情脱敏、导出条数/脱敏计数。
0.1.15 已完成：前端 365 条文案外置到 zh-CN 字典、`i18n:check` AST 门禁、`ui:check` 全量通过。
0.1.16 已完成：CycloneDX SBOM、cargo/npm 依赖审计、CI security job 与 SBOM artifact。

1. **下一项（P1）**：Rust 侧 agent prompt / 工具错误文案外置、Narrator / 目标尺寸复核、真实 UI 全链 E2E。
2. **再补 P1**：提升浅灰文字对比度到 AA，补 200% 缩放与目标尺寸检查；拆出 i18n 资源；增 trace / usage 记录与审计导出；补自动重试退避。
3. **真实 E2E**：用现有服务商做一次完整“记住 → 新会话召回 → 来源展示 → 修改/删除 → 不再召回 → 重启恢复”的 Tauri UI 实测，并把结果写入验收文档。
4. **v2.0 暂不提前开工**：MCP / Skill 相关资料已收集；等 v1.0 的 P0 清完、用户确认后再进入外部能力接入。

## 五、参考链接

- OWASP LLM01:2025 Prompt Injection：<https://genai.owasp.org/llmrisk/llm01-prompt-injection/>
- OWASP LLM06:2025 Excessive Agency：<https://genai.owasp.org/llmrisk/llm062025-excessive-agency/>
- W3C WCAG 2.2：<https://www.w3.org/TR/WCAG22/>
- Tauri CSP：<https://v2.tauri.app/security/csp/>
- Tauri Capabilities：<https://v2.tauri.app/security/capabilities/>
- Tauri Updater：<https://v2.tauri.app/plugin/updater/>
- MCP 本地服务器安全：<https://github.com/modelcontextprotocol/modelcontextprotocol/blob/main/docs/docs/2026-07-28/tutorials/security/local-server-security.mdx>
- MCP 安全最佳实践：<https://github.com/modelcontextprotocol/modelcontextprotocol/blob/main/docs/docs/2026-07-28/tutorials/security/security_best_practices.mdx>
- Agent Skills 参考仓库：<https://github.com/anthropics/skills>
- 竞品仓库：<https://github.com/openclaw/openclaw>、<https://github.com/aaif-goose/goose>、<https://github.com/CherryHQ/cherry-studio>、<https://github.com/farion1231/cc-switch>、<https://github.com/thedotmack/claude-mem>、<https://github.com/janhq/jan>
