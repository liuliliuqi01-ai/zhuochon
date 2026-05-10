/**
 * preload.js 追加代码
 *
 * 在 Live2DPet-main/preload.js 末尾追加以下代码
 * 暴露 Claw 相关的 API 给渲染进程
 */

// ========== Claw Agent 集成 API ==========

// 核心执行方法
contextBridge.exposeInMainWorld('clawExecute', (prompt, options) =>
  ipcRenderer.invoke('claw-execute', prompt, options)
);

// 状态管理
contextBridge.exposeInMainWorld('clawStatus', () =>
  ipcRenderer.invoke('claw-status')
);
contextBridge.exposeInMainWorld('clawTerminate', () =>
  ipcRenderer.invoke('claw-terminate')
);

// 会话管理
contextBridge.exposeInMainWorld('clawHistory', () =>
  ipcRenderer.invoke('claw-history')
);
contextBridge.exposeInMainWorld('clawClearHistory', () =>
  ipcRenderer.invoke('claw-clear-history')
);

// ========== Claw 流式事件监听 ==========
// 使用示例：
//   window.onClawTextDelta((data) => console.log('text:', data.text));
//   window.onClawToolStart((data) => console.log('tool:', data.name));
//   window.onClawToolDone((data) => console.log('result:', data.output));

contextBridge.exposeInMainWorld('onClawTextDelta', (cb) =>
  ipcRenderer.on('claw:text_delta', (e, d) => cb(d))
);
contextBridge.exposeInMainWorld('onClawToolStart', (cb) =>
  ipcRenderer.on('claw:tool_start', (e, d) => cb(d))
);
contextBridge.exposeInMainWorld('onClawToolDone', (cb) =>
  ipcRenderer.on('claw:tool_done', (e, d) => cb(d))
);
contextBridge.exposeInMainWorld('onClawDone', (cb) =>
  ipcRenderer.on('claw:done', (e, d) => cb(d))
);
contextBridge.exposeInMainWorld('onClawError', (cb) =>
  ipcRenderer.on('claw:error', (e, d) => cb(d))
);
