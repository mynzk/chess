/*
 * 搜索状态 —— 对应 Rust: search.rs
 *
 * 负极大值（negamax）+ Alpha-Beta PVS（主变例搜索），叠加：
 * - 置换表（TT）
 * - 空着裁剪（Null-move pruning）
 * - 杀手着法（killer）+ 历史启发（history）+ MVV-LVA 排序
 * - 静态搜索（quiescence）处理吃子序列
 * - 重复/长将检测（rep_status / rep_value）
 * - 迭代加深（iterative deepening）
 */

import { Board } from './board.ts';
import { MAX_DEPTH, MIN, RECORD_SIZE } from './constant.ts';
import { countRepeat, isSameMove, MAX_MOVE_REPEAT } from './rules.ts';
import { Chess, Move, Player, playerNext } from './types.ts';

export enum HashFlag {
  Exact = 'Exact', // 精确值
  Alpha = 'Alpha', // 下界（fail-low 的上界）
  Beta = 'Beta',   // 上界（fail-high 的下界）
}

export interface Record {
  zobristLock: bigint;
  depth: number;
  flag: HashFlag;
  bestMove: Move | null;
  value: number;
}

const TT_MASK = BigInt(RECORD_SIZE - 1);

export class SearchState {
  counter = 0;
  genCounter = 0;
  moveHistory: Move[] = [];
  zobristHistory: bigint[] = [];
  checkHistory: boolean[] = [];
  bestMovesLast: Move[] = [];
  records: Array<Record | null>;
  distance = 0;
  killerTable: Array<[Move | null, Move | null]>;
  historyTable: number[];
  /** 根节点禁走的着法（强制变着用） */
  forbiddenMove: Move | null = null;

  constructor() {
    this.records = new Array<Record | null>(RECORD_SIZE).fill(null);
    this.killerTable = Array.from({ length: MAX_DEPTH }, () => [null, null] as [Move | null, Move | null]);
    this.historyTable = new Array<number>(90 * 90).fill(0);
  }

  reset(): void {
    this.counter = 0;
    this.genCounter = 0;
    this.moveHistory = [];
    this.zobristHistory = [];
    this.checkHistory = [];
    this.bestMovesLast = [];
    this.records = new Array<Record | null>(RECORD_SIZE).fill(null);
    this.distance = 0;
    this.killerTable = Array.from({ length: MAX_DEPTH }, () => [null, null] as [Move | null, Move | null]);
    this.historyTable = new Array<number>(90 * 90).fill(0);
    this.forbiddenMove = null;
  }

  pushMove(board: Board, m: Move): void {
    this.zobristHistory.push(board.zobristValue);
    board.applyMove(m);
    this.checkHistory.push(board.isChecked(board.turn));
    this.moveHistory.push(m.clone());
    this.distance += 1;
  }

  popMove(board: Board, m: Move): void {
    const prevZobrist = this.zobristHistory.pop() ?? 0n;
    this.checkHistory.pop();
    this.moveHistory.pop();
    board.undoMove(m);
    board.zobristValue = prevZobrist;
    this.distance -= 1;
  }

  pushNullMove(board: Board): void {
    this.zobristHistory.push(board.zobristValue);
    board.doNullMove();
    this.distance += 1;
  }

  popNullMove(board: Board): void {
    this.zobristHistory.pop();
    board.undoNullMove();
    this.distance -= 1;
  }

  findRecord(board: Board, alpha: number, beta: number, depth: number): [number | null, Move | null] {
    const record = this.records[Number(board.zobristValue & TT_MASK)];
    if (record && record.zobristLock === board.zobristValueLock) {
      let value = record.value;
      if (value > 30000) {
        value -= this.distance;
      } else if (value < -30000) {
        value += this.distance;
      }

      if (record.depth >= depth) {
        switch (record.flag) {
          case HashFlag.Exact:
            return [value, record.bestMove];
          case HashFlag.Alpha:
            if (value <= alpha) return [value, record.bestMove];
            break;
          case HashFlag.Beta:
            if (value >= beta) return [value, record.bestMove];
            break;
        }
      }
      return [null, record.bestMove];
    }
    return [null, null];
  }

