// Prevents additional console window on Windows in release
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use tauri_plugin_dialog::DialogExt;
use tauri_plugin_updater::UpdaterExt;
use tauri::Emitter;
use std::env;
use std::fs;
use serde::{Deserialize, Serialize};
use llm::{
    builder::{LLMBackend, LLMBuilder, FunctionBuilder, ParamBuilder},
    chat::{ChatMessage as LlmChatMessage, ImageMime},
};
use futures::StreamExt;
use uuid::Uuid;
use base64::{Engine as _, engine::general_purpose};

// ============================================================================
// 数据结构定义
// ============================================================================

#[derive(Debug, Serialize, Deserialize)]
struct AppConfig {
    ai_provider: String,
    ai_model: String,
    // 其他配置字段根据需要添加
}

// 消息内容的一部分（可以是文本或文件）
#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(tag = "type")]
enum MessagePart {
    #[serde(rename = "text")]
    Text { text: String },
    #[serde(rename = "file")]
    File {
        #[serde(rename = "mimeType")]
        mime_type: String,
        url: String  // data URL format: data:image/png;base64,...
    },
}

#[derive(Debug, Serialize, Deserialize, Clone)]
struct ChatMessage {
    role: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    content: Option<String>,  // 简单文本消息
    #[serde(skip_serializing_if = "Option::is_none")]
    parts: Option<Vec<MessagePart>>,  // 多部分消息（文本+图片）
}

