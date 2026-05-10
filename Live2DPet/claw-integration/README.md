# Live2DPet × Claw 深度集成 — 实施指南

> 本文档说明如何将 Live2DPet 桌宠改造为 Claw AI Agent 的可视化外壳。

## 目录结构

```
D:\Zhuochon\
├── Live2DPet\                    ← 桌宠项目（Electron）
│   ├── Live2DPet-main\          ← 桌宠源码（已移动）
│   ├── claw.exe                  ← Claw CLI 编译产物（已移动）
│   └── claw-integration\         ← 集成代码（本目录）
│       ├── claw-bridge.js        ← 核心：Claw 子进程桥接模块
│       ├── claw-ipc-additions.js ← IPC 通道追加代码
│       ├── claw-preload-additions.js ← preload.js 追加代码
│       ├── claw-panel.html       ← 可选：Claw 控制面板
│       └── README.md             ← 本文件
└── Claw\                         ← Claw AI Agent 项目（Rust）
    └── rust\                      ← Rust 源码（已移动）
```

## Claw CLI 调用方式

```bash
# 单次执行模式（集成入口）
claw.exe -p "你的指令" --output-format ndjson

# 示例：流式执行
claw.exe -p "帮我列出桌面上的文件" --output-format ndjson

# 模型配置（已在 claw-login.bat 中设置 SiliconFlow API）
```

## NDJSON 流式输出事件类型

```json
{"type":"text_delta","text":"正在读取文件..."}
{"type":"tool_use","name":"bash","input":{"command":"dir"}}
{"type":"tool_result","output":"..."}
{"type":"message_stop","usage":{"input_tokens":100,"output_tokens":200}}
```

## IPC 通道设计

需要追加到 `utility-ipc.js` 的 5 个通道：

| 通道名 | 用途 | 返回值 |
|--------|------|--------|
| `claw-execute` | 执行 Claw 命令 | `{success, text, toolCalls, usage}` |
| `claw-status` | 查询 Claw 状态 | `{isRunning, isProcessing}` |
| `claw-terminate` | 终止子进程 | `{success}` |
| `claw-history` | 获取对话历史 | `[...history]` |
| `claw-clear-history` | 清除历史 | `{success}` |

## Preload API

```javascript
// 新增 API（在 preload.js 末尾追加）
window.clawExecute = (prompt, options) => ipcRenderer.invoke('claw-execute', prompt, options);
window.clawStatus = () => ipcRenderer.invoke('claw-status');
window.clawTerminate = () => ipcRenderer.invoke('claw-terminate');
window.clawHistory = () => ipcRenderer.invoke('claw-history');
window.clawClearHistory = () => ipcRenderer.invoke('claw-clear-history');

// 流式事件监听
window.onClawTextDelta = (cb) => ipcRenderer.on('claw:text_delta', (e, d) => cb(d));
window.onClawToolStart = (cb) => ipcRenderer.on('claw:tool_start', (e, d) => cb(d));
window.onClawToolDone = (cb) => ipcRenderer.on('claw:tool_done', (e, d) => cb(d));
```

## 实施优先级

| 阶段 | 内容 | 工作量 |
|------|------|--------|
| P0 | claw-bridge.js + IPC 注册 + 右键菜单 | ~400行 |
| P1 | 气泡 Markdown 渲染 + 流式打字机效果 | ~150行 |
| P2 | 手动输入框 + 控制面板 | ~200行 |