  addRecord(board: Board, depth: number, value: number, flag: HashFlag, bestMove: Move | null): void {
    let v = value;
    if (v > 30000) {
      v += this.distance;
    } else if (v < -30000) {
      v -= this.distance;
    }

    const index = Number(board.zobristValue & TT_MASK);
    const old = this.records[index];
    if (old && old.depth > depth) return;
    this.records[index] = {
      value: v,
      depth,
      flag,
      bestMove,
      zobristLock: board.zobristValueLock,
    };
  }

  private historyIndex(mv: Move): number {
    const fromIdx = mv.from.row * 9 + mv.from.col;
    const toIdx = mv.to.row * 9 + mv.to.col;
    return fromIdx * 90 + toIdx;
  }

  private updateKillerMove(mv: Move, depth: number): void {
    if (depth >= this.killerTable.length) return;
    const killer1 = this.killerTable[depth][0];
    if (killer1 !== null) {
      if (!killer1.eq(mv)) {
        this.killerTable[depth][1] = this.killerTable[depth][0];
        this.killerTable[depth][0] = mv.clone();
      }
    } else {
      this.killerTable[depth][0] = mv.clone();
    }
  }

  private updateHistory(mv: Move, depth: number): void {
    const idx = this.historyIndex(mv);
    if (idx < this.historyTable.length) {
      this.historyTable[idx] += depth * depth;
    }
  }

  private getHistoryScore(mv: Move): number {
    const idx = this.historyIndex(mv);
    return idx < this.historyTable.length ? this.historyTable[idx] : 0;
  }

  /** 着法排序：hash_move → killer → MVV-LVA + 历史。对应 sort_moves */
  private sortMoves(moves: Move[], hashMove: Move | null): void {
    const depth = this.distance;
    const killer1 = depth < this.killerTable.length ? this.killerTable[depth][0] : null;
    const killer2 = depth < this.killerTable.length ? this.killerTable[depth][1] : null;

    const keyOf = (mv: Move): number => {
      if (hashMove && mv.eq(hashMove)) return MIN_I32;
      if (killer1 && mv.eq(killer1)) return MIN_I32 + 1;
      if (killer2 && mv.eq(killer2)) return MIN_I32 + 2;

      let score = 0;
      if (mv.capture !== Chess.None) {
        score += mv.capture.materialValue() * 10 - mv.chess.materialValue();
      }
      score += this.getHistoryScore(mv);
      return -score;
    };

    // Rust sort_unstable_by_key；此处用带缓存键的稳定排序，结果等价
    const keyed = moves.map((m) => ({ m, k: keyOf(m) }));
    keyed.sort((a, b) => a.k - b.k);
    for (let i = 0; i < moves.length; i++) moves[i] = keyed[i].m;
  }

  alphaBetaPvs(board: Board, depth: number, alpha: number, beta: number): [number, Move | null] {
    return this.alphaBetaPvsInternal(board, depth, alpha, beta, true);
  }

  /** 仅在根节点禁走指定着法（强制变着） */
  private isForbiddenAtRoot(mv: Move): boolean {
    if (this.distance !== 0) return false;
    const fm = this.forbiddenMove;
    return fm !== null && fm.from.eq(mv.from) && fm.to.eq(mv.to) && fm.player === mv.player;
  }

