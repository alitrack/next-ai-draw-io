/**
 * Unified chat hook that works in both Tauri and Web environments
 * Automatically detects the environment and uses the appropriate implementation
 */

import { useChat as useWebChat } from "@ai-sdk/react"
import { DefaultChatTransport } from "ai"
import { isTauri } from "./environment"
import { type UseTauriChatOptions, useTauriChat } from "./use-tauri-chat"

export type { TauriChatMessage, TauriToolCall } from "./tauri-transport"
// Re-export types for convenience
export type { Message } from "./use-tauri-chat"

interface UnifiedChatOptions extends UseTauriChatOptions {
    // Add any web-specific options here if needed
}

/**
 * Unified chat hook that automatically uses Tauri or Web implementation
 * based on the current environment
 */
export function useUnifiedChat(options: UnifiedChatOptions = {}) {
    const inTauri = isTauri()

    // Call both hooks unconditionally (React hooks rule)
    const tauriChat = useTauriChat(options)

    const webChat = useWebChat({
        transport: new DefaultChatTransport({
            api: "/api/chat",
        }),
        async onToolCall({ toolCall }) {
            // Convert Vercel AI SDK tool call format to our unified format
            if (options.onToolCall) {
                const unifiedToolCall = {
                    name: toolCall.toolName,
                    arguments: JSON.stringify(toolCall.input),
                }
                await options.onToolCall(unifiedToolCall)
            }
        },
    })

    // Use Tauri implementation
    if (inTauri) {
        console.log("[Unified Chat] Using Tauri implementation")
        return tauriChat
    }

    // Use Web implementation (Vercel AI SDK)
    console.log("[Unified Chat] Using Web implementation")

    // Adapt web chat interface to match Tauri interface
    return {
        messages: webChat.messages.map((msg) => ({
            id: msg.id,
            role: msg.role as "user" | "assistant" | "system",
            content: msg.content,
            toolCalls: [], // Web implementation handles tool calls differently
        })),
        append: async (message: any) => {
            // Convert to Vercel AI SDK format
            await webChat.sendMessage({
                role: message.role,
                content:
                    message.content ||
                    message.parts?.find((p: any) => p.type === "text")?.text ||
                    "",
            })
        },
        isLoading: webChat.status === "in_progress",
        error: webChat.error,
        setMessages: webChat.setMessages as any,
    }
}

/**
 * Unified config fetch that works in both environments
 */
export async function fetchConfig(): Promise<{
    ai_provider?: string
    ai_model?: string
    accessCodeRequired?: boolean
    dailyRequestLimit?: number
    dailyTokenLimit?: number
    tpmLimit?: number
}> {
    if (isTauri()) {
        const { invoke } = await import("@tauri-apps/api/core")
        try {
            const config = await invoke<{
                ai_provider: string
                ai_model: string
            }>("get_config")

            return {
                ai_provider: config.ai_provider,
                ai_model: config.ai_model,
                accessCodeRequired: false, // Tauri doesn't use access codes
                dailyRequestLimit: 0,
                dailyTokenLimit: 0,
                tpmLimit: 0,
            }
        } catch (error) {
            console.error("[Unified Config] Tauri config fetch failed:", error)
            throw error
        }
    } else {
        // Web mode - use existing API
        const res = await fetch("/api/config")
        if (!res.ok) {
            throw new Error("Failed to fetch config")
        }
        return res.json()
    }
}

/**
 * Unified access code verification
 */
export async function verifyAccessCode(code: string): Promise<boolean> {
    if (isTauri()) {
        // Tauri doesn't use access codes
        return true
    } else {
        // Web mode - use existing API
        const res = await fetch("/api/verify-access-code", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ code }),
        })
        return res.ok
    }
}
