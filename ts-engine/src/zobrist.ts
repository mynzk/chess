/*
 * Zobrist 哈希 —— 对应 Rust: zobrist.rs
 *
 * 用 64 位 BigInt 复刻 Rust 的 u64 异或哈希。随机表在进程启动时一次性生成，
 * 因此「加载开局库时按 FEN 算哈希」与「搜索时按棋盘算哈希」用的是同一张表，
 * 自洽——和 Rust 行为一致（Rust 的随机表每次运行也不同，但同一进程内一致）。
 */

import { randomBytes } from 'node:crypto';
import { BOARD_HEIGHT, BOARD_WIDTH, Chess, Player } from './types.ts';

const MASK64 = (1n << 64n) - 1n;

function rand64(): bigint {
  return BigInt('0x' + randomBytes(8).toString('hex')) & MASK64;
}

export class Zobristable {
  // hash_table[layer(0/1)][position_index(0..89)][piece_type(0..6)]
  private readonly hashTable: bigint[][][];
  private readonly turnHash: bigint;

  constructor() {
    this.hashTable = Array.from({ length: 2 }, () =>
      Array.from({ length: 90 }, () =>
        Array.from({ length: 7 }, () => rand64()),
      ),
    );
    this.turnHash = rand64();
  }

  /** 全量计算棋盘哈希。对应 calc_chesses */
  calcChesses(chesses: Chess[][], turn: Player): bigint {
    let value = 0n;
    for (let i = 0; i < BOARD_HEIGHT; i++) {
      for (let j = 0; j < BOARD_WIDTH; j++) {
        const chess = chesses[i][j];
        const ct = chess.chessType();
        if (ct !== null) {
          value ^= this.hashTable[chess.playerOf()!][i * BOARD_WIDTH + j][ct];
        }
      }
    }
    if (turn === Player.Black) {
      value ^= this.turnHash;
    }
    return value & MASK64;
  }

  /** 走子后增量更新哈希。对应 apply_move */
  applyMove(origin: bigint, m: { chess: Chess; capture: Chess; from: { row: number; col: number }; to: { row: number; col: number } }): bigint {
    let value = origin;
    const player = m.chess.playerOf()!;
    const ct = m.chess.chessType()!;
    // 把棋子从原位置拿起来
    value ^= this.hashTable[player][m.from.row * BOARD_WIDTH + m.from.col][ct];
    // 放到新的位置
    value ^= this.hashTable[player][m.to.row * BOARD_WIDTH + m.to.col][ct];
    // 如果有吃子，把被吃掉的子拿起来
    const capCt = m.capture.chessType();
    if (capCt !== null) {
      value ^= this.hashTable[m.capture.playerOf()!][m.to.row * BOARD_WIDTH + m.to.col][capCt];
    }
    // 切换走子方
    value ^= this.turnHash;
    return value & MASK64;
  }

  /** 异或自反，undo 与 apply 相同。对应 undo_move */
  undoMove(origin: bigint, m: Parameters<Zobristable['applyMove']>[1]): bigint {
    return this.applyMove(origin, m);
  }
}
