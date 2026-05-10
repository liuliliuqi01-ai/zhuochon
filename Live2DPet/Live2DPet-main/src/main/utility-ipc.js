/**
 * UtilityIPC — General utility IPC handlers.
 * Extracted from main.js lines 532-592.
 */
const { isValidURL } = require('./validators');

function registerUtilityIPC(ctx, ipcMain, deps) {
    // deps: { configManager, mt, Menu, shell, app, createSettingsWindow }
    const { configManager, mt, Menu, shell, app } = deps;

    ipcMain.handle('load-config', async () => {
        return await configManager.loadConfigFile();
    });

    ipcMain.handle('save-config', async (event, data) => {
        if (data.uiLanguage) ctx._cachedLang = data.uiLanguage;
        const result = await configManager.saveConfigFile(data);
        // Write claw model to Claw's settings.json when changed
        if (data.claw?.model) {
            const os = require('os');
            const fs = require('fs');
            const clawSettingsPath = require('path').join(os.homedir(), '.claw', 'settings.json');
            try {
                let clawSettings = {};
                if (fs.existsSync(clawSettingsPath)) {
                    clawSettings = JSON.parse(fs.readFileSync(clawSettingsPath, 'utf8'));
                }
                clawSettings.model = data.claw.model;
                fs.writeFileSync(clawSettingsPath, JSON.stringify(clawSettings, null, 2));
            } catch (e) {
                console.warn('[utility-ipc] Failed to write claw model:', e.message);
            }
        }
        // Reconfigure translation service when translation settings change
        if (data.translation && ctx.translationService) {
            const config = await configManager.loadConfigFile();
            const tl = config.translation || {};
            ctx.translationService.configure({
                apiKey: tl.apiKey || config.apiKey,
                baseURL: tl.baseURL || config.baseURL || 'https://openrouter.ai/api/v1',
                modelName: tl.modelName || config.modelName || 'x-ai/grok-4.1-fast'
            });
        }
        // Notify pet window to hot-reload model config
        if (data.model && ctx.petWindow && !ctx.petWindow.isDestroyed()) {
            const config = await configManager.loadConfigFile();
            ctx.petWindow.webContents.send('model-config-update', config.model);
        }
        return result;
    });

    ipcMain.handle('get-cursor-position', async () => {
        const { screen } = require('electron');
        return screen.getCursorScreenPoint();
    });

    ipcMain.handle('show-pet-context-menu', async () => {
        if (!ctx.petWindow || ctx.petWindow.isDestroyed()) return;
        const sizes = [200, 300, 400, 500];
        const template = [
            { label: mt('main.size'), submenu: sizes.map(s => ({
                label: `${s}x${s}`,
                click: () => {
                    ctx.petWindow.setResizable(true);
                    ctx.petWindow.setSize(s, s);
                    ctx.petWindow.setResizable(false);
                    ctx.petWindow.webContents.send('size-changed', s);
                }
            }))},
            { type: 'separator' },
            { label: mt('main.settings'), click: () => {
                if (ctx.settingsWindow && !ctx.settingsWindow.isDestroyed()) {
                    ctx.settingsWindow.show(); ctx.settingsWindow.focus();
                } else { deps.createSettingsWindow(); }
            }},
            { label: mt('main.close'), click: () => { if (ctx.petWindow && !ctx.petWindow.isDestroyed()) ctx.petWindow.close(); }}
        ];
        Menu.buildFromTemplate(template).popup({ window: ctx.petWindow });
    });

    ipcMain.handle('get-gender-term', async () => {
        return { success: true, term: 'you' };
    });

    ipcMain.handle('open-dev-tools', async () => {
        if (ctx.petWindow && !ctx.petWindow.isDestroyed()) ctx.petWindow.webContents.openDevTools();
        return { success: true };
    });

    ipcMain.handle('get-app-path', async () => {
        return app.getAppPath();
    });

    ipcMain.handle('open-external', async (_, url) => {
        if (!isValidURL(url)) return { success: false, error: 'invalid URL' };
        await shell.openExternal(url);
    });

    ipcMain.handle('show-settings', async () => {
        if (ctx.settingsWindow && !ctx.settingsWindow.isDestroyed()) {
            ctx.settingsWindow.show();
            ctx.settingsWindow.focus();
        } else {
            deps.createSettingsWindow();
        }
        return { success: true };
    });

    // Forward renderer console.log to main process stdout (no --enable-logging needed)
    ipcMain.on('renderer-log', (_, level, args) => {
        const fn = console[level] || console.log;
        fn.apply(console, args);
    });

    // Debug: get chat system status from settings window
    ipcMain.handle('get-chat-status', async () => {
        if (!ctx.settingsWindow || ctx.settingsWindow.isDestroyed()) return { error: 'no settings window' };
        try {
            const result = await new Promise((resolve) => {
                // Ask settings window for DesktopPetSystem status
                const timeout = setTimeout(() => resolve({ error: 'timeout' }), 3000);
                ipcMain.once('chat-status-response', (_, data) => { clearTimeout(timeout); resolve(data); });
                ctx.settingsWindow.webContents.send('request-chat-status');
            });
            return result;
        } catch (e) { return { error: e.message }; }
    });

    // Debug: force-trigger a test chat message — create bubble directly, no IPC round-trip
    ipcMain.handle('force-chat', async () => {
        try {
            const { BrowserWindow } = require('electron');
            const path = require('path');
            // basePath = D:\Live2DPet-main  (this file lives in src/main/)
            const basePath = path.resolve(__dirname, '..', '..');

            if (!ctx.petWindow || ctx.petWindow.isDestroyed()) {
                return { error: 'no pet window — please start the pet first' };
            }

            const msg = '你好！这是测试消息，气泡显示正常啦~ 🎉';
            const autoCloseTime = 7000;

            // Close any existing bubble
            if (ctx.chatBubbleWindow && !ctx.chatBubbleWindow.isDestroyed()) {
                ctx.chatBubbleWindow.close();
                ctx.chatBubbleWindow = null;
            }

            const petBounds = ctx.petWindow.getBounds();

            ctx.chatBubbleWindow = new BrowserWindow({
                width: 260, height: 90,
                x: Math.round(petBounds.x + (petBounds.width - 260) / 2),
                y: Math.round(petBounds.y - 90 + petBounds.height * 0.25),
                frame: false, transparent: true, alwaysOnTop: true,
                resizable: true, minimizable: false, maximizable: false,
                fullscreenable: false, skipTaskbar: true, focusable: false,
                webPreferences: {
                    nodeIntegration: false,
                    contextIsolation: true,
                    preload: path.join(basePath, 'preload.js')
                }
            });
            ctx.chatBubbleWindow.setAlwaysOnTop(true, 'screen-saver');
            ctx.chatBubbleWindow.setVisibleOnAllWorkspaces(true, { visibleOnFullScreen: true });

            await ctx.chatBubbleWindow.loadFile(path.join(basePath, 'pet-chat-bubble.html'));

            // Show immediately so requestAnimationFrame works in renderer
            ctx.chatBubbleWindow.showInactive();

            setTimeout(() => {
                if (ctx.chatBubbleWindow && !ctx.chatBubbleWindow.isDestroyed()) {
                    ctx.chatBubbleWindow.webContents.send('chat-bubble-message', { message: msg, autoCloseTime });
                }
            }, 500);

            ctx.chatBubbleWindow.on('closed', () => { ctx.chatBubbleWindow = null; });
            return { triggered: true };
        } catch (e) {
            return { error: e.message };
        }
    });
}

module.exports = { registerUtilityIPC };
