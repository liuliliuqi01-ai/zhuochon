/**
 * Simplified AI Chat for Desktop Pet
 * Supports OpenAI-compatible APIs (Grok, Claude proxy, Deepseek, etc.)
 */
class AIChatClient {
    constructor() {
        this.apiKey = '';
        this.baseURL = 'https://openrouter.ai/api/v1';
        this.modelName = 'x-ai/grok-4.1-fast';
        this.useClaw = true;
        this.clawPermissionMode = 'workspace-write';
        this.clawTimeoutMs = 120000;
        this.conversationHistory = [];
        this.maxHistoryPairs = 3;
        this.isLoading = false;
        this.maxTokensMultiplier = 1.0;
        this.lastClawMeta = null;
    }

    async init() {
        await this.loadConfig();
        console.log('[AIChatClient] Initialized:', this.baseURL, this.modelName);
    }

    async loadConfig() {
        try {
            if (window.electronAPI && window.electronAPI.loadConfig) {
                const config = await window.electronAPI.loadConfig();
                if (config.apiKey) this.apiKey = config.apiKey;
                if (config.baseURL) this.baseURL = config.baseURL;
                if (config.modelName) this.modelName = config.modelName;
                if (config.maxTokensMultiplier) this.maxTokensMultiplier = Math.min(4.0, Math.max(0.5, config.maxTokensMultiplier));
                if (config.claw?.enabled !== undefined) this.useClaw = !!config.claw.enabled;
                if (config.claw?.permissionMode) this.clawPermissionMode = config.claw.permissionMode;
                if (config.claw?.timeoutMs) this.clawTimeoutMs = Math.max(5000, config.claw.timeoutMs);
            }
        } catch (e) {
            console.warn('[AIChatClient] Failed to load config:', e);
        }
    }

    saveConfig(config) {
        if (config.apiKey !== undefined) this.apiKey = config.apiKey;
        if (config.baseURL !== undefined) this.baseURL = config.baseURL;
        if (config.modelName !== undefined) this.modelName = config.modelName;
        if (config.maxTokensMultiplier !== undefined) this.maxTokensMultiplier = Math.min(4.0, Math.max(0.5, config.maxTokensMultiplier));
        if (config.claw?.enabled !== undefined) this.useClaw = !!config.claw.enabled;
        if (config.claw?.permissionMode) this.clawPermissionMode = config.claw.permissionMode;
        if (config.claw?.timeoutMs) this.clawTimeoutMs = Math.max(5000, config.claw.timeoutMs);
        if (window.electronAPI && window.electronAPI.saveConfig) {
            window.electronAPI.saveConfig({
                apiKey: this.apiKey,
                baseURL: this.baseURL,
                modelName: this.modelName,
                maxTokensMultiplier: this.maxTokensMultiplier,
                claw: {
                    enabled: this.useClaw,
                    permissionMode: this.clawPermissionMode,
                    timeoutMs: this.clawTimeoutMs
                }
            });
        }
    }

    getConfig() {
        return {
            apiKey: this.apiKey,
            baseURL: this.baseURL,
            modelName: this.modelName,
            maxTokensMultiplier: this.maxTokensMultiplier,
            claw: {
                enabled: this.useClaw,
                permissionMode: this.clawPermissionMode,
                timeoutMs: this.clawTimeoutMs
            }
        };
    }

    isConfigured() {
        if (this.useClaw) return true;
        return !!(this.apiKey && this.baseURL && this.modelName);
    }

    /**
     * Send messages directly to the API (for vision/screenshot requests)
     * @param {Array} messages - Full messages array [{role, content}]
     * @returns {string} AI response text
     */
    async callAPI(messages) {
        let clawError = null;
        if (this.useClaw && window.electronAPI?.clawSendMessage) {
            const promptText = this.flattenMessages(messages);
            const clawResult = await window.electronAPI.clawSendMessage(promptText, {
                timeoutMs: this.clawTimeoutMs,
                permissionMode: this.clawPermissionMode
            });

            if (clawResult?.ok) {
                this.lastClawMeta = {
                    toolUses: clawResult.toolUses || [],
                    toolResults: clawResult.toolResults || [],
                    usage: clawResult.usage || null,
                    elapsedMs: clawResult.elapsedMs || 0
                };
                return this.cleanResponse(clawResult.text || '');
            }
            clawError = clawResult?.error || 'Claw request failed';
            console.warn('[AIChatClient] Claw failed, fallback to API:', clawResult?.error || 'unknown');
        }

        if (clawError && !(this.apiKey && this.baseURL && this.modelName)) {
            throw new Error(`Claw unavailable: ${clawError}`);
        }

        if (!this.isConfigured()) throw new Error('API not configured');

        const controller = new AbortController();
        const timeoutId = setTimeout(() => controller.abort(), 120000);

        try {
            const maxTokens = Math.round(2048 * this.maxTokensMultiplier);
            console.log(`[AIChatClient] Requesting with max_tokens: ${maxTokens}`);
            const response = await fetch(`${this.baseURL}/chat/completions`, {
                method: 'POST',
                headers: {
                    'Content-Type': 'application/json',
                    'Authorization': `Bearer ${this.apiKey}`
                },
                body: JSON.stringify({
                    model: this.modelName,
                    messages: messages,
                    max_tokens: maxTokens,
                    temperature: 0.86
                }),
                signal: controller.signal
            });

            clearTimeout(timeoutId);

            if (!response.ok) {
                const errorText = await response.text();
                throw new Error(`API error ${response.status}: ${errorText}`);
            }

            const contentType = response.headers.get('content-type') || '';
            if (!contentType.includes('application/json')) {
                const bodyText = await response.text();
                throw new Error(`Server returned non-JSON (${response.status}): ${bodyText.slice(0, 200)}`);
            }
            const data = await response.json();
            if (!data.choices?.[0]?.message?.content) {
                throw new Error('Empty API response');
            }

            return this.cleanResponse(data.choices[0].message.content.trim());
        } catch (error) {
            clearTimeout(timeoutId);
            if (error.name === 'AbortError') throw new Error('API request timeout (120s)');
            throw error;
        }
    }

    cleanResponse(content) {
        if (!content) return content;
        return content
            .replace(/<think>[\s\S]*?<\/think>/gi, '')
            .replace(/<thinking>[\s\S]*?<\/thinking>/gi, '')
            .replace(/<think>[\s\S]*$/gi, '')
            .replace(/\n\s*\n\s*\n/g, '\n\n')
            .trim();
    }

    flattenMessages(messages) {
        return messages.map((m) => {
            if (typeof m.content === 'string') {
                return `${m.role.toUpperCase()}: ${m.content}`;
            }
            if (Array.isArray(m.content)) {
                const text = m.content
                    .filter((entry) => entry.type === 'text')
                    .map((entry) => entry.text)
                    .join(' ');
                const imageCount = m.content.filter((entry) => entry.type === 'image_url').length;
                const imageHint = imageCount > 0 ? ` [${imageCount} screenshot(s) attached in original context]` : '';
                return `${m.role.toUpperCase()}: ${text}${imageHint}`;
            }
            return `${m.role.toUpperCase()}: ${JSON.stringify(m.content)}`;
        }).join('\n\n');
    }

    async testConnection() {
        try {
            const response = await this.callAPI([
                { role: 'system', content: 'Reply OK.' },
                { role: 'user', content: 'test' }
            ]);
            return { success: true, response };
        } catch (error) {
            return { success: false, error: error.message };
        }
    }
}

window.AIChatClient = AIChatClient;
