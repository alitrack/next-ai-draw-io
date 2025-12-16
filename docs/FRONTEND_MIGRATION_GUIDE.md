# 前端迁移指南：从 Node.js API 到 Tauri Commands

## 概述

本指南介绍如何将前端从 Node.js API (`/api/*`) 迁移到支持 Tauri/Web 双模式。

## ✨ 快速开始 (推荐方式)

我们提供了统一的适配器，让你的代码可以在 Tauri 和 Web 环境中无缝切换：

### 1. 使用 useUnifiedChat (推荐)

```typescript
import { useUnifiedChat, fetchConfig, verifyAccessCode } from "@/lib/unified-chat"

// 自动检测环境并使用正确的实现
const { messages, append, isLoading, error } = useUnifiedChat({
  enableTools: true,
  onToolCall: async (toolCall) => {
    // 统一的工具调用处理
  }
})
```

**优势**:
- ✅ 零配置：自动检测 Tauri/Web 环境
- ✅ 统一 API：两种环境使用相同接口
- ✅ 类型安全：完整的 TypeScript 支持
- ✅ 向后兼容：Web 模式继续使用现有 Node.js API

### 2. 配置和验证

```typescript
// 获取配置（自动适配环境）
const config = await fetchConfig()

// 验证访问码（自动适配环境）
const isValid = await verifyAccessCode(code)
```

### 3. 环境检测（可选）

```typescript
import { isTauri, isWeb, logEnvironment } from "@/lib/environment"

if (isTauri()) {
  console.log('Running in Tauri desktop app')
} else {
  console.log('Running in web browser')
}
```

## 📝 详细迁移步骤

参见 [chat-panel.tsx 迁移示例](./CHAT_PANEL_MIGRATION_EXAMPLE.md) 获取完整的代码示例。

---

## 🔧 手动迁移方式（高级用户）

如果你需要更细粒度的控制，可以直接使用底层适配器：

## 当前架构

```typescript
// 使用 Vercel AI SDK
import { useChat } from "@ai-sdk/react"
import { DefaultChatTransport } from "ai"

const { messages, append } = useChat({
  transport: new DefaultChatTransport({
    api: "/api/chat",  // Node.js API endpoint
  }),
  onToolCall({ toolCall }) {
    // Handle tool calls
  }
})
```

## 目标架构

```typescript
// 使用 Tauri Commands
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'

// 自定义 useTauriChat hook
const { messages, append } = useTauriChat({
  enableTools: true,
  onToolCall(toolCall) {
    // Handle tool calls
  }
})
```

## 迁移步骤

### 步骤 1: 创建 Tauri Transport 适配器

创建 `lib/tauri-transport.ts`:

```typescript
import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'

export interface TauriChatOptions {
  provider?: string
  model?: string
  temperature?: number
  maxTokens?: number
  enableTools?: boolean
}

export interface TauriChatMessage {
  role: 'user' | 'assistant' | 'system'
  content?: string
  parts?: Array<{
    type: 'text' | 'file'
    text?: string
    mimeType?: string
    url?: string
  }>
}

export interface TauriToolCall {
  name: string
  arguments: string  // JSON string
}

export class TauriChatTransport {
  private sessionId: string | null = null
  private unlisteners: UnlistenFn[] = []

  async sendMessage(
    messages: TauriChatMessage[],
    options: TauriChatOptions,
    callbacks: {
      onStart?: () => void
      onToken?: (token: string) => void
      onToolCall?: (toolCall: TauriToolCall) => void
      onComplete?: () => void
      onError?: (error: string) => void
    }
  ): Promise<void> {
    // Clean up previous listeners
    await this.cleanup()

    try {
      // 调用 Rust 命令
      const command = options.enableTools ? 'chat_stream_with_tools' : 'chat_stream'
      this.sessionId = await invoke<string>(command, {
        request: {
          messages,
          model: options.model,
          provider: options.provider,
          temperature: options.temperature,
          maxTokens: options.maxTokens
        },
        ...(options.enableTools && { enableTools: true })
      })

      // 设置事件监听
      const sessionId = this.sessionId

      // Start event
      this.unlisteners.push(
        await listen(`chat-start-${sessionId}`, () => {
          callbacks.onStart?.()
        })
      )

      // Token events
      this.unlisteners.push(
        await listen<string>(`chat-token-${sessionId}`, (event) => {
          callbacks.onToken?.(event.payload)
        })
      )

      // Tool call events (if enabled)
      if (options.enableTools) {
        this.unlisteners.push(
          await listen<TauriToolCall>(`chat-tool-call-${sessionId}`, (event) => {
            callbacks.onToolCall?.(event.payload)
          })
        )
      }

      // Complete event
      this.unlisteners.push(
        await listen(`chat-complete-${sessionId}`, () => {
          callbacks.onComplete?.()
        })
      )

      // Error event
      this.unlisteners.push(
        await listen<string>(`chat-error-${sessionId}`, (event) => {
          callbacks.onError?.(event.payload)
        })
      )

    } catch (error) {
      callbacks.onError?.(error instanceof Error ? error.message : String(error))
    }
  }

  async cleanup() {
    // Unlisten all events
    for (const unlisten of this.unlisteners) {
      unlisten()
    }
    this.unlisteners = []
    this.sessionId = null
  }
}
```

