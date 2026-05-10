/**
 * ClawBridge 功能演示
 *
 * 运行方式：
 *   cd D:\Zhuochon\Live2DPet\claw-integration
 *   node demo.js
 */

const { ClawBridge } = require('./claw-bridge');

async function main() {
  console.log('=== ClawBridge 功能演示 ===\n');

  const bridge = new ClawBridge({
    clawExePath: 'D:\\Zhuochon\\Live2DPet\\claw.exe',
    maxIdleTime: 60000, // 1 分钟空闲退出（演示用）
    requestTimeout: 60000, // 1 分钟超时
  });

  // 注册事件监听
  bridge.on('text_delta', (data) => {
    process.stdout.write(data.text); // 实时打印
  });

  bridge.on('tool_start', (data) => {
    console.log('\n[工具调用]', data.name, JSON.stringify(data.input, null, 2));
  });

  bridge.on('tool_done', (data) => {
    const output = typeof data.output === 'string'
      ? data.output.substring(0, 200)
      : JSON.stringify(data.output).substring(0, 200);
    console.log('\n[工具结果]', output + '...');
  });

  bridge.on('error', (err) => {
    console.error('\n[错误]', err.message);
  });

  bridge.on('done', (data) => {
    console.log('\n\n[完成]', JSON.stringify(data.usage));
    console.log('状态:', JSON.stringify(bridge.getStatus(), null, 2));
    console.log('历史条数:', bridge.getHistory().length);
  });

  // 测试执行
  console.log('>>> 执行: 帮我用一句话介绍一下自己\n');
  try {
    await bridge.execute('用一句话介绍一下自己');
  } catch (err) {
    console.error('执行失败:', err.message);
  }

  // 再次执行（测试历史上下文）
  console.log('\n\n>>> 执行: 刚才你说了什么？\n');
  try {
    await bridge.execute('刚才你说了什么？');
  } catch (err) {
    console.error('执行失败:', err.message);
  }

  console.log('\n\n演示结束。');
  // 等待一段时间后优雅关闭
  setTimeout(() => bridge.terminateProcess(), 2000);
}

main();
