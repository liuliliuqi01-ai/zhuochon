/**
 * ClawBridge — Live2DPet × Claw 的进程间通信桥梁
 *
 * 职责：
 *   1. 管理 claw.exe 子进程生命周期（懒启动 / 优雅关闭）
 *   2. 通过 stdin 发送用户请求
 *   3. 解析 stdout NDJSON 流，发射结构化事件
 *   4. 维护会话历史（用于多轮对话上下文）
 *   5. 提供超时保护和错误恢复
 *
 * 用法示例：
 *   const bridge = new ClawBridge({ clawExePath: 'D:\\Zhuochon\\Live2DPet\\claw.exe' });
 *   bridge.on('text_delta', (text) => console.log('增量文本:', text));
 *   bridge.on('tool_start', (tool) => console.log('工具调用:', tool.name));
 *   const result = await bridge.execute('帮我列出桌面上的文件');
 *   console.log(result.text); // 完整回复文本
 */

const { spawn } = require('child_process');
const path = require('path');
const fs = require('fs');

class ClawBridge {
  /**
   * @param {Object} opts
   * @param {string} opts.clawExePath - claw.exe 绝对路径
   * @param {string} [opts.configPath] - Claw 配置文件路径（可选）
   * @param {number} [opts.maxIdleTime=300000] - 空闲超时（ms），默认 5 分钟
   * @param {number} [opts.requestTimeout=120000] - 单次请求超时（ms），默认 2 分钟
   */
  constructor(opts = {}) {
    this.clawExePath = opts.clawExePath || 'D:\\Zhuochon\\Live2DPet\\claw.exe';
    this.configPath = opts.configPath || 'C:\\Users\\14769\\.claw\\config.toml';
    this.maxIdleTime = opts.maxIdleTime || 300000; // 5 分钟空闲退出
    this.requestTimeout = opts.requestTimeout || 120000; // 2 分钟请求超时

    // 进程状态
    this.process = null;
    this.isRunning = false;
    this.startTime = null;

    // 请求队列（串行执行）
    this.requestQueue = [];
    this.currentRequest = null;

    // 会话历史（多轮对话上下文）
    this.sessionHistory = [];

    // 事件监听器
    this.eventCallbacks = {};

    // 空闲定时器
    this.idleTimer = null;
    this.lastActivity = Date.now();

    // 输出缓冲区（用于解析 NDJSON）
    this.outputBuffer = '';
  }

  // ============================================================
  // 进程管理
  // ============================================================

  /**
   * 懒启动 claw.exe 子进程
   * 首次调用 execute() 时触发，后续复用直到空闲超时
   */
  async ensureProcess() {
    if (this.process) {
      return;
    }

    // 检查 claw.exe 是否存在
    if (!fs.existsSync(this.clawExePath)) {
      throw new Error(
        `找不到 claw.exe: ${this.clawExePath}\n` +
        `请确认 Claw 已编译并放置在正确路径。`
      );
    }

    return new Promise((resolve, reject) => {
      const args = [
        '-p', '', // 预留 prompt 参数
        '--output-format', 'ndjson',
        '--permission-mode', 'danger-full-access',
      ];

      this.process = spawn(this.clawExePath, args, {
        stdio: ['pipe', 'pipe', 'pipe'],
        shell: false,
        windowsHide: true,
        env: {
          ...process.env,
          // Claw 配置路径
          CLAW_CONFIG_PATH: this.configPath,
        },
      });

      this.startTime = Date.now();
      this.isRunning = true;

      // stdout：解析 NDJSON 流
      this.process.stdout.on('data', (chunk) => {
        this._handleStdout(chunk.toString());
      });

      // stderr：日志（可在调试时开启）
      this.process.stderr.on('data', (chunk) => {
        // 静默处理 stderr，避免污染输出
        // 如需调试：console.error('[Claw stderr]', chunk.toString());
      });

      // 进程退出
      this.process.on('exit', (code, signal) => {
        this.isRunning = false;
        this.process = null;

        // 如果是非自愿退出，触发错误回调
        if (this.currentRequest) {
          const err = new Error(
            `Claw 子进程异常退出 (code=${code}, signal=${signal})`
          );
          this._emitError(err);
          this._finishRequest(null, err);
        }
      });

      this.process.on('error', (err) => {
        this.isRunning = false;
        this._emitError(err);
        reject(err);
      });

      // 等待进程初始化（约 1-2 秒）
      setTimeout(resolve, 500);
    });
  }

