# chat-panel.tsx 迁移示例

本文件展示如何将 `chat-panel.tsx` 从 Node.js API 迁移到支持 Tauri/Web 双模式。

## 关键改动点

### 1. 导入改动

```typescript
// 旧代码
import { useChat } from "@ai-sdk/react"
import { DefaultChatTransport } from "ai"

// 新代码
import { useUnifiedChat, fetchConfig, verifyAccessCode } from "@/lib/unified-chat"
import { isTauri } from "@/lib/environment"
```

### 2. useChat 替换为 useUnifiedChat

```typescript
// 旧代码
const {
    messages,
    sendMessage,
    addToolOutput,
    stop,
    status,
    error,
    setMessages,
} = useChat({
    transport: new DefaultChatTransport({
        api: "/api/chat",
    }),
    async onToolCall({ toolCall }) {
        if (toolCall.toolName === "display_diagram") {
            const { xml } = toolCall.input as { xml: string }
            // Handle display_diagram
        }
    }
})

// 新代码
const {
    messages,
    append,
    isLoading,
    error,
    setMessages,
} = useUnifiedChat({
    enableTools: true,
    async onToolCall(toolCall) {
        // toolCall格式: { name: string, arguments: string (JSON) }
        const args = JSON.parse(toolCall.arguments)

        if (toolCall.name === "display_diagram") {
            const { xml } = args
            // Handle display_diagram
        }

        if (toolCall.name === "edit_diagram") {
            const { edits } = args
            // Handle edit_diagram
        }

        if (toolCall.name === "append_diagram") {
            const { xml } = args
            // Handle append_diagram
        }
    }
})
```

### 3. 配置获取改动

```typescript
// 旧代码
useEffect(() => {
    fetch("/api/config")
        .then((res) => res.json())
        .then((data) => {
            setAccessCodeRequired(data.accessCodeRequired)
            setDailyRequestLimit(data.dailyRequestLimit || 0)
            setDailyTokenLimit(data.dailyTokenLimit || 0)
            setTpmLimit(data.tpmLimit || 0)
        })
        .catch(() => setAccessCodeRequired(false))
}, [])

// 新代码
useEffect(() => {
    fetchConfig()
        .then((config) => {
            setAccessCodeRequired(config.accessCodeRequired || false)
            setDailyRequestLimit(config.dailyRequestLimit || 0)
            setDailyTokenLimit(config.dailyTokenLimit || 0)
            setTpmLimit(config.tpmLimit || 0)
        })
        .catch(() => setAccessCodeRequired(false))
}, [])
```

### 4. 访问码验证改动

```typescript
// 旧代码
const handleAccessCode = async (code: string) => {
    try {
        const res = await fetch('/api/verify-access-code', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ code })
        })

        if (res.ok) {
            setAccessCodeVerified(true)
        } else {
            setError('Invalid access code')
        }
    } catch (err) {
        setError('Failed to verify access code')
    }
}

// 新代码
const handleAccessCode = async (code: string) => {
    try {
        const isValid = await verifyAccessCode(code)

        if (isValid) {
            setAccessCodeVerified(true)
        } else {
            setError('Invalid access code')
        }
    } catch (err) {
        setError('Failed to verify access code')
    }
}
```

### 5. 消息发送改动

```typescript
// 旧代码
await sendMessage({
    role: 'user',
    content: userInput,
})

// 新代码
await append({
    role: 'user',
    content: userInput,
})

// 带图片的消息
await append({
    role: 'user',
    parts: [
        { type: 'text', text: userInput },
        {
            type: 'file',
            mimeType: 'image/png',
            url: 'data:image/png;base64,...'
        }
    ]
})
```

### 6. 加载状态改动

```typescript
// 旧代码
const isGenerating = status === 'in_progress'

// 新代码
const isGenerating = isLoading
```

## 完整的迁移示例

