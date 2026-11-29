/*
 * 常量与全局表 —— 对应 Rust: constant.rs
 */

import { Chess, ChessType, Player } from './types.ts';
import { Zobristable } from './zobrist.ts';

export const MIN = -99999;
export const KILL = MIN + 100;
export const MAX = 99999;
export const RECORD_SIZE = 0x1ffffe;
export const MAX_DEPTH = 64;

/** FEN 字符 → 棋子。对应 Rust FEN_MAP */
export const FEN_MAP: ReadonlyMap<string, Chess> = new Map<string, Chess>([
  ['k', Chess.black(ChessType.King)],
  ['a', Chess.black(ChessType.Advisor)],
  ['b', Chess.black(ChessType.Bishop)],
  ['n', Chess.black(ChessType.Knight)],
  ['r', Chess.black(ChessType.Rook)],
  ['c', Chess.black(ChessType.Cannon)],
  ['p', Chess.black(ChessType.Pawn)],
  ['K', Chess.red(ChessType.King)],
  ['A', Chess.red(ChessType.Advisor)],
  ['B', Chess.red(ChessType.Bishop)],
  ['N', Chess.red(ChessType.Knight)],
  ['R', Chess.red(ChessType.Rook)],
  ['C', Chess.red(ChessType.Cannon)],
  ['P', Chess.red(ChessType.Pawn)],
]);

// 两张独立随机表：主哈希 + 校验哈希（lock），用于降低置换表/开局库的哈希碰撞
export const ZOBRIST_TABLE = new Zobristable();
export const ZOBRIST_TABLE_LOCK = new Zobristable();

// 便于其它模块引用
export { Player };