  /**
   * 优雅终止 claw 子进程
   * 先 SIGTERM，等待 5s 后强制 SIGKILL
   */
  async terminateProcess() {
    return new Promise((resolve) => {
      if (!this.process) {
        resolve({ success: true, message: 'no process to terminate' });
        return;
      }

      const proc = this.process;
      this.process = null;
      this.isRunning = false;

      proc.once('exit', () => resolve({ success: true }));

      proc.kill('SIGTERM');

      setTimeout(() => {
        if (!proc.killed) {
          proc.kill('SIGKILL');
        }
        setTimeout(resolve, 500);
      }, 5000);
    });
  }

  /**
   * 重置空闲定时器
   */
  _resetIdleTimer() {
    this.lastActivity = Date.now();
    if (this.idleTimer) {
      clearTimeout(this.idleTimer);
    }
    this.idleTimer = setTimeout(() => {
      if (!this.currentRequest) {
        console.log('[ClawBridge] 空闲超时，关闭子进程...');
        this.terminateProcess();
      }
    }, this.maxIdleTime);
  }

  // ============================================================
  // 核心通信
  // ============================================================

  /**
   * 执行一条 Claw 命令
   *
   * @param {string} prompt - 用户指令
   * @param {Object} [options]
   * @param {boolean} [options.stream=true] - 是否推送流式更新
   * @param {number} [options.timeout] - 超时时间（覆盖默认值）
   * @returns {Promise<{text: string, toolCalls: Array, usage: Object}>}
   */
  async execute(prompt, options = {}) {
    const stream = options.stream !== false;
    const timeout = options.timeout || this.requestTimeout;

    // 将指令追加到历史
    this.appendToHistory('user', prompt);

    await this.ensureProcess();
    this._resetIdleTimer();

    return new Promise((resolve, reject) => {
      let timeoutHandle;
      let resolved = false;

      // 超时保护
      timeoutHandle = setTimeout(() => {
        if (!resolved) {
          resolved = true;
          const err = new Error(`Claw 执行超时 (${timeout}ms)`);
          this._emitError(err);
          reject(err);
        }
      }, timeout);

      // 累积结果
      const result = {
        text: '',
        toolCalls: [],
        toolResults: [],
        usage: null,
      };

      // text_delta 事件：累积到 result.text
      const textDeltaHandler = (data) => {
        result.text += data.text;
      };

      // tool_start 事件：记录工具调用
      const toolStartHandler = (data) => {
        result.toolCalls.push({ name: data.name, input: data.input });
      };

      // tool_done 事件：记录工具结果
      const toolDoneHandler = (data) => {
        result.toolResults.push(data);
      };

      // message_stop 事件：完成
      const doneHandler = (data) => {
        if (resolved) return;
        clearTimeout(timeoutHandle);
        resolved = true;

        if (stream) {
          this.off('text_delta', textDeltaHandler);
          this.off('tool_start', toolStartHandler);
          this.off('tool_done', toolDoneHandler);
        }
        this.off('done', doneHandler);

        result.usage = data.usage || null;
        this.appendToHistory('assistant', result.text);

        resolve(result);
      };

      // 注册流式监听器
      if (stream) {
        this.on('text_delta', textDeltaHandler);
        this.on('tool_start', toolStartHandler);
        this.on('tool_done', toolDoneHandler);
      }
      this.on('done', doneHandler);

      // 构建完整 prompt（含历史上下文）
      const fullPrompt = this._buildPrompt(prompt);

      // 写入 stdin
      const cmd = [
        '-p', `"${fullPrompt.replace(/"/g, '\\"')}"`,
        '--output-format', 'ndjson',
        '--permission-mode', 'danger-full-access',
      ].join(' ');

      this.process.stdin.write(cmd + '\n');
    });
  }

