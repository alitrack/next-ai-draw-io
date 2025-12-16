import type { NextConfig } from "next"

const nextConfig: NextConfig = {
    /* config options here */
    // 静态导出模式 - 用于Tauri桌面应用（完全Rust后端）
    output: "export",

    // 禁用图片优化（静态导出要求）
    images: {
        unoptimized: true,
    },

    // 添加尾部斜杠以支持静态文件服务
    trailingSlash: true,

    // Disable font optimization to avoid network issues during build
    experimental: {
        optimizeCss: false,
    },
}

export default nextConfig
