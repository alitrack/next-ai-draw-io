import { invoke } from "@tauri-apps/api/core"
import { listen, type UnlistenFn } from "@tauri-apps/api/event"

export interface TauriChatOptions {
    provider?: string
    model?: string
    temperature?: number
    maxTokens?: number
    enableTools?: boolean
}

export interface TauriChatMessage {
    role: "user" | "assistant" | "system"
    content?: string
    parts?: Array<{
        type: "text" | "file"
        text?: string
        mimeType?: string
        url?: string
    }>
}

export interface TauriToolCall {
    name: string
    arguments: string // JSON string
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
        },
    ): Promise<void> {
        // Clean up previous listeners
        await this.cleanup()

        try {
            // 调用 Rust 命令
            const command = options.enableTools
                ? "chat_stream_with_tools"
                : "chat_stream"
            this.sessionId = await invoke<string>(command, {
                request: {
                    messages,
                    model: options.model,
                    provider: options.provider,
                    temperature: options.temperature,
                    maxTokens: options.maxTokens,
                },
                ...(options.enableTools && { enableTools: true }),
            })

            // 设置事件监听
            const sessionId = this.sessionId

            // Start event
            this.unlisteners.push(
                await listen(`chat-start-${sessionId}`, () => {
                    callbacks.onStart?.()
                }),
            )

            // Token events
            this.unlisteners.push(
                await listen<string>(`chat-token-${sessionId}`, (event) => {
                    callbacks.onToken?.(event.payload)
                }),
            )

            // Tool call events (if enabled)
            if (options.enableTools) {
                this.unlisteners.push(
                    await listen<TauriToolCall>(
                        `chat-tool-call-${sessionId}`,
                        (event) => {
                            callbacks.onToolCall?.(event.payload)
                        },
                    ),
                )
            }

            // Complete event
            this.unlisteners.push(
                await listen(`chat-complete-${sessionId}`, () => {
                    callbacks.onComplete?.()
                }),
            )

            // Error event
            this.unlisteners.push(
                await listen<string>(`chat-error-${sessionId}`, (event) => {
                    callbacks.onError?.(event.payload)
                }),
            )
        } catch (error) {
            callbacks.onError?.(
                error instanceof Error ? error.message : String(error),
            )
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
