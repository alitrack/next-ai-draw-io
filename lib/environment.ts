/**
 * Environment detection utilities
 * Determines whether the app is running in Tauri or web mode
 */

/**
 * Check if the app is running in Tauri environment
 * This checks for the presence of the Tauri API
 */
export function isTauri(): boolean {
    // Check if window.__TAURI__ exists (Tauri v2)
    if (typeof window !== "undefined" && "__TAURI__" in window) {
        return true
    }

    // Check if window.__TAURI_INTERNALS__ exists (alternative check)
    if (typeof window !== "undefined" && "__TAURI_INTERNALS__" in window) {
        return true
    }

    return false
}

/**
 * Check if the app is running in web mode (not Tauri)
 */
export function isWeb(): boolean {
    return !isTauri()
}

/**
 * Get the current environment name
 */
export function getEnvironment(): "tauri" | "web" {
    return isTauri() ? "tauri" : "web"
}

/**
 * Log environment information (useful for debugging)
 */
export function logEnvironment(): void {
    const env = getEnvironment()
    console.log(`[Environment] Running in ${env} mode`)

    if (isTauri()) {
        console.log("[Environment] Tauri API available")
    } else {
        console.log("[Environment] Using web API endpoints")
    }
}