  private alphaBetaPvsInternal(
    board: Board,
    depth: number,
    alpha: number,
    beta: number,
    allowNull: boolean,
  ): [number, Move | null] {
    const [ttValue, hashMove] = this.findRecord(board, alpha, beta, depth);
    if (ttValue !== null) {
      return [ttValue, hashMove];
    }

    if (this.distance > 0) {
      const rep = this.repStatus(board, 1);
      if (rep > 0) {
        return [this.repValue(rep), null];
      }
    }

    if (depth === 0) {
      this.counter += 1;
      return [this.quies(board, alpha, beta), null];
    }

    const NULL_MOVE_REDUCTION = 2;
    if (allowNull && depth >= 3 && !board.isChecked(board.turn) && this.nullMoveOkay(board)) {
      this.pushNullMove(board);
      const [v] = this.alphaBetaPvsInternal(board, depth - NULL_MOVE_REDUCTION - 1, -beta, -beta + 1, false);
      this.popNullMove(board);
      if (-v >= beta) {
        return [beta, null];
      }
    }

    let hashMoveSearched = false;
    if (hashMove !== null) {
      if (board.isValidMove(hashMove) && !this.isForbiddenAtRoot(hashMove)) {
        this.pushMove(board, hashMove);
        if (!board.isChecked(playerNextTurn(board))) {
          hashMoveSearched = true;
          const v = -this.alphaBetaPvsInternal(board, depth - 1, -beta, -alpha, true)[0];
          this.popMove(board, hashMove);

          if (v >= beta) {
            this.updateKillerMove(hashMove, this.distance);
            this.updateHistory(hashMove, depth);
            this.addRecord(board, depth, v, HashFlag.Beta, hashMove.clone());
            return [v, hashMove.clone()];
          }
          if (v > alpha) {
            alpha = v;
          }
        } else {
          this.popMove(board, hashMove);
        }
      }
    }

    let count = 0;
    const moves = board.generateMove(false);
    this.sortMoves(moves, null);

    let bestMove: Move | null = hashMoveSearched ? (hashMove ? hashMove.clone() : null) : null;
    let bestValue = bestMove !== null && alpha > MIN ? alpha : MIN;

    for (const m of moves) {
      if (this.isForbiddenAtRoot(m)) continue;
      if (hashMoveSearched && hashMove !== null && m.eq(hashMove)) continue;

      this.pushMove(board, m);
      if (board.isChecked(playerNextTurn(board))) {
        this.popMove(board, m);
        continue;
      }
      count += 1;

      const newDepth = board.isChecked(board.turn) ? depth : depth - 1;

      let v: number;
      if (count === 1 && !hashMoveSearched) {
        v = -this.alphaBetaPvsInternal(board, newDepth, -beta, -alpha, true)[0];
      } else {
        const scout = -this.alphaBetaPvsInternal(board, newDepth, -(alpha + 1), -alpha, false)[0];
        if (scout > alpha && scout < beta) {
          v = -this.alphaBetaPvsInternal(board, newDepth, -beta, -alpha, true)[0];
        } else {
          v = scout;
        }
      }

      this.popMove(board, m);

      if (v > bestValue) {
        bestValue = v;
        if (v >= beta) {
          this.updateKillerMove(m, this.distance);
          this.updateHistory(m, depth);
          this.addRecord(board, depth, v, HashFlag.Beta, m.clone());
          return [v, m.clone()];
        }
        if (v > alpha) {
          alpha = v;
          bestMove = m.clone();
        }
      }
    }

    if (count === 0) {
      return [MIN + this.distance, null];
    }

    const hashFlag = bestValue > alpha ? HashFlag.Exact : HashFlag.Alpha;
    this.addRecord(board, depth, bestValue, hashFlag, bestMove ? bestMove.clone() : null);
    return [bestValue, bestMove];
  }

  /** 重复/长将状态。对应 rep_status */
  repStatus(board: Board, recur: number): number {
    if (this.moveHistory.length === 0) return 0;
    let selfSide = false;
    let perpCheck = true;
    let oppPerpCheck = true;

    const len = this.moveHistory.length;
    for (let i = len - 1; i >= 0; i--) {
      const m = this.moveHistory[i];
      if (m.capture !== Chess.None) break;

      if (selfSide) {
        if (i < this.checkHistory.length) perpCheck &&= this.checkHistory[i];
        if (i < this.zobristHistory.length && this.zobristHistory[i] === board.zobristValue) {
          recur -= 1;
          if (recur <= 0) {
            return 1 + (perpCheck ? 2 : 0) + (oppPerpCheck ? 4 : 0);
          }
        }
      } else {
        if (i < this.checkHistory.length) oppPerpCheck &&= this.checkHistory[i];
      }
      selfSide = !selfSide;
    }
    return 0;
  }

