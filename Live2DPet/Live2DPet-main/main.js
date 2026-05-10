/**
 * main.js — Electron main process orchestrator.
 * All logic has been extracted into src/main/ modules.
 * This file wires them together and manages the app lifecycle.
 */
const { app, BrowserWindow, ipcMain, desktopCapturer, Menu, Tray, dialog, shell, powerMonitor } = require('electron');
const path = require('path');
const fs = require('fs');
const crypto = require('crypto');
const https = require('https');
const http = require('http');

const { AppContext } = require('./src/main/app-context');
const { createConfigManager } = require('./src/main/config-manager');
const { createI18nHelper } = require('./src/main/i18n-helper');
const { createTrayManager } = require('./src/main/tray-manager');
const { registerWindowHandlers } = require('./src/main/window-manager');
const { registerScreenCapture } = require('./src/main/screen-capture');
const { registerUtilityIPC } = require('./src/main/utility-ipc');
const { registerCharacterHandlers } = require('./src/main/character-manager');
const { registerEmotionIPC } = require('./src/main/emotion-ipc');
const { registerTTSIPC } = require('./src/main/tts-ipc');
const { registerEnhanceIPC } = require('./src/main/enhance-ipc');
const { registerDefaultAudioIPC } = require('./src/main/default-audio-ipc');
const { registerModelImport } = require('./src/main/model-import');
const { createPathUtils } = require('./src/utils/path-utils');
const { TTSService } = require('./src/core/tts-service');
const { TranslationService } = require('./src/core/translation-service');

// ========== Shared State ==========

const ctx = new AppContext();
const configManager = createConfigManager(app);
const { mt } = createI18nHelper(ctx);
const basePath = __dirname;

function resolveClawExecutable(clawConfig) {
    if (clawConfig && clawConfig.executablePath) return clawConfig.executablePath;
    const exeName = process.platform === 'win32' ? 'claw.exe' : 'claw';
    if (app.isPackaged) return path.join(process.resourcesPath, 'bin', exeName);
    return path.resolve(basePath, '..', 'Claw', 'rust', 'target', 'release', exeName);
}

function safeParseClawJson(rawText) {
    if (!rawText) return null;
    try { return JSON.parse(rawText.trim()); } catch {}
    const lines = rawText.split(/\r?\n/).map((line) => line.trim()).filter(Boolean);
    for (let i = lines.length - 1; i >= 0; i--) {
        try { return JSON.parse(lines[i]); } catch {}
    }
    return null;
}

function runClawCommand(executablePath, args, timeoutMs, env = process.env) {
    return new Promise((resolve, reject) => {
        const { spawn } = require('child_process');
        const child = spawn(executablePath, args, {
            stdio: ['ignore', 'pipe', 'pipe'],
            windowsHide: true,
            shell: false,
            env
        });
        let stdout = '';
        let stderr = '';
        let timedOut = false;
        const timer = setTimeout(() => {
            timedOut = true;
            child.kill();
        }, timeoutMs);
        child.stdout.on('data', (chunk) => { stdout += chunk.toString(); });
        child.stderr.on('data', (chunk) => { stderr += chunk.toString(); });
        child.on('error', (error) => {
            clearTimeout(timer);
            reject(error);
        });
        child.on('close', (code) => {
            clearTimeout(timer);
            if (timedOut) return reject(new Error(`Claw request timeout (${timeoutMs}ms)`));
            if (code !== 0) return reject(new Error((stderr || stdout || `Claw exited with code ${code}`).trim()));
            resolve({ stdout, stderr, code });
        });
    });
}

