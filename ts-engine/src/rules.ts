/*
 * 对局规则 —— 对应 Rust: rules.rs（重复着法限制）
 */

import { Move } from './types.ts';

/** 同一着法最多允许重复的次数，达到该阈值后必须变着 */
export const MAX_MOVE_REPEAT = 5;

/** 两个走法是否为「同样的着法」（同一方、同起点、同终点） */
export function isSameMove(a: Move, b: Move): boolean {
  return a.player === b.player && a.from.eq(b.from) && a.to.eq(b.to);
}

/** 统计某个着法在历史中已出现的次数 */
export function countRepeat(history: Move[], m: Move): number {
  return history.filter((h) => isSameMove(h, m)).length;
}

/** 该着法是否已重复到阈值（必须变着） */
export function isRepeatForbidden(history: Move[], m: Move): boolean {
  return countRepeat(history, m) >= MAX_MOVE_REPEAT;
}

/** 着法的文本形式，如 "b2e2" */
export function moveText(m: Move): string {
  return `${m.from.toUcci()}${m.to.toUcci()}`;
}