### 步骤 2: 创建自定义 useTauriChat Hook

创建 `lib/use-tauri-chat.ts`:

```typescript
import { useState, useCallback, useRef } from 'react'
import { TauriChatTransport, type TauriChatMessage, type TauriToolCall, type TauriChatOptions } from './tauri-transport'

export interface Message {
  id: string
  role: 'user' | 'assistant' | 'system'
  content: string
  toolCalls?: TauriToolCall[]
}

export interface UseTauriChatOptions extends TauriChatOptions {
  onToolCall?: (toolCall: TauriToolCall) => Promise<string> | string
}

export function useTauriChat(options: UseTauriChatOptions = {}) {
  const [messages, setMessages] = useState<Message[]>([])
  const [isLoading, setIsLoading] = useState(false)
  const [error, setError] = useState<Error | null>(null)
  const transportRef = useRef<TauriChatTransport>(new TauriChatTransport())
  const currentAssistantMessageRef = useRef<string>('')

  const append = useCallback(async (message: TauriChatMessage) => {
    // Add user message to state
    const userMessage: Message = {
      id: Date.now().toString(),
      role: message.role,
      content: message.content || ''
    }
    setMessages(prev => [...prev, userMessage])

    // Create assistant message placeholder
    const assistantMessageId = (Date.now() + 1).toString()
    const assistantMessage: Message = {
      id: assistantMessageId,
      role: 'assistant',
      content: ''
    }
    setMessages(prev => [...prev, assistantMessage])

    setIsLoading(true)
    setError(null)
    currentAssistantMessageRef.current = ''

    try {
      await transportRef.current.sendMessage(
        [...messages.map(m => ({ role: m.role, content: m.content })), message],
        options,
        {
          onStart: () => {
            console.log('Chat started')
          },
          onToken: (token) => {
            currentAssistantMessageRef.current += token
            setMessages(prev =>
              prev.map(msg =>
                msg.id === assistantMessageId
                  ? { ...msg, content: currentAssistantMessageRef.current }
                  : msg
              )
            )
          },
          onToolCall: async (toolCall) => {
            // Handle tool call
            if (options.onToolCall) {
              const result = await options.onToolCall(toolCall)
              // You might want to add tool result to messages
              console.log('Tool call result:', result)
            }
          },
          onComplete: () => {
            setIsLoading(false)
          },
          onError: (errorMsg) => {
            setError(new Error(errorMsg))
            setIsLoading(false)
          }
        }
      )
    } catch (err) {
      setError(err instanceof Error ? err : new Error(String(err)))
      setIsLoading(false)
    }
  }, [messages, options])

  return {
    messages,
    append,
    isLoading,
    error,
    setMessages
  }
}
```

### 步骤 3: 修改 chat-panel.tsx

在 `components/chat-panel.tsx` 中替换 `useChat`:

