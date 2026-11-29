/*
 * 自测 —— 把 Rust 里的若干 #[test] 搬过来，验证 TS 移植与 Rust 行为一致。
 * 运行：npx tsx src/selftest.ts
 */

import { Board, GameResult } from './board.ts';
import { Chess, ChessType, Move, Player, Position } from './types.ts';
import { SearchState } from './search.ts';
import { UCCIEngine } from './engine.ts';
import { MAX, MIN } from './constant.ts';

let passed = 0;
let failed = 0;

function check(name: string, cond: boolean, extra = ''): void {
  if (cond) {
    passed += 1;
    console.log(`  ✅ ${name}`);
  } else {
    failed += 1;
    console.log(`  ❌ ${name} ${extra}`);
  }
}

function eq<T>(name: string, got: T, want: T): void {
  check(name, got === want, `(got ${String(got)}, want ${String(want)})`);
}

// 1) 开局伪合法着法数 = 5+24+4+4+4+2+1 = 44（对应 test_generate_move）
{
  const board = Board.init();
  eq('开局伪合法着法数 = 44', board.generateMove(false).length, 5 + 24 + 4 + 4 + 4 + 2 + 1);
}

// 2) 开局红方不被将军（对应 test_is_checked）
{
  const board = Board.init();
  eq('开局红方未被将军', board.isChecked(Player.Red), false);
  eq('开局黑方未被将军', board.isChecked(Player.Black), false);
}

// 3) apply/undo 后 zobrist 与评估值复原（对应 test_move_and_unmove）
{
  const board = Board.init();
  const z = board.zobristValue;
  const zl = board.zobristValueLock;
  const r = board.vlRed;
  const b = board.vlBlack;
  const m = new Move(
    Player.Red,
    new Position(9, 0),
    new Position(8, 0),
    Chess.red(ChessType.Rook),
    Chess.None,
  );
  board.applyMove(m);
  board.undoMove(m);
  check('apply/undo 后 zobrist 复原', board.zobristValue === z && board.zobristValueLock === zl);
  eq('apply/undo 后 vlRed 复原', board.vlRed, r);
  eq('apply/undo 后 vlBlack 复原', board.vlBlack, b);
  eq('apply/undo 后轮到红方', board.turn, Player.Red);
}

// 4) 评估值（对应 test_evaluate）：开局后车 (9,8)->(7,8)，evaluate(Red)==7
{
  const board = Board.init();
  board.applyMove(
    new Move(Player.Red, new Position(9, 8), new Position(7, 8), Chess.red(ChessType.Rook), Chess.None),
  );
  eq('evaluate(Red) == 7', board.evaluate(Player.Red), 7);
}

// 5) 空着后 zobrist 变化且可复原（对应 test_null_move_zobrist）
{
  const board = Board.init();
  const z = board.zobristValue;
  board.doNullMove();
  check('空着后轮到黑方且哈希改变', board.turn === Player.Black && board.zobristValue !== z);
  board.undoNullMove();
  check('撤销空着后复原', board.turn === Player.Red && board.zobristValue === z);
}

// 6) 马腿被挡不算将军 / 马腿畅通算将军（对应 test_knight_check_*）
{
  const blocked = Board.fromFen('3k5/9/9/9/9/9/9/9/2np5/4K4 w - - 0 1');
  eq('马腿被兵挡住，红帅不被将', blocked.isChecked(Player.Red), false);
  const real = Board.fromFen('3k5/9/9/9/9/9/9/9/2n6/4K4 w - - 0 1');
  eq('马腿畅通，红帅被将', real.isChecked(Player.Red), true);
}

// 7) 合法着法过滤送将（对应 test_generate_legal_moves_filters_illegal）
{
  const board = Board.fromFen('4k4/9/9/9/9/9/9/9/4A4/4K4 w - - 0 1');
  const legal = board.generateLegalMoves(false);
  eq('唯一仕被钉住，合法着法数 = 2', legal.length, 2);
}

// 8) 浅层搜索能返回着法（对应 test_alpha_beta_pvs）
{
  const board = Board.init();
  const search = new SearchState();
  const [, mv] = search.alphaBetaPvs(board, 3, MIN, MAX);
  check('深度 3 搜索返回着法', mv !== null && mv.isValid());
  if (mv) console.log(`     → bestmove ${mv.from.toUcci()}${mv.to.toUcci()}`);
}

// 9) 将死判定
{
  // 黑方被将死的简单杀棋：可按需扩展。此处仅验证 has_legal_move/ game_result 不崩。
  const board = Board.init();
  eq('开局有合法着法', board.hasLegalMove(), true);
  eq('开局未分胜负', board.gameResult(), null);
  void GameResult;
}

// 10) 开局库命中（需存在 BOOK.DAT）
{
  try {
    const { readFileSync } = await import('node:fs');
    const { join } = await import('node:path');
    const bookPath = join(import.meta.dirname, '..', '..', 'crates', 'engine', 'BOOK.DAT');
    const data = readFileSync(bookPath, 'utf8');
    const engine = new UCCIEngine(data);
    engine.position('startpos');
    const hit = engine.searchInBook();
    check('开局局面命中开局库', hit !== null, `(hit=${hit})`);
    if (hit) console.log(`     → 开局库给出 ${hit}`);
  } catch (e) {
    console.log(`  ⚠️  跳过开局库测试：${(e as Error).message}`);
  }
}

console.log(`\n结果：${passed} 通过，${failed} 失败`);
process.exit(failed === 0 ? 0 : 1);