function registerClawIPC() {
    ipcMain.handle('claw-health-check', async () => {
        const config = await configManager.loadConfigFile();
        const clawConfig = config.claw || {};
        const executablePath = resolveClawExecutable(clawConfig);
        const exists = fs.existsSync(executablePath);
        if (!exists) return { ok: false, exists: false, executablePath, message: 'Claw executable not found' };
        try {
            const timeoutMs = Math.max(3000, clawConfig.timeoutMs || 20000);
            const result = await runClawCommand(executablePath, ['--version'], timeoutMs);
            return { ok: true, exists: true, executablePath, version: result.stdout.trim() || 'unknown', message: 'Claw is available' };
        } catch (error) {
            return { ok: false, exists: true, executablePath, message: error.message };
        }
    });

    ipcMain.handle('claw-send-message', async (_, payload = {}) => {
        const { prompt, options = {} } = payload || {};
        if (!prompt || typeof prompt !== 'string') return { ok: false, error: 'Invalid prompt' };
        const config = await configManager.loadConfigFile();
        const clawConfig = config.claw || {};

        const executablePath = resolveClawExecutable(clawConfig);
        if (!fs.existsSync(executablePath)) return { ok: false, error: `Claw executable not found: ${executablePath}` };

        const timeoutMs = Math.max(5000, options.timeoutMs || clawConfig.timeoutMs || 120000);
        const permissionMode = options.permissionMode || clawConfig.permissionMode || 'workspace-write';
        const workingDirectory = options.workingDirectory || clawConfig.workingDirectory || process.cwd();
        const clawModel = options.model || clawConfig.model || config.modelName || 'claude-sonnet-4-6';

        // Generic credential resolution: claw-specific key -> fallback to global key
        const apiKey = clawConfig.apiKey || clawConfig.anthropicApiKey || config.apiKey || '';
        const baseURL = clawConfig.baseURL || config.baseURL || '';

        const args = ['prompt', prompt, '--output-format', 'json', '--permission-mode', permissionMode, '--model', clawModel];
        const startedAt = Date.now();

        try {
            const env = {
                ...process.env,
                ANTHROPIC_AUTH_TOKEN: '',
                CLAW_WORKING_DIRECTORY: workingDirectory
            };
            if (apiKey) env.ANTHROPIC_API_KEY = apiKey;
            if (baseURL) env.ANTHROPIC_BASE_URL = baseURL.replace(/\/v1\/?$/, '');

            const result = await runClawCommand(executablePath, args, timeoutMs, env);
            const parsed = safeParseClawJson(result.stdout);
            const elapsedMs = Date.now() - startedAt;
            if (!parsed) return { ok: false, error: 'Failed to parse Claw JSON response', raw: result.stdout };
            return {
                ok: true,
                text: typeof (parsed.message || parsed.text) === 'string' ? (parsed.message || parsed.text).trim() : '',
                toolUses: Array.isArray(parsed.tool_uses || parsed.toolUses) ? (parsed.tool_uses || parsed.toolUses) : [],
                toolResults: Array.isArray(parsed.tool_results || parsed.toolResults) ? (parsed.tool_results || parsed.toolResults) : [],
                usage: parsed.usage || null,
                elapsedMs,
                raw: parsed
            };
        } catch (error) {
            return { ok: false, error: error.message, elapsedMs: Date.now() - startedAt };
        }
    });
}

// ========== Register Modules ==========

const { createSettingsWindow } = registerWindowHandlers(ctx, ipcMain, {
    BrowserWindow, path, basePath, updateTrayMenu: () => trayManager.updateTrayMenu()
});

const trayManager = createTrayManager(ctx, {
    Tray, Menu, path, mt, basePath, app, createSettingsWindow
});

registerScreenCapture(ctx, ipcMain, { desktopCapturer, powerMonitor });

registerUtilityIPC(ctx, ipcMain, {
    configManager, mt, Menu, shell, app, createSettingsWindow
});

registerCharacterHandlers(ctx, ipcMain, {
    fs, path, crypto, app, dialog, configManager
});

registerEmotionIPC(ctx, ipcMain);

registerTTSIPC(ctx, ipcMain, {
    configManager, fs, path, app, mt
});

registerEnhanceIPC(ctx, ipcMain, { app, fs, https, http });

registerDefaultAudioIPC(ctx, ipcMain, {
    app, fs, path, configManager
});

registerModelImport(ctx, ipcMain, {
    app, fs, path, dialog, mt, configManager, BrowserWindow
});

registerClawIPC();

// ========== App Lifecycle ==========

app.whenReady().then(async () => {
    ctx.pathUtils = createPathUtils(app, path);
    try { ctx._cachedLang = (await configManager.loadConfigFile()).uiLanguage || 'en'; } catch {}

    ctx.ttsService = new TTSService();
    ctx.translationService = new TranslationService();
    createSettingsWindow();
    trayManager.createTray();

    // Initialize TTS after windows are created (non-blocking)
    setImmediate(async () => {
        const voicevoxDir = ctx.pathUtils.getVoicevoxPath();
        if (voicevoxDir && fs.existsSync(voicevoxDir)) {
            const config = await configManager.loadConfigFile();
            const vvmFiles = config.tts?.vvmFiles || ['0.vvm', '8.vvm'];
            const gpuMode = config.tts?.gpuMode || false;
            const ok = ctx.ttsService.init(voicevoxDir, vvmFiles, { gpuMode });
            if (ok) {
                if (config.tts) ctx.ttsService.setConfig(config.tts);
                if (config.apiKey) {
                    const tl = config.translation || {};
                    ctx.translationService.configure({
                        apiKey: tl.apiKey || config.apiKey,
                        baseURL: tl.baseURL || config.baseURL || 'https://openrouter.ai/api/v1',
                        modelName: tl.modelName || config.modelName || 'x-ai/grok-4.1-fast'
                    });
                }
            }
        } else {
            console.log('[TTS] voicevox_core not found, TTS disabled');
        }
    });
});

app.on('window-all-closed', () => {
    if (ctx.tray) return;
    if (process.platform !== 'darwin') app.quit();
});

app.on('before-quit', () => {
    ctx.isQuitting = true;
});
