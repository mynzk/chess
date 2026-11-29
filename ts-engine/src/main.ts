/*
 * 入口 —— 对应 Rust: bin/main.rs + engine.rs 的 start() 循环
 *
 * 用法：
 *   npx tsx src/main.ts              # 进入 UCCI 交互循环（读 stdin）
 *   npx tsx src/main.ts --demo 6     # 便捷模式：从开局搜索到指定深度并输出 bestmove
 *   npx tsx src/main.ts --no-book    # 不加载开局库
 *
 * 也可直接用 Node 24 原生类型剥离运行：node src/main.ts --demo 5
 */

import { readFileSync } from 'node:fs';
import { createInterface } from 'node:readline';
import { join } from 'node:path';
import { UCCIEngine } from './engine.ts';

function loadBook(): string | null {
  if (process.argv.includes('--no-book')) return null;
  // ts-engine/src → ../../crates/engine/BOOK.DAT
  const bookPath = join(import.meta.dirname, '..', '..', 'crates', 'engine', 'BOOK.DAT');
  try {
    return readFileSync(bookPath, 'utf8');
  } catch {
    console.log(`⚠️  未找到开局库 ${bookPath}，以无开局库模式运行`);
    return null;
  }
}

function runDemo(engine: UCCIEngine, depth: number): void {
  console.log(`\n=== demo：从开局局面搜索到深度 ${depth} ===`);
  // 走一步常见开局（炮二平五 b2e2），再让引擎应对，演示「开局库命中 / 搜索」两条路径
  engine.position('startpos');
  console.log('\n[go] 初始局面：');
  engine.go(depth);

  engine.position('startpos moves b2e2 b7e7');
  console.log('\n[go] 走了 b2e2 b7e7 之后：');
  engine.go(depth);
}

function startUcciLoop(engine: UCCIEngine): void {
  const rl = createInterface({ input: process.stdin });
  rl.on('line', (raw) => {
    const cmd = raw.replace(/\n/g, '');
    if (cmd === 'quit') {
      UCCIEngine.quit();
      rl.close();
      return;
    }
    const sp = cmd.indexOf(' ');
    const head = sp < 0 ? cmd : cmd.slice(0, sp);
    const rest = sp < 0 ? '' : cmd.slice(sp + 1);
    switch (head) {
      case 'ucci':
        engine.info();
        break;
      case 'isready':
        engine.isReady();
        break;
      case 'position':
        engine.position(rest);
        break;
      case 'go': {
        // 取最后一个 token 作为深度，兼容 "go 6" / "go depth 6"
        const tokens = rest.split(' ').filter((t) => t.length > 0);
        const depth = Number.parseInt(tokens[tokens.length - 1] ?? '6', 10);
        engine.go(Number.isNaN(depth) ? 6 : depth);
        break;
      }
      default:
        console.log('not support');
    }
  });
}

function main(): void {
  const engine = new UCCIEngine(loadBook());

  const demoIdx = process.argv.indexOf('--demo');
  if (demoIdx >= 0) {
    const depth = Number.parseInt(process.argv[demoIdx + 1] ?? '6', 10);
    runDemo(engine, Number.isNaN(depth) ? 6 : depth);
    return;
  }

  startUcciLoop(engine);
}

main();
