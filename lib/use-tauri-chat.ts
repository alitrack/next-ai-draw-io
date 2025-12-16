import { useCallback, useEffect, useRef, useState } from "react"
import {
    type TauriChatMessage,
    type TauriChatOptions,
    TauriChatTransport,
    type TauriToolCall,
} from "./tauri-transport"

export interface Message {
    id: string
    role: "user" | "assistant" | "system"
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
    const currentAssistantMessageRef = useRef<string>("")

    // Cleanup on unmount
    useEffect(() => {
        return () => {
            transportRef.current.cleanup()
        }
    }, [])

    const append = useCallback(
        async (message: TauriChatMessage) => {
            // Add user message to state
            const userMessage: Message = {
                id: Date.now().toString(),
                role: message.role,
                content:
                    message.content ||
                    message.parts?.find((p) => p.type === "text")?.text ||
                    "",
            }
            setMessages((prev) => [...prev, userMessage])

            // Create assistant message placeholder
            const assistantMessageId = (Date.now() + 1).toString()
            const assistantMessage: Message = {
                id: assistantMessageId,
                role: "assistant",
                content: "",
                toolCalls: [],
            }
            setMessages((prev) => [...prev, assistantMessage])

            setIsLoading(true)
            setError(null)
            currentAssistantMessageRef.current = ""

            try {
                await transportRef.current.sendMessage(
                    [
                        ...messages.map((m) => ({
                            role: m.role,
                            content: m.content,
                        })),
                        message,
                    ],
                    options,
                    {
                        onStart: () => {
                            console.log("[Tauri Chat] Chat started")
                        },
                        onToken: (token) => {
                            currentAssistantMessageRef.current += token
                            setMessages((prev) =>
                                prev.map((msg) =>
                                    msg.id === assistantMessageId
                                        ? {
                                              ...msg,
                                              content:
                                                  currentAssistantMessageRef.current,
                                          }
                                        : msg,
                                ),
                            )
                        },
                        onToolCall: async (toolCall) => {
                            console.log("[Tauri Chat] Tool call:", toolCall)

                            // Add tool call to message
                            setMessages((prev) =>
                                prev.map((msg) =>
                                    msg.id === assistantMessageId
                                        ? {
                                              ...msg,
                                              toolCalls: [
                                                  ...(msg.toolCalls || []),
                                                  toolCall,
                                              ],
                                          }
                                        : msg,
                                ),
                            )

                            // Handle tool call
                            if (options.onToolCall) {
                                try {
                                    const result =
                                        await options.onToolCall(toolCall)
                                    console.log(
                                        "[Tauri Chat] Tool call result:",
                                        result,
                                    )
                                } catch (err) {
                                    console.error(
                                        "[Tauri Chat] Tool call error:",
                                        err,
                                    )
                                }
                            }
                        },
                        onComplete: () => {
                            console.log("[Tauri Chat] Chat completed")
                            setIsLoading(false)
                        },
                        onError: (errorMsg) => {
                            console.error("[Tauri Chat] Chat error:", errorMsg)
                            setError(new Error(errorMsg))
                            setIsLoading(false)
                        },
                    },
                )
            } catch (err) {
                console.error("[Tauri Chat] Exception:", err)
                setError(err instanceof Error ? err : new Error(String(err)))
                setIsLoading(false)
            }
        },
        [messages, options],
    )

    return {
        messages,
        append,
        isLoading,
        error,
        setMessages,
    }
}