```typescript
export default function ChatPanel({
    isVisible,
    onToggleVisibility,
    // ... other props
}: ChatPanelProps) {
    // State management
    const [accessCodeRequired, setAccessCodeRequired] = useState(false)
    const [accessCodeVerified, setAccessCodeVerified] = useState(false)
    const [dailyRequestLimit, setDailyRequestLimit] = useState(0)
    const [dailyTokenLimit, setDailyTokenLimit] = useState(0)
    const [tpmLimit, setTpmLimit] = useState(0)

    // Diagram context
    const { chartXML, setChartXML } = useDiagram()

    // Unified chat hook (works in both Tauri and Web)
    const {
        messages,
        append,
        isLoading,
        error,
        setMessages,
    } = useUnifiedChat({
        provider: undefined, // Auto-detected from config
        model: undefined,    // Auto-detected from config
        enableTools: true,
        async onToolCall(toolCall) {
            const args = JSON.parse(toolCall.arguments)

            if (toolCall.name === "display_diagram") {
                const { xml } = args

                // Validate and process XML
                const wrappedXML = wrapWithMxFile(xml)
                setChartXML(wrappedXML)

                return "Diagram displayed successfully"
            }

            if (toolCall.name === "edit_diagram") {
                const { edits } = args

                // Apply edits to current diagram
                let updatedXML = chartXML
                for (const edit of edits) {
                    updatedXML = updatedXML.replace(edit.search, edit.replace)
                }
                setChartXML(updatedXML)

                return "Diagram edited successfully"
            }

            if (toolCall.name === "append_diagram") {
                const { xml } = args

                // Append to existing diagram
                // ... implementation

                return "Diagram appended successfully"
            }

            return "Unknown tool"
        }
    })

    // Fetch config on mount
    useEffect(() => {
        fetchConfig()
            .then((config) => {
                setAccessCodeRequired(config.accessCodeRequired || false)
                setDailyRequestLimit(config.dailyRequestLimit || 0)
                setDailyTokenLimit(config.dailyTokenLimit || 0)
                setTpmLimit(config.tpmLimit || 0)
            })
            .catch((err) => {
                console.error('Failed to fetch config:', err)
                setAccessCodeRequired(false)
            })
    }, [])

    // Handle user input
    const handleSubmit = async (input: string) => {
        if (!input.trim()) return

        await append({
            role: 'user',
            content: input
        })
    }

    // ... rest of the component

    return (
        <div className={/* ... */}>
            {/* Chat UI */}
            <ChatInput
                onSubmit={handleSubmit}
                disabled={isLoading}
            />

            {/* Message display */}
            {messages.map((msg) => (
                <ChatMessageDisplay
                    key={msg.id}
                    message={msg}
                />
            ))}

            {/* Error display */}
            {error && (
                <div className="error">{error.message}</div>
            )}
        </div>
    )
}
```

## 注意事项

### 1. 环境检测
- 组件会自动检测运行环境（Tauri 或 Web）
- 无需手动判断或切换模式
- 两种环境使用相同的 API

### 2. 工具调用格式差异

**Tauri 模式**:
```typescript
{
    name: "display_diagram",
    arguments: '{"xml":"<mxCell...>"}'  // JSON string
}
```

**Web 模式 (Vercel AI SDK)**:
```typescript
{
    toolName: "display_diagram",
    toolCallId: "call_xxx",
    input: { xml: "<mxCell...>" }  // JavaScript object
}
```

`useUnifiedChat` 会自动处理这些差异。

### 3. 消息格式
- 简单文本消息：`{ role, content }`
- 多部分消息：`{ role, parts: [{ type, ...}] }`
- 两种格式在两个环境中都支持

### 4. 错误处理
```typescript
// 统一的错误处理
if (error) {
    console.error('Chat error:', error.message)
    // 显示错误信息给用户
}
```

### 5. 性能优化
- 两个 hooks 都会无条件调用（React 规则）
- 但只有当前环境的实现会真正工作
- 对性能影响极小（未使用的 hook 不会执行网络请求）

## 测试清单

迁移完成后，测试以下功能：

- [ ] 基本对话功能
- [ ] 工具调用 (display_diagram)
- [ ] 工具调用 (edit_diagram)
- [ ] 工具调用 (append_diagram)
- [ ] 图片上传
- [ ] 错误处理
- [ ] 配置加载
- [ ] 访问码验证（仅 Web 模式）
- [ ] 流式响应
- [ ] 消息历史

## 调试技巧

### 1. 环境检测
```typescript
import { getEnvironment, logEnvironment } from '@/lib/environment'

// 在组件中
useEffect(() => {
    logEnvironment()
}, [])
```

### 2. 工具调用调试
```typescript
async onToolCall(toolCall) {
    console.log('[Tool Call]', {
        name: toolCall.name,
        arguments: toolCall.arguments
    })

    // 处理工具调用...
}
```

### 3. 消息调试
```typescript
useEffect(() => {
    console.log('[Messages]', messages)
}, [messages])
```

---

**创建日期**: 2024-12-16
**状态**: 📝 参考文档
**适用版本**: Rust Static 分支