  /**
   * 构建带上下文的 prompt
   * 将 sessionHistory 中的历史对话拼接到指令前
   */
  _buildPrompt(prompt) {
    if (this.sessionHistory.length === 0) {
      return prompt;
    }

    const contextLines = [
      '【对话历史上下文】',
      ...this.sessionHistory.map(
        (entry) => `${entry.role === 'user' ? '用户' : '助手'}：${entry.content}`
      ),
      '【最新指令】',
      prompt,
    ];

    return contextLines.join('\n');
  }

  // ============================================================
  // NDJSON 流解析
  // ============================================================

  /**
   * 处理 stdout 原始数据
   * 累积到 buffer，按 '\n' 分割逐条解析
   */
  _handleStdout(raw) {
    this.outputBuffer += raw;
    const lines = this.outputBuffer.split('\n');
    // 保留最后一行（可能是不完整的）
    this.outputBuffer = lines.pop();

    for (const line of lines) {
      if (line.trim()) {
        this._parseNdjsonLine(line.trim());
      }
    }
  }

  /**
   * 解析单行 NDJSON，分发到事件回调
   */
  _parseNdjsonLine(line) {
    try {
      const obj = JSON.parse(line);
      const type = obj.type || obj.delta_type || obj.event || '';

      switch (type) {
        case 'text_delta':
        case 'content':
        case 'delta':
          this._emit('text_delta', { text: obj.text || obj.delta || obj.content || '' });
          break;

        case 'tool_use':
        case 'function_call':
          this._emit('tool_start', {
            name: obj.name || obj.tool?.name || '',
            input: obj.input || obj.tool?.input || {},
          });
          break;

        case 'tool_result':
        case 'function_output':
          this._emit('tool_done', {
            output: obj.output || obj.tool_result || '',
          });
          break;

        case 'message_stop':
        case 'message_end':
        case 'done':
          this._emit('done', { usage: obj.usage || null });
          break;

        default:
          // 未知类型，打印到 stderr 供调试
          // console.warn('[ClawBridge] 未知事件类型:', type, obj);
          break;
      }
    } catch (e) {
      // 非 JSON 行：可能是纯文本输出，直接作为 text_delta
      if (line) {
        this._emit('text_delta', { text: line });
      }
    }
  }

  // ============================================================
  // 事件系统
  // ============================================================

  /**
   * 注册事件监听器
   * @param {string} event - 事件名：text_delta | tool_start | tool_done | done | error
   * @param {Function} callback
   */
  on(event, callback) {
    if (!this.eventCallbacks[event]) {
      this.eventCallbacks[event] = [];
    }
    this.eventCallbacks[event].push(callback);
    return this;
  }

  /**
   * 移除事件监听器
   */
  off(event, callback) {
    if (!this.eventCallbacks[event]) return this;
    this.eventCallbacks[event] = this.eventCallbacks[event].filter(
      (cb) => cb !== callback
    );
    return this;
  }

  _emit(event, data) {
    const callbacks = this.eventCallbacks[event] || [];
    for (const cb of callbacks) {
      try {
        cb(data);
      } catch (e) {
        console.error(`[ClawBridge] 事件回调错误 (${event}):`, e);
      }
    }
  }

  _emitError(err) {
    const callbacks = this.eventCallbacks['error'] || [];
    for (const cb of callbacks) {
      try {
        cb(err);
      } catch (e) {
        console.error(`[ClawBridge] 错误回调错误:`, e);
      }
    }
  }

  // ============================================================
  // 会话管理
  // ============================================================

  getHistory() {
    return [...this.sessionHistory];
  }

  clearHistory() {
    this.sessionHistory = [];
    return { success: true };
  }

  appendToHistory(role, content) {
    this.sessionHistory.push({
      role,
      content,
      ts: Date.now(),
    });
    // 限制历史长度（最近 20 轮）
    if (this.sessionHistory.length > 40) {
      this.sessionHistory = this.sessionHistory.slice(-40);
    }
  }

  // ============================================================
  // 状态查询
  // ============================================================

  getStatus() {
    return {
      isRunning: !!this.process,
      isProcessing: !!this.currentRequest,
      queueLength: this.requestQueue.length,
      historyLength: this.sessionHistory.length,
      uptime: this.isRunning ? Date.now() - this.startTime : 0,
      clawExePath: this.clawExePath,
    };
  }
}

module.exports = { ClawBridge };
