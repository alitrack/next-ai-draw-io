# 方案1实施计划：完全Rust重写

## 目标

将 Next AI Draw.io 从 Node.js + Next.js SSR 架构迁移到 Rust + Next.js 静态导出架构，实现真正的单文件可执行程序（~15MB），完全无依赖。

## 架构对比

### 当前架构（Portable版本）
```
next-ai-draw-io.exe (15MB)
  └─> 启动 node.exe (67MB)
        └─> 运行 Next.js Server (端口6001)
              └─> 处理 API 请求 (/api/chat, /api/config 等)
```

### 目标架构（完全Rust版本）
```
next-ai-draw-io.exe (15MB)
  └─> 加载静态HTML/JS/CSS
  └─> Tauri commands 处理所有后端逻辑
        ├─> AI 对话 (OpenAI, Anthropic, etc.)
        ├─> 配置管理
        ├─> 访问控制
        └─> 文件处理
```

## 实施阶段

### 第一阶段：基础架构改造（1-2天）
- [x] 规划整体架构
- [ ] 修改 Next.js 为静态导出模式
- [ ] 添加必要的 Rust crates
- [ ] 修改 Tauri 配置加载静态文件
- [ ] 创建基础的 Tauri commands 结构

### 第二阶段：简单功能迁移（1天）
- [ ] 实现 `get_config` command
- [ ] 实现 `verify_access_code` command
- [ ] 实现 `save_log` command
- [ ] 实现 `save_feedback` command
- [ ] 修改前端调用这些 API

### 第三阶段：AI对话核心功能（3-4天）
- [ ] 实现 OpenAI provider
  - [ ] 基础对话
  - [ ] 流式响应
  - [ ] 工具调用（生成图表）
- [ ] 实现文件上传和Base64处理
- [ ] 实现prompt缓存逻辑

### 第四阶段：多Provider支持（3-4天）
- [ ] 实现 Anthropic provider
- [ ] 实现 AWS Bedrock provider
- [ ] 实现 Google Generative AI provider
- [ ] 实现 Azure OpenAI provider
- [ ] 实现其他 providers（Ollama, DeepSeek等）

### 第五阶段：高级功能（2-3天）
- [ ] 实现 Langfuse 遥测
- [ ] 实现错误处理和重试逻辑
- [ ] 实现请求取消
- [ ] 性能优化

### 第六阶段：测试和优化（2天）
- [ ] 全面功能测试
- [ ] 性能测试和优化
- [ ] 文档更新
- [ ] 打包和分发

## 技术栈

### Rust Crates（需要添加）

```toml
[dependencies]
# AI SDK
async-openai = "0.27"           # OpenAI API
aws-sdk-bedrockruntime = "1.0"  # AWS Bedrock
google-generativeai-rs = "0.1"  # Google AI
# 或使用通用的HTTP客户端自己实现

# HTTP和异步
reqwest = { version = "0.12", features = ["json", "stream"] }
tokio = { version = "1", features = ["full"] }
futures = "0.3"

# JSON和序列化
serde = { version = "1.0", features = ["derive"] }
serde_json = "1.0"

# 环境变量
dotenv = "0.15"

# Base64处理
base64 = "0.22"

# 日志
log = "0.4"
env_logger = "0.11"
```

### Next.js 修改

```js
// next.config.ts
export default {
  output: 'export',  // 静态导出
  images: {
    unoptimized: true, // 禁用图片优化（静态导出要求）
  },
  trailingSlash: true, // 添加尾部斜杠
}
```

## API迁移映射

| 当前 API 路由 | 新 Tauri Command | 优先级 |
|--------------|------------------|--------|
| GET /api/config | `get_config()` | P0 |
| POST /api/verify-access-code | `verify_access_code(code)` | P0 |
| POST /api/chat | `chat_stream(messages, config)` | P0 |
| POST /api/log-save | `save_log(data)` | P1 |
| POST /api/log-feedback | `save_feedback(data)` | P1 |

## 流式响应实现方案

### 前端调用
```typescript
import { listen } from '@tauri-apps/api/event'

// 开始对话
const sessionId = await invoke('start_chat', { messages, config })

// 监听流式响应
const unlisten = await listen(`chat-${sessionId}`, (event) => {
  const chunk = event.payload
  // 处理每个chunk
})

// 等待完成
await invoke('wait_chat_complete', { sessionId })
unlisten()
```

### Rust实现
```rust
#[tauri::command]
async fn start_chat(
    messages: Vec<Message>,
    config: ChatConfig,
    window: tauri::Window,
) -> Result<String, String> {
    let session_id = Uuid::new_v4().to_string();

    tokio::spawn(async move {
        let mut stream = openai_client.chat_stream(...).await?;

        while let Some(chunk) = stream.next().await {
            window.emit(&format!("chat-{}", session_id), chunk)?;
        }
    });

    Ok(session_id)
}
```

## 前端适配

### 当前代码
```typescript
// app/api/chat/route.ts
const response = await fetch('/api/chat', {
  method: 'POST',
  body: JSON.stringify({ messages })
})
```

### 迁移后代码
```typescript
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'

const sessionId = await invoke('start_chat', {
  messages,
  config
})

await listen(`chat-${sessionId}`, (event) => {
  // 处理流式响应
})
```

## 挑战和解决方案

### 挑战1：流式响应
- **问题**：Tauri commands 不直接支持流式响应
- **解决方案**：使用 Tauri Events 系统，后端发送事件，前端监听

### 挑战2：多个AI Provider
- **问题**：每个provider API不同
- **解决方案**：创建统一的trait，每个provider实现该trait

### 挑战3：工具调用（生成图表）
- **问题**：需要处理复杂的函数调用
- **解决方案**：实现工具调用框架，类似vercel/ai SDK

### 挑战4：Prompt缓存
- **问题**：不同provider的缓存实现不同
- **解决方案**：每个provider实现自己的缓存逻辑

## 风险评估

| 风险 | 影响 | 概率 | 缓解措施 |
|------|------|------|----------|
| Rust AI库功能不完整 | 高 | 中 | 使用reqwest自己实现API调用 |
| 流式响应性能问题 | 中 | 低 | 使用tokio异步处理 |
| 前端大量代码需要修改 | 中 | 高 | 创建适配层，最小化改动 |
| 测试覆盖不足 | 高 | 中 | 分阶段测试，每个功能独立验证 |

## 成功指标

- [ ] 可执行文件大小 < 20MB
- [ ] 启动时间 < 2秒
- [ ] 内存占用 < 100MB
- [ ] 所有AI providers正常工作
- [ ] 流式响应延迟 < 100ms
- [ ] 支持所有现有功能

## 时间线

- **Week 1**: 阶段1-2（基础架构+简单功能）
- **Week 2**: 阶段3-4（AI对话+多Provider）
- **Week 3**: 阶段5-6（高级功能+测试）

## 下一步

1. 修改 Next.js 配置为静态导出
2. 添加基础 Rust 依赖
3. 实现第一个简单的 Tauri command（get_config）
4. 验证基础架构可行性

---

**开始时间**: 2024-12-16
**预计完成**: 2024-01-06
**当前状态**: 🚧 规划完成，开始实施
