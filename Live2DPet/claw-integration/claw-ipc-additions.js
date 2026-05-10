/**
 * Claw IPC 追加代码
 *
 * 将以下代码追加到 Live2DPet-main/src/main/utility-ipc.js 的末尾
 * 需要在文件末尾 module.exports 之前插入
 */

// ========== Claw 集成 IPC ==========
// （在 utility-ipc.js 末尾、module.exports 之前插入）

const { ClawBridge } = require('../claw-integration/claw-bridge');

// 懒加载 ClawBridge 单例
let clawBridge = null;

function getClawBridge() {
  if (!clawBridge) {
    clawBridge = new ClawBridge({
      clawExePath: path.join(__dirname, '..', 'claw.exe'),
    });
  }
  return clawBridge;
}

// ---- IPC Handlers ----

/**
 * claw-execute：执行一条 Claw 命令
 *
 * @param {string} prompt - 用户指令
 * @param {Object} options
 * @param {boolean} [options.stream=true] - 流式模式
 * @param {number} [options.timeout=120000] - 超时时间 ms
 */
ipcMain.handle('claw-execute', async (event, prompt, options = {}) => {
  const bridge = getClawBridge();
  const stream = options.stream !== false;

  if (stream) {
    // 流式模式：实时推送事件到渲染进程
    bridge.on('text_delta', (data) => {
      event.sender.send('claw:text_delta', data);
    });
    bridge.on('tool_start', (data) => {
      event.sender.send('claw:tool_start', data);
    });
    bridge.on('tool_done', (data) => {
      event.sender.send('claw:tool_done', data);
    });
    bridge.on('done', (data) => {
      event.sender.send('claw:done', data);
    });
    bridge.on('error', (err) => {
      event.sender.send('claw:error', { message: err.message });
    });
  }

  try {
    const result = await bridge.execute(prompt, options);
    return { success: true, ...result };
  } catch (err) {
    return { success: false, error: err.message };
  }
});

/** claw-status：查询 Claw 桥接状态 */
ipcMain.handle('claw-status', async () => {
  const bridge = getClawBridge();
  return bridge.getStatus();
});

/** claw-terminate：强制终止 claw 子进程 */
ipcMain.handle('claw-terminate', async () => {
  if (clawBridge) {
    const result = await clawBridge.terminateProcess();
    return result;
  }
  return { success: false, error: 'no active bridge' };
});

/** claw-history：获取当前会话历史 */
ipcMain.handle('claw-history', async () => {
  const bridge = getClawBridge();
  return bridge.getHistory();
});

/** claw-clear-history：清除会话历史 */
ipcMain.handle('claw-clear-history', async () => {
  const bridge = getClawBridge();
  return bridge.clearHistory();
});

// ---- 右键菜单追加 ----
// 在 show-pet-context-menu 函数中追加 Claw 相关选项：

function show-pet-context-menu() {
  // ... 现有菜单代码 ...

  // 追加 Claw 专属子菜单
  const clawMenu = Menu.buildFromTemplate([
    {
      label: '🐾 让小爪帮忙...',
      submenu: [
        {
          label: '🔍 搜索网页',
          click: () => {
            // 触发搜索交互
          },
        },
        {
          label: '📂 读文件',
          click: () => {
            // 触发文件读取交互
          },
        },
        {
          label: '💻 执行命令',
          click: () => {
            // 触发命令执行交互
          },
        },
        {
          label: '🌐 搜索网页',
          click: () => {
            // 触发网页搜索
          },
        },
        { type: 'separator' },
        {
          label: '💬 自由聊天',
          click: () => {
            // 触发自由对话
            forceChat();
          },
        },
      ],
    },
  ]);

  // 将 clawMenu 合并到主菜单（或其他合适位置）
}