impl ChatMessage {
    /// 将前端消息转换为 llm 库的 ChatMessage
    fn to_llm_messages(&self) -> Result<Vec<LlmChatMessage>, String> {
        let mut messages = Vec::new();

        // 处理简单的文本消息
        if let Some(content) = &self.content {
            let llm_msg = match self.role.as_str() {
                "user" => LlmChatMessage::user().content(content).build(),
                "assistant" => LlmChatMessage::assistant().content(content).build(),
                "system" => LlmChatMessage::user().content(&format!("[System] {}", content)).build(),
                _ => return Err(format!("Unknown role: {}", self.role)),
            };
            messages.push(llm_msg);
            return Ok(messages);
        }

        // 处理多部分消息
        if let Some(parts) = &self.parts {
            for part in parts {
                match part {
                    MessagePart::Text { text } => {
                        let llm_msg = match self.role.as_str() {
                            "user" => LlmChatMessage::user().content(text).build(),
                            "assistant" => LlmChatMessage::assistant().content(text).build(),
                            "system" => LlmChatMessage::user().content(&format!("[System] {}", text)).build(),
                            _ => return Err(format!("Unknown role: {}", self.role)),
                        };
                        messages.push(llm_msg);
                    }
                    MessagePart::File { mime_type, url } => {
                        // 解析 data URL
                        if let Some(base64_data) = url.strip_prefix("data:") {
                            // 格式: data:image/png;base64,<data>
                            if let Some((_, data)) = base64_data.split_once(";base64,") {
                                // 解码 base64
                                let bytes = general_purpose::STANDARD
                                    .decode(data)
                                    .map_err(|e| format!("Failed to decode base64: {}", e))?;

                                // 确定图片类型
                                let image_mime = match mime_type.as_str() {
                                    "image/jpeg" | "image/jpg" => ImageMime::JPEG,
                                    "image/png" => ImageMime::PNG,
                                    "image/gif" => ImageMime::GIF,
                                    "image/webp" => ImageMime::WEBP,
                                    _ => return Err(format!("Unsupported image type: {}", mime_type)),
                                };

                                let llm_msg = match self.role.as_str() {
                                    "user" => LlmChatMessage::user()
                                        .image(image_mime, bytes)
                                        .build(),
                                    _ => return Err("Images are only supported in user messages".to_string()),
                                };
                                messages.push(llm_msg);
                            } else {
                                return Err("Invalid data URL format".to_string());
                            }
                        } else {
                            return Err("Only data URLs are supported for images".to_string());
                        }
                    }
                }
            }
            return Ok(messages);
        }

        Err("Message has neither content nor parts".to_string())
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct ChatRequest {
    messages: Vec<ChatMessage>,
    model: Option<String>,
    provider: Option<String>,
    temperature: Option<f32>,
    max_tokens: Option<u32>,
}

#[derive(Debug, Serialize, Deserialize)]
struct ChatResponse {
    content: String,
    usage: Option<TokenUsage>,
    success: bool,
    error: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct TokenUsage {
    prompt_tokens: u32,
    completion_tokens: u32,
    total_tokens: u32,
}

// ============================================================================
// Tauri Commands - 配置管理
// ============================================================================

#[tauri::command]
fn get_config() -> Result<AppConfig, String> {
    // 读取环境变量
    dotenv::dotenv().ok();

    let ai_provider = env::var("AI_PROVIDER").unwrap_or_else(|_| "openai".to_string());
    let ai_model = env::var("AI_MODEL").unwrap_or_else(|_| "gpt-4".to_string());

    Ok(AppConfig {
        ai_provider,
        ai_model,
    })
}

// ============================================================================
// Tauri Commands - 访问控制
// ============================================================================

#[tauri::command]
fn verify_access_code(code: String) -> Result<bool, String> {
    // 读取环境变量中的访问码列表
    dotenv::dotenv().ok();

    let access_codes = env::var("ACCESS_CODE_LIST")
        .unwrap_or_default()
        .split(',')
        .map(|s| s.trim().to_string())
        .collect::<Vec<String>>();

    // 如果没有配置访问码，允许所有访问
    if access_codes.is_empty() || access_codes[0].is_empty() {
        return Ok(true);
    }

    // 验证访问码
    Ok(access_codes.contains(&code))
}

// ============================================================================
// Tauri Commands - AI 对话
// ============================================================================

/// 简单的 AI 对话命令（不支持流式，用于测试）
#[tauri::command]
async fn chat_simple(request: ChatRequest) -> Result<ChatResponse, String> {
    // 加载环境变量
    dotenv::dotenv().ok();

    // 确定 provider
    let provider_str = request.provider
        .or_else(|| env::var("AI_PROVIDER").ok())
        .unwrap_or_else(|| "openai".to_string());

    let backend = match provider_str.to_lowercase().as_str() {
        "openai" => LLMBackend::OpenAI,
        "anthropic" | "claude" => LLMBackend::Anthropic,
        "google" | "gemini" => LLMBackend::Google,
        "ollama" => LLMBackend::Ollama,
        "deepseek" => LLMBackend::DeepSeek,
        "groq" => LLMBackend::Groq,
        "xai" => LLMBackend::XAI,
        "phind" => LLMBackend::Phind,
        _ => return Err(format!("Unsupported AI provider: {}", provider_str)),
    };

    // 获取 API key
    let api_key_env = format!("{}_API_KEY", provider_str.to_uppercase());
    let api_key = env::var(&api_key_env)
        .map_err(|_| format!("API key not found for provider: {}", provider_str))?;

    // 确定 model
    let model = request.model
        .or_else(|| env::var("AI_MODEL").ok())
        .unwrap_or_else(|| match backend {
            LLMBackend::OpenAI => "gpt-4".to_string(),
            LLMBackend::Anthropic => "claude-3-sonnet-20240229".to_string(),
            LLMBackend::Google => "gemini-pro".to_string(),
            LLMBackend::Ollama => "llama3".to_string(),
            _ => "default".to_string(),
        });

    // 构建 LLM 客户端
    let mut builder = LLMBuilder::new()
        .backend(backend)
        .api_key(api_key)
        .model(&model);

    if let Some(temp) = request.temperature {
        builder = builder.temperature(temp);
    }

    if let Some(max_tokens) = request.max_tokens {
        builder = builder.max_tokens(max_tokens);
    }

    let llm = builder.build()
        .map_err(|e| format!("Failed to build LLM: {}", e))?;

    // 转换消息格式
    let mut llm_messages: Vec<LlmChatMessage> = Vec::new();
    for msg in request.messages {
        let converted_msgs = msg.to_llm_messages()
            .map_err(|e| format!("Failed to convert message: {}", e))?;
        llm_messages.extend(converted_msgs);
    }

    // 发送请求
    match llm.chat(&llm_messages).await {
        Ok(response) => {
            let text = response.text().unwrap_or("".to_string());
            let usage = response.usage().map(|u| TokenUsage {
                prompt_tokens: u.prompt_tokens as u32,
                completion_tokens: u.completion_tokens as u32,
                total_tokens: (u.prompt_tokens + u.completion_tokens) as u32,
            });

            Ok(ChatResponse {
                content: text,
                usage,
                success: true,
                error: None,
            })
        }
        Err(e) => {
            Ok(ChatResponse {
                content: String::new(),
                usage: None,
                success: false,
                error: Some(format!("Chat error: {}", e)),
            })
        }
    }
}

/// 定义图表工具（用于 function calling）
fn add_diagram_tools_to_builder(builder: LLMBuilder) -> LLMBuilder {
    builder
        // display_diagram 工具
        .function(
            FunctionBuilder::new("display_diagram")
                .description(
                    "Display a diagram on draw.io. Pass ONLY the mxCell elements - wrapper tags and root cells are added automatically.\n\
                    VALIDATION RULES:\n\
                    1. Generate ONLY mxCell elements - NO wrapper tags\n\
                    2. Do NOT include root cells (id=\"0\" or id=\"1\")\n\
                    3. All mxCell elements must be siblings - never nested\n\
                    4. Every mxCell needs a unique id (start from \"2\")\n\
                    5. Every mxCell needs a valid parent attribute (use \"1\" for top-level)\n\
                    6. Escape special chars in values"
                )
                .param(
                    ParamBuilder::new("xml")
                        .type_of("string")
                        .description("The diagram XML content (mxCell elements only)")
                )
                .required(vec!["xml".to_string()])
        )
        // edit_diagram 工具
        .function(
            FunctionBuilder::new("edit_diagram")
                .description(
                    "Edit specific parts of the current diagram by replacing exact line matches.\n\
                    CRITICAL: Copy-paste the EXACT search pattern from current XML.\n\
                    Keep edits concise - only include lines that are changing."
                )
                .param(
                    ParamBuilder::new("edits")
                        .type_of("array")
                        .description("Array of search/replace pairs to apply sequentially")
                )
                .required(vec!["edits".to_string()])
        )
        // append_diagram 工具
        .function(
            FunctionBuilder::new("append_diagram")
                .description(
                    "Continue generating diagram XML when previous display_diagram output was truncated.\n\
                    WHEN TO USE: Only call this after display_diagram was truncated.\n\
                    Continue from EXACTLY where previous output stopped."
                )
                .param(
                    ParamBuilder::new("xml")
                        .type_of("string")
                        .description("Continuation XML fragment to append (NO wrapper tags)")
                )
                .required(vec!["xml".to_string()])
        )
}

/// 流式 AI 对话命令（带工具调用支持）- 返回 session_id，通过 Tauri Events 发送流式响应
#[tauri::command]
async fn chat_stream_with_tools(
    request: ChatRequest,
    enable_tools: bool,
    window: tauri::Window,
) -> Result<String, String> {
    // 生成唯一的 session ID
    let session_id = Uuid::new_v4().to_string();
    let session_id_clone = session_id.clone();

    // 在后台任务中处理流式响应
    tokio::spawn(async move {
        // 加载环境变量
        dotenv::dotenv().ok();

        // 确定 provider
        let provider_str = request.provider
            .or_else(|| env::var("AI_PROVIDER").ok())
            .unwrap_or_else(|| "openai".to_string());

        let backend = match provider_str.to_lowercase().as_str() {
            "openai" => LLMBackend::OpenAI,
            "anthropic" | "claude" => LLMBackend::Anthropic,
            "google" | "gemini" => LLMBackend::Google,
            "ollama" => LLMBackend::Ollama,
            "deepseek" => LLMBackend::DeepSeek,
            "groq" => LLMBackend::Groq,
            "xai" => LLMBackend::XAI,
            "phind" => LLMBackend::Phind,
            _ => {
                let _ = window.emit(&format!("chat-error-{}", session_id_clone),
                    format!("Unsupported AI provider: {}", provider_str));
                return;
            }
        };

        // 获取 API key
        let api_key_env = format!("{}_API_KEY", provider_str.to_uppercase());
        let api_key = match env::var(&api_key_env) {
            Ok(key) => key,
            Err(_) => {
                let _ = window.emit(&format!("chat-error-{}", session_id_clone),
                    format!("API key not found for provider: {}", provider_str));
                return;
            }
        };

        // 确定 model
        let model = request.model
            .or_else(|| env::var("AI_MODEL").ok())
            .unwrap_or_else(|| match backend {
                LLMBackend::OpenAI => "gpt-4".to_string(),
                LLMBackend::Anthropic => "claude-3-sonnet-20240229".to_string(),
                LLMBackend::Google => "gemini-pro".to_string(),
                LLMBackend::Ollama => "llama3".to_string(),
                _ => "default".to_string(),
            });

        // 构建 LLM 客户端
        let mut builder = LLMBuilder::new()
            .backend(backend)
            .api_key(api_key)
            .model(&model);

        if let Some(temp) = request.temperature {
            builder = builder.temperature(temp);
        }

        if let Some(max_tokens) = request.max_tokens {
            builder = builder.max_tokens(max_tokens);
        }

        // 如果启用工具，添加图表工具
        if enable_tools {
            builder = add_diagram_tools_to_builder(builder);
        }

        let llm = match builder.build() {
            Ok(llm) => llm,
            Err(e) => {
                let _ = window.emit(&format!("chat-error-{}", session_id_clone),
                    format!("Failed to build LLM: {}", e));
                return;
            }
        };

        // 转换消息格式
        let mut llm_messages: Vec<LlmChatMessage> = Vec::new();
        for msg in request.messages {
            match msg.to_llm_messages() {
                Ok(converted_msgs) => llm_messages.extend(converted_msgs),
                Err(e) => {
                    let _ = window.emit(&format!("chat-error-{}", session_id_clone),
                        format!("Failed to convert message: {}", e));
                    return;
                }
            }
        }

        // 发送开始事件
        let _ = window.emit(&format!("chat-start-{}", session_id_clone), ());

        // 根据是否启用工具，使用不同的处理方式
        if enable_tools {
            // 使用 chat() 处理（工具已经在builder中配置）
            match llm.chat(&llm_messages).await {
                Ok(response) => {
                    // 检查是否有工具调用
                    if let Some(tool_calls) = response.tool_calls() {
                        for tool_call in tool_calls {
                            // 发送工具调用事件
                            let tool_event = serde_json::json!({
                                "name": tool_call.function.name,
                                "arguments": tool_call.function.arguments,
                            });
                            let _ = window.emit(
                                &format!("chat-tool-call-{}", session_id_clone),
                                tool_event
                            );
                        }
                    }

                    // 发送文本响应
                    if let Some(text) = response.text() {
                        let _ = window.emit(
                            &format!("chat-token-{}", session_id_clone),
                            text
                        );
                    }

                    let _ = window.emit(&format!("chat-complete-{}", session_id_clone), ());
                }
                Err(e) => {
                    let _ = window.emit(
                        &format!("chat-error-{}", session_id_clone),
                        format!("Chat error: {}", e)
                    );
                }
            }
        } else {
            // 不使用工具的普通流式请求
            match llm.chat_stream(&llm_messages).await {
                Ok(mut stream) => {
                    while let Some(result) = stream.next().await {
                        match result {
                            Ok(token) => {
                                let _ = window.emit(
                                    &format!("chat-token-{}", session_id_clone),
                                    token
                                );
                            }
                            Err(e) => {
                                let _ = window.emit(
                                    &format!("chat-error-{}", session_id_clone),
                                    format!("Stream error: {}", e)
                                );
                                return;
                            }
                        }
                    }

                    let _ = window.emit(&format!("chat-complete-{}", session_id_clone), ());
                }
                Err(e) => {
                    let _ = window.emit(
                        &format!("chat-error-{}", session_id_clone),
                        format!("Chat error: {}", e)
                    );
                }
            }
        }
    });

    Ok(session_id)
}

/// 流式 AI 对话命令（简化版，不支持工具）- 返回 session_id，通过 Tauri Events 发送流式响应
#[tauri::command]
async fn chat_stream(
    request: ChatRequest,
    window: tauri::Window,
) -> Result<String, String> {
    // 生成唯一的 session ID
    let session_id = Uuid::new_v4().to_string();
    let session_id_clone = session_id.clone();

    // 在后台任务中处理流式响应
    tokio::spawn(async move {
        // 加载环境变量
        dotenv::dotenv().ok();

        // 确定 provider
        let provider_str = request.provider
            .or_else(|| env::var("AI_PROVIDER").ok())
            .unwrap_or_else(|| "openai".to_string());

        let backend = match provider_str.to_lowercase().as_str() {
            "openai" => LLMBackend::OpenAI,
            "anthropic" | "claude" => LLMBackend::Anthropic,
            "google" | "gemini" => LLMBackend::Google,
            "ollama" => LLMBackend::Ollama,
            "deepseek" => LLMBackend::DeepSeek,
            "groq" => LLMBackend::Groq,
            "xai" => LLMBackend::XAI,
            "phind" => LLMBackend::Phind,
            _ => {
                let _ = window.emit(&format!("chat-error-{}", session_id_clone),
                    format!("Unsupported AI provider: {}", provider_str));
                return;
            }
        };

        // 获取 API key
        let api_key_env = format!("{}_API_KEY", provider_str.to_uppercase());
        let api_key = match env::var(&api_key_env) {
            Ok(key) => key,
            Err(_) => {
                let _ = window.emit(&format!("chat-error-{}", session_id_clone),
                    format!("API key not found for provider: {}", provider_str));
                return;
            }
        };

        // 确定 model
        let model = request.model
            .or_else(|| env::var("AI_MODEL").ok())
            .unwrap_or_else(|| match backend {
                LLMBackend::OpenAI => "gpt-4".to_string(),
                LLMBackend::Anthropic => "claude-3-sonnet-20240229".to_string(),
                LLMBackend::Google => "gemini-pro".to_string(),
                LLMBackend::Ollama => "llama3".to_string(),
                _ => "default".to_string(),
            });

        // 构建 LLM 客户端
        let mut builder = LLMBuilder::new()
            .backend(backend)
            .api_key(api_key)
            .model(&model);

        if let Some(temp) = request.temperature {
            builder = builder.temperature(temp);
        }

        if let Some(max_tokens) = request.max_tokens {
            builder = builder.max_tokens(max_tokens);
        }

        let llm = match builder.build() {
            Ok(llm) => llm,
            Err(e) => {
                let _ = window.emit(&format!("chat-error-{}", session_id_clone),
                    format!("Failed to build LLM: {}", e));
                return;
            }
        };

        // 转换消息格式
        let mut llm_messages: Vec<LlmChatMessage> = Vec::new();
        for msg in request.messages {
            match msg.to_llm_messages() {
                Ok(converted_msgs) => llm_messages.extend(converted_msgs),
                Err(e) => {
                    let _ = window.emit(&format!("chat-error-{}", session_id_clone),
                        format!("Failed to convert message: {}", e));
                    return;
                }
            }
        }

        // 发送流式请求
        match llm.chat_stream(&llm_messages).await {
            Ok(mut stream) => {
                // 发送开始事件
                let _ = window.emit(&format!("chat-start-{}", session_id_clone), ());

                // 处理流式响应
                while let Some(result) = stream.next().await {
                    match result {
                        Ok(token) => {
                            // 发送每个 token
                            let _ = window.emit(
                                &format!("chat-token-{}", session_id_clone),
                                token
                            );
                        }
                        Err(e) => {
                            let _ = window.emit(
                                &format!("chat-error-{}", session_id_clone),
                                format!("Stream error: {}", e)
                            );
                            return;
                        }
                    }
                }

                // 发送完成事件
                let _ = window.emit(&format!("chat-complete-{}", session_id_clone), ());
            }
            Err(e) => {
                let _ = window.emit(
                    &format!("chat-error-{}", session_id_clone),
                    format!("Chat error: {}", e)
                );
            }
        }
    });

    Ok(session_id)
}

// ============================================================================
// Tauri Commands - 文件对话框（保留原有功能）
// ============================================================================

#[tauri::command]
async fn open_file_dialog(app: tauri::AppHandle) -> Result<Option<String>, String> {
    let file_path = app.dialog()
        .file()
        .add_filter("Diagram Files", &["xml", "drawio"])
        .add_filter("All Files", &["*"])
        .blocking_pick_file();

    match file_path {
        Some(path) => match path.as_path() {
            Some(p) => Ok(Some(p.to_string_lossy().to_string())),
            None => Ok(None),
        },
        None => Ok(None),
    }
}

#[tauri::command]
async fn save_file_dialog(app: tauri::AppHandle) -> Result<Option<String>, String> {
    let file_path = app.dialog()
        .file()
        .add_filter("Diagram Files", &["xml", "drawio"])
        .set_file_name("diagram.xml")
        .blocking_save_file();

    match file_path {
        Some(path) => match path.as_path() {
            Some(p) => Ok(Some(p.to_string_lossy().to_string())),
            None => Ok(None),
        },
        None => Ok(None),
    }
}

#[tauri::command]
fn read_file(file_path: String) -> Result<String, String> {
    use std::path::Path;

    let path = Path::new(&file_path);

    if !path.exists() {
        return Err("File does not exist".to_string());
    }

    if !path.is_file() {
        return Err("Path is not a file".to_string());
    }

    fs::read_to_string(path)
        .map_err(|e| format!("Failed to read file: {}", e))
}

#[tauri::command]
fn write_file(file_path: String, content: String) -> Result<(), String> {
    use std::path::Path;

    let path = Path::new(&file_path);

    if let Some(parent) = path.parent() {
        if let Err(e) = fs::create_dir_all(parent) {
            return Err(format!("Failed to create directory: {}", e));
        }
    }

    fs::write(path, content)
        .map_err(|e| format!("Failed to write file: {}", e))
}

// ============================================================================
// Tauri Commands - 更新检查（保留原有功能）
// ============================================================================

#[tauri::command]
async fn check_for_updates_command(app: tauri::AppHandle) -> Result<bool, String> {
    check_for_updates(app).await
}

async fn check_for_updates(app: tauri::AppHandle) -> Result<bool, String> {
    match app.updater() {
        Ok(updater) => {
            match updater.check().await {
                Ok(Some(_update)) => Ok(true),
                Ok(None) => Ok(false),
                Err(e) => Err(format!("Failed to check for updates: {}", e)),
            }
        }
        Err(e) => Err(format!("Failed to get updater: {}", e)),
    }
}

// ============================================================================
// 主函数
// ============================================================================

fn main() {
    // 加载环境变量
    dotenv::dotenv().ok();

    // 初始化日志
    env_logger::init();

    println!("=== Next AI Draw.io Starting (Rust Static Version) ===");
    println!("加载静态前端...");

    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            // 配置和访问控制
            get_config,
            verify_access_code,
            // AI 对话
            chat_simple,
            chat_stream,
            chat_stream_with_tools,
            // 文件操作
            open_file_dialog,
            save_file_dialog,
            read_file,
            write_file,
            // 更新检查
            check_for_updates_command,
        ])
        .setup(|app| {
            println!("应用初始化完成");
            println!("前端地址: {}", app.config().build.dev_url.as_ref().map(|u| u.to_string()).unwrap_or_else(|| "static".to_string()));
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");

    println!("Application exited normally");
}
