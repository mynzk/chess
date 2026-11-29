/*
 * PST 作用演示：位置价值表如何左右「走哪一步」
 * 运行：npx tsx src/pst-demo.ts
 */
import { Board } from './board.ts';
import { SearchState } from './search.ts';
import { MAX, MIN } from './constant.ts';
import { Player } from './types.ts';

// 用棋子列表拼 FEN（row0=黑方底线在上，row9=红方底线在下）
function buildFen(pieces: Array<[number, number, string]>, turn: 'w' | 'b'): string {
  const grid: string[][] = Array.from({ length: 10 }, () => Array(9).fill(''));
  for (const [r, c, ch] of pieces) grid[r][c] = ch;
  const rows = grid.map((row) => {
    let s = '';
    let gap = 0;
    for (const cell of row) {
      if (cell === '') gap++;
      else {
        if (gap) s += gap, (gap = 0);
        s += cell;
      }
    }
    if (gap) s += gap;
    return s;
  });
  return `${rows.join('/')} ${turn} - - 0 1`;
}

console.log('========== 1) 同一只红马，摆在不同格子，局面分不同 ==========');
console.log('（只放两个老将 + 一只红马，分数差 = 纯粹来自马的位置价值表）\n');
for (const [r, c, label] of [
  [9, 1, '老家 b0（马窝）'],
  [7, 2, '刚起步 c2'],
  [5, 2, '过河口 c4'],
  [3, 1, '深入敌阵 b6'],
] as Array<[number, number, string]>) {
  const fen = buildFen([[0, 4, 'k'], [9, 4, 'K'], [r, c, 'N']], 'w');
  const board = Board.fromFen(fen);
  console.log(`  红马在 ${label.padEnd(16)} → evaluate(红) = ${board.evaluate(Player.Red)}`);
}

console.log('\n========== 2) 搜索怎么用这个分来选步（1 层搜索）==========');
console.log('红马在 e4(5,4)，有 8 个合法跳法。逐一走走看走完的局面分：\n');

const fen = buildFen([[0, 3, 'k'], [9, 4, 'K'], [5, 4, 'N']], 'w');
const board = Board.fromFen(fen);

// 把每个合法着法走一遍，打印走完后红方的局面分
const scored = board.generateLegalMoves(false).map((m) => {
  board.applyMove(m);
  const sc = board.evaluate(Player.Red); // 走完后红方的静态分
  board.undoMove(m);
  return { mv: `${m.from.toUcci()}${m.to.toUcci()}`, sc };
});
scored.sort((a, b) => b.sc - a.sc);
for (const { mv, sc } of scored) {
  console.log(`  走 ${mv} → 局面分 ${sc}`);
}

// 真正的搜索：深度 1，让引擎自己选
const search = new SearchState();
const [, best] = search.alphaBetaPvs(board, 1, MIN, MAX);
console.log(`\n  >>> 深度 1 搜索的选择：${best ? `${best.from.toUcci()}${best.to.toUcci()}` : 'none'}`);
console.log('      —— 正是上面局面分最高的那步。位置价值表把马「往前跳」的分抬高了，搜索于是选了它。');