```typescript
// 旧代码
import { useChat } from "@ai-sdk/react"

const {
  messages,
  input,
  setInput,
  append,
  isLoading,
  stop,
  error,
  setMessages,
} = useChat({
  transport: new DefaultChatTransport({
    api: "/api/chat",
  }),
  async onToolCall({ toolCall }) {
    // ...
  }
})

// 新代码
import { useTauriChat } from "@/lib/use-tauri-chat"
import { invoke } from '@tauri-apps/api/core'

// 获取配置
const [config, setConfig] = useState<{
  provider: string
  model: string
}>()

useEffect(() => {
  invoke('get_config').then(setConfig)
}, [])

const {
  messages,
  append,
  isLoading,
  error,
  setMessages,
} = useTauriChat({
  provider: config?.provider,
  model: config?.model,
  enableTools: true,
  async onToolCall(toolCall) {
    const args = JSON.parse(toolCall.arguments)

    if (toolCall.name === 'display_diagram') {
      // Handle display_diagram
      const xml = args.xml
      // Update diagram
      return 'Diagram displayed'
    }

    if (toolCall.name === 'edit_diagram') {
      // Handle edit_diagram
      return 'Diagram edited'
    }

    if (toolCall.name === 'append_diagram') {
      // Handle append_diagram
      return 'Diagram appended'
    }

    return 'Unknown tool'
  }
})
```

### 步骤 4: 修改配置获取

将 `/api/config` 调用改为 Tauri command:

```typescript
// 旧代码
fetch("/api/config")
  .then((res) => res.json())
  .then((data) => {
    setAccessCodeRequired(data.accessCodeRequired)
  })

// 新代码
import { invoke } from '@tauri-apps/api/core'

invoke<{
  ai_provider: string
  ai_model: string
}>('get_config')
  .then((config) => {
    // Use config
  })
  .catch((error) => {
    console.error('Failed to get config:', error)
  })
```

### 步骤 5: 处理访问码验证

```typescript
// 旧代码
const verifyCode = async (code: string) => {
  const res = await fetch('/api/verify-access-code', {
    method: 'POST',
    body: JSON.stringify({ code })
  })
  return res.ok
}

// 新代码
import { invoke } from '@tauri-apps/api/core'

const verifyCode = async (code: string) => {
  try {
    const result = await invoke<boolean>('verify_access_code', { code })
    return result
  } catch (error) {
    console.error('Failed to verify code:', error)
    return false
  }
}
```

## 完整迁移清单

- [ ] 创建 `lib/tauri-transport.ts`
- [ ] 创建 `lib/use-tauri-chat.ts`
- [ ] 修改 `components/chat-panel.tsx` 使用 `useTauriChat`
- [ ] 替换所有 `fetch('/api/config')` 为 `invoke('get_config')`
- [ ] 替换所有 `/api/verify-access-code` 为 `invoke('verify_access_code')`
- [ ] 处理文件上传（Base64 编码）
- [ ] 测试流式响应
- [ ] 测试工具调用（display/edit/append diagram）
- [ ] 测试图片上传
- [ ] 测试错误处理

## 注意事项

### 1. 文件上传处理

Tauri 支持的消息格式：

```typescript
// 文本消息
{
  role: 'user',
  content: 'Hello'
}

// 带图片的消息
{
  role: 'user',
  parts: [
    { type: 'text', text: 'What is this?' },
    {
      type: 'file',
      mimeType: 'image/png',
      url: 'data:image/png;base64,iVBORw0KGg...'
    }
  ]
}
```

### 2. 工具调用事件

Tauri Events 格式：

```typescript
{
  name: 'display_diagram',
  arguments: '{"xml":"<mxCell...>"}'  // JSON string
}
```

### 3. 错误处理

确保处理所有可能的错误：
- Tauri command 调用失败
- 事件监听失败
- 网络错误
- 超时错误

### 4. 清理资源

组件卸载时清理事件监听器：

```typescript
useEffect(() => {
  return () => {
    transportRef.current.cleanup()
  }
}, [])
```

## 测试策略

1. **单元测试**: 测试 `TauriChatTransport` 和 `useTauriChat`
2. **集成测试**: 测试完整的聊天流程
3. **E2E 测试**: 测试 Tauri 桌面应用

## 性能优化

1. **事件节流**: 对于高频 token 事件，考虑节流处理
2. **消息批处理**: 批量更新消息状态
3. **内存管理**: 及时清理旧消息和事件监听器

---

**创建日期**: 2024-12-16
**状态**: 📝 待实施
**预计工作量**: 4-6 小时
