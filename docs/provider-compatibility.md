# 服务商接口兼容说明（0.1.23）

Polaris 现在支持 **OpenAI 兼容、Anthropic Messages、Google Gemini** 三种对话接口，均支持流式文本与工具调用，可在“接口类型”下拉框切换；向量接口仍只实现 OpenAI 风格 `/embeddings`。  
依据：`src-tauri/src/agent.rs` 的 `call_chat_completion_stream`、`src-tauri/src/embeddings.rs` 的 `call_embeddings`、`src-tauri/src/settings.rs` 的 `ModelConfig` / `test_model_provider`。

## 对话模型

配置：`Base URL` + `model` + `API Key`（Windows 凭据管理器）+ 可选 `reasoning_effort`。

### OpenAI 兼容（`openai`，默认）

- 请求：`POST {baseUrl}/chat/completions`
- 鉴权：`Authorization: Bearer <API Key>`
- 请求体字段：
  - `model`
  - `messages`
  - `tools` / `tool_choice: "auto"`（工具调用）
  - `stream: true`
  - 可选 `reasoning_effort`（空 / minimal / low / medium / high / max）
- 响应：
  - SSE `data: {...}` 流；读取 `choices[].delta.content`
  - 思考内容兼容 `reasoning_content` 或 `reasoning`
  - 工具调用兼容 `choices[].delta.tool_calls`（按 index 聚合 name / arguments）
  - 也接受忽略 `stream` 的服务商返回普通 JSON `choices[0].message`（content / reasoning / tool_calls）
  - 全部为空会报“服务商未返回有效内容”
- 非 2xx：把 HTTP 状态和最多 600 字响应预览显示出来
- 若 Provider 明确返回“tool/function 不支持”类 4xx，会为该 Base URL + model 记录标记并降级为无工具文本对话；不是所有拒绝文本都能被识别
- **不支持**：`tools` 里带图片等多模态消息、OpenAI Responses API（Anthropic / Gemini 请选各自的接口类型）

### Anthropic Messages（`anthropic`，兼容）

- 请求：`POST {baseUrl}/messages`（也接受完整 `.../messages`）
- 请求头：`x-api-key` + `anthropic-version: 2023-06-01`
- 把 system 消息合并为 `system`；其余转成 `messages`；`max_tokens: 4096`、`stream: true`
- SSE 读取 `content_block_delta` 的 `text_delta` / `thinking_delta`，`message_stop` 结束；也接受普通 JSON `content[]` 回退
- 工具：OpenAI 工具定义转成 `name` / `description` / `input_schema`；流里累积 `tool_use` 块和 `input_json_delta` 的 `partial_json`，转回统一 tool_calls；历史 assistant `tool_calls` 转 `tool_use` block，`role: tool` 转 `user` 的 `tool_result` block
- 思考强度：`reasoning_effort` 映射为 `thinking.budget_tokens`（minimal/low 1024、medium 4096、high 8192、max 16384；关闭时不传）；开启时 `max_tokens = budget + 4096`，关闭时 4096
- Base URL 示例：`https://api.anthropic.com/v1`

### Google Gemini（`gemini`，兼容）

- 请求：`POST {baseUrl}/models/{model}:streamGenerateContent?alt=sse`（模型名带 `models/` 前缀会自动去掉）
- 请求头：`x-goog-api-key`
- system 合并为 `systemInstruction`；消息转为 `contents`；`assistant` → `role: model`；也接受完整 `...:streamGenerateContent` 端点
- SSE 读取 `candidates[].content.parts[]` 的 `text`；`thought: true` 作为思考增量；拒绝/错误显示
- 工具：`tools` 转 `functionDeclarations`（`parameters` 递归去掉 `additionalProperties` / `$schema` / `title`），设置 `toolConfig.functionCallingConfig.mode = AUTO`；读取 `functionCall.name/args` 并转回统一 tool_calls；历史 assistant `tool_calls` 转 `functionCall` parts，`role: tool` 按 `tool_call_id` 找回函数名并转 `functionResponse` parts
- 思考强度：`reasoning_effort` 映射为 `generationConfig.thinkingConfig`（minimal 512、low 1024、medium 4096、high 8192、max 16384，并设 `includeThoughts: true`；关闭时不传）
- Base URL 示例：`https://generativelanguage.googleapis.com/v1beta`

## 向量模型

配置：`Embedding Base URL` + `embedding model` + `Embedding API Key`。

- 请求：`POST {embeddingBaseUrl}/embeddings`
- 鉴权：`Authorization: Bearer <API Key>`
- 请求体：`{ "model": "...", "input": ["..."] }`
- 响应：`data[].embedding`（数字数组），`index` 可选；必须覆盖全部输入
- 向量维度取自服务商返回的数组长度，不预设固定值
- 更换 embedding 模型/维度后会提示旧索引 `indexStale`，需要重建

## Base URL 写法

- 推荐写接口根路径，例如 `https://api.example.com/v1` 或 `https://api.example.com`
- 也兼容已经写成完整端点的配置：结尾是 `/chat/completions` 或 `/embeddings` 时直接使用，**不会重复拼接**成 `.../embeddings/embeddings`（0.1.21 实测发现原向量配置是完整端点，已修复）
- 保留服务商要求的前缀（不少兼容网关需要 `/v1`）
- 目前只支持 `http://` / `https://`，并按所选接口类型使用对应协议路径（Anthropic `/messages`、Gemini `:streamGenerateContent`）

## 支持 / 不支持的 API

| API | 状态 |
|---|---|
| OpenAI-style Chat Completions | 支持（流式 + 非流式回退 + 工具调用） |
| OpenAI-style Embeddings | 支持 |
| Anthropic Messages `/v1/messages` | 兼容文本流 + 工具调用 |
| Google Gemini `generateContent` | 兼容文本流 + 工具调用 |
| OpenAI Responses API `/v1/responses` | 不支持 |
| Azure OpenAI 原生 `api-key` / `api-version` | 不支持；需代理成标准 OpenAI 路径 |
| 服务商自定义协议、OAuth / SigV4 等鉴权 | 不支持；目前只有 Bearer |
| 同时配置多个对话 / 向量服务商并自动路由 | 不支持；目前是一组对话 + 一组向量配置 |

常见可用的类型：DeepSeek、通义千问 DashScope 兼容模式、SiliconFlow、OpenRouter、Ollama 的 `/v1` OpenAI 兼容端点、LM Studio、vLLM 等——**前提是实际接口符合上述路径、字段、SSE / tool_calls 形态**；没有逐家做兼容性实测。

## “测试连接”按钮

服务商编辑弹窗新增“测试连接”：

- 使用当前表单里的 Base URL、模型名、API Key（未填 Key 时回退到已保存的 Key）和思考强度，**不保存配置**
- 对话模型：实际发一条极小的流式 chat 请求（要求回复 OK、不带工具），复用聊天路径的 SSE 解析
- 向量模型：实际发一条 `input: ["connection test"]` 的 embedding 请求并报告向量维度
- 45 秒超时；成功显示模型、耗时（ms）与返回信息；失败原样显示错误信息
- 会消耗极少量 Token / embedding 配额
