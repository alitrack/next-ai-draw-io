# Rust 实现状态

## 已完成功能 ✅

### 1. 基础 AI 对话 (`chat_simple`)
- 支持 8 个 AI providers (OpenAI, Anthropic, Google, Ollama, DeepSeek, Groq, XAI, Phind)
- 动态配置 model、temperature、max_tokens
- 返回完整响应和 token usage

### 2. 流式 AI 对话 (`chat_stream`)
- 异步流式响应
- 通过 Tauri Events 发送实时 tokens
- 支持所有 providers

### 3. 工具调用 (`chat_stream_with_tools`)
- 支持三个图表工具：
  - `display_diagram` - 显示完整图表
  - `edit_diagram` - 编辑图表特定部分
  - `append_diagram` - 追加被截断的图表内容
- 工具调用事件通过 Tauri Events 发送到前端

### 4. 配置管理 (`get_config`)
- 读取环境变量配置
- 返回 AI provider 和 model 信息

### 5. 访问控制 (`verify_access_code`)
- 验证访问码
- 支持多个访问码（逗号分隔）

### 6. 文件操作
- `open_file_dialog` - 打开文件对话框
- `save_file_dialog` - 保存文件对话框
- `read_file` - 读取文件内容
- `write_file` - 写入文件内容

### 7. 更新检查 (`check_for_updates_command`)
- 检查应用更新

## Tauri Events 格式

### 流式对话事件（无工具）

**会话 ID**: `chat_stream()` 返回唯一的 session_id

**事件类型**:
```typescript
// 开始事件
`chat-start-${sessionId}` -> ()

// Token 事件 (多次)
`chat-token-${sessionId}` -> string (token 内容)

// 完成事件
`chat-complete-${sessionId}` -> ()

// 错误事件
`chat-error-${sessionId}` -> string (错误信息)
```

### 带工具调用事件

**会话 ID**: `chat_stream_with_tools()` 返回唯一的 session_id

**事件类型**:
```typescript
// 开始事件
`chat-start-${sessionId}` -> ()

// 工具调用事件 (可能多次)
`chat-tool-call-${sessionId}` -> {
  name: string,          // "display_diagram" | "edit_diagram" | "append_diagram"
  arguments: string      // JSON 字符串，包含工具参数
}

// Token 事件 (文本响应)
`chat-token-${sessionId}` -> string

// 完成事件
`chat-complete-${sessionId}` -> ()

// 错误事件
`chat-error-${sessionId}` -> string
```

## 前端调用示例

### 基础对话（非流式）

```typescript
import { invoke } from '@tauri-apps/api/core'

const response = await invoke('chat_simple', {
  request: {
    messages: [
      { role: 'user', content: 'Hello' }
    ],
    model: 'gpt-4',
    provider: 'openai',
    temperature: 0.7,
    max_tokens: 1000
  }
})

console.log(response.content)
console.log(response.usage)
```

### 流式对话（无工具）

```typescript
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'

// 开始对话，获取 session ID
const sessionId = await invoke('chat_stream', {
  request: {
    messages: [
      { role: 'user', content: 'Tell me a story' }
    ]
  }
})

// 监听事件
const unlistenStart = await listen(`chat-start-${sessionId}`, () => {
  console.log('Chat started')
})

const unlistenToken = await listen(`chat-token-${sessionId}`, (event) => {
  console.log('Token:', event.payload)
  // 将 token 添加到 UI
})

const unlistenComplete = await listen(`chat-complete-${sessionId}`, () => {
  console.log('Chat completed')
  // 清理监听器
  unlistenStart()
  unlistenToken()
  unlistenComplete()
})

const unlistenError = await listen(`chat-error-${sessionId}`, (event) => {
  console.error('Error:', event.payload)
})
```

### 带工具调用的流式对话

```typescript
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'

const sessionId = await invoke('chat_stream_with_tools', {
  request: {
    messages: [
      { role: 'user', content: 'Draw a flowchart' }
    ]
  },
  enableTools: true  // 启用工具
})

// 监听工具调用
await listen(`chat-tool-call-${sessionId}`, (event) => {
  const { name, arguments: args } = event.payload
  const parsedArgs = JSON.parse(args)

  if (name === 'display_diagram') {
    // 更新图表
    updateDiagram(parsedArgs.xml)
  } else if (name === 'edit_diagram') {
    // 编辑图表
    editDiagram(parsedArgs.edits)
  } else if (name === 'append_diagram') {
    // 追加图表
    appendDiagram(parsedArgs.xml)
  }
})

// 其他事件监听同上...
```

## 待实现功能 ⏳

### 1. 文件上传 (Base64 图片)
- 支持消息中包含图片
- Base64 编码处理
- 文件大小限制

### 2. Prompt 缓存支持
- 减少 token 使用
- Provider 特定的缓存实现
- 缓存控制参数

### 3. 前端迁移
- 将所有 `/api/*` 调用改为 `tauri.invoke()`
- 更新消息处理逻辑
- 适配 Tauri Events

### 4. 完整测试
- 单元测试
- 集成测试
- 各 provider 测试
- 工具调用测试

## 注意事项

### 工具调用限制
- 当 `enableTools: true` 时，使用 `chat()` 而非 `chat_stream()`
- 这意味着工具调用时不是真正的流式响应
- 这是 llm 库的限制，可能在后续版本中改进

### System 消息转换
- llm 库不支持 `system` role
- 所有 system 消息会被转换为 `[System] {content}` 的 user 消息

### Provider 支持
所有功能均支持以下 providers:
- OpenAI
- Anthropic (Claude)
- Google (Gemini)
- Ollama
- DeepSeek
- Groq
- XAI
- Phind

## 环境变量配置

```env
# AI Provider 配置
AI_PROVIDER=openai
AI_MODEL=gpt-4

# API Keys (根据使用的 provider 配置)
OPENAI_API_KEY=sk-...
ANTHROPIC_API_KEY=sk-ant-...
GOOGLE_API_KEY=...
OLLAMA_API_KEY=...
DEEPSEEK_API_KEY=...
GROQ_API_KEY=...
XAI_API_KEY=...
PHIND_API_KEY=...

# 访问控制（可选）
ACCESS_CODE_LIST=code1,code2,code3

# 其他配置（可选）
TEMPERATURE=0.7
MAX_OUTPUT_TOKENS=2000
```

## 构建和运行

```bash
# 开发模式
npm run tauri:dev

# 构建生产版本
npm run tauri:build

# 仅检查 Rust 代码
cd src-tauri && cargo check

# 运行 Rust 测试
cd src-tauri && cargo test
```

---

**最后更新**: 2024-12-16
**状态**: 🟢 核心功能已完成，可以开始前端集成