  /** 重复局面的评分。对应 rep_value */
  repValue(repStatus: number): number {
    const BAN_VAL = 30000 - 100;
    const valLoss = -BAN_VAL + this.distance;
    const valWin = BAN_VAL - this.distance;

    if ((repStatus & 2) !== 0) return valLoss;
    if ((repStatus & 4) !== 0) return valWin;
    return (this.distance & 1) === 0 ? -20 : 20;
  }

  /** 静态搜索：只继续搜吃子（被将军时搜全部），直到局面平静再评估。对应 quies */
  quies(board: Board, alpha: number, beta: number): number {
    if (this.distance > MAX_DEPTH) {
      return board.evaluate(board.turn);
    }
    const v = board.evaluate(board.turn);
    if (v >= beta) return beta;
    if (v > alpha) alpha = v;

    const moves = board.isChecked(playerNextTurn(board))
      ? board.generateMove(false)
      : board.generateMove(true);
    this.sortMoves(moves, null);
    for (const m of moves) {
      this.pushMove(board, m);
      if (board.isChecked(playerNextTurn(board))) {
        this.popMove(board, m);
        continue;
      }
      const sub = -this.quies(board, -beta, -alpha);
      this.popMove(board, m);
      if (sub >= beta) return beta;
      if (sub > alpha) alpha = sub;
    }
    return alpha;
  }

  /** 迭代加深。对应 iterative_deepening */
  iterativeDeepening(board: Board, maxDepth: number): [number, Move | null] {
    let bestMove: Move | null = null;
    let bestValue = 0;
    for (let depth = 1; depth < maxDepth + 1; depth++) {
      const [v, bm] = this.alphaBetaPvs(board, depth, MIN, 99999);
      if (bm !== null) {
        bestValue = v;
        bestMove = bm;
      }
      console.log(`depth ${depth}: score ${v}, move ${bestMove ? describeMove(bestMove) : 'None'}`);
    }
    return [bestValue, bestMove];
  }

  private nullMoveOkay(board: Board): boolean {
    return board.getPlayerScore(board.turn) > 200;
  }

  /** 搜索并避开已达重复阈值的着法（最多重试 3 次）。对应 search_avoiding_repetition */
  searchAvoidingRepetition(board: Board, depth: number, history: Move[]): Move | null {
    let forbidden: Move | null = null;
    for (let i = 0; i < 3; i++) {
      this.forbiddenMove = forbidden;
      const [, mv] = this.iterativeDeepening(board, depth);
      if (mv === null) break;
      if (countRepeat(history, mv) < MAX_MOVE_REPEAT) {
        this.forbiddenMove = null;
        return mv;
      }
      forbidden = mv;
    }

    this.forbiddenMove = null;
    const candidates = board
      .generateMove(false)
      .filter((m) => board.isMoveLegal(m))
      .filter((m) => forbidden === null || !isSameMove(forbidden, m));
    candidates.sort((a, b) => {
      const ka = -(a.capture.materialValue() * 10 - a.chess.materialValue());
      const kb = -(b.capture.materialValue() * 10 - b.chess.materialValue());
      return ka - kb;
    });
    return candidates[0] ?? null;
  }
}

// i32::MIN，用于排序把 hash/killer 顶到最前
const MIN_I32 = -2147483648;

// board.turn.next()：push_move 后 board.turn 已是对方，再 .next() 即落子方
function playerNextTurn(board: Board): Player {
  return playerNext(board.turn);
}

function describeMove(m: Move): string {
  return `${m.from.toUcci()}${m.to.toUcci()}`;
}
