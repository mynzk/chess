/*
 * 象棋棋盘 —— 对应 Rust: board.rs
 *
 * - 9 列 × 10 行，红方在下、黑方在上
 * - 伪合法走法生成 generateMove（供搜索，不过滤送将/王见王）
 * - 严格合法走法 generateLegalMoves / 结合历史避让长将 generateLegalMovesChecked
 * - 评估：子力价值 + 位置价值表（PST），增量维护 vlRed / vlBlack
 * - Zobrist：含棋子布局与走子方
 */

import {
  BOARD_HEIGHT,
  BOARD_WIDTH,
  Chess,
  ChessType,
  materialValue,
  Move,
  Player,
  playerNext,
  Position,
} from './types.ts';
import { FEN_MAP, ZOBRIST_TABLE, ZOBRIST_TABLE_LOCK } from './constant.ts';

/** 象棋默认重复局面判罚阈值（同一局面累计出现 3 次触发） */
export const DEFAULT_REPEAT_LIMIT = 3;

export enum GameResult {
  RedWin = 'RedWin',
  BlackWin = 'BlackWin',
}

export enum RepetitionStatus {
  /** 允许走子（未达重复阈值，或本方处于被迫应将状态） */
  Allowed = 'Allowed',
  /** 本方单方长将违例，禁止走这一步，必须变着 */
  PerpetualCheckViolation = 'PerpetualCheckViolation',
  /** 闲着循环或双方互将达到重复次数，判和 */
  Draw = 'Draw',
}

export type RepetitionGameResult =
  | { kind: 'Win'; result: GameResult }
  | { kind: 'Draw' };

// ---- 工具函数（对应 Rust 自由函数） ----

export function inBoard(pos: Position): boolean {
  return pos.row >= 0 && pos.row < BOARD_HEIGHT && pos.col >= 0 && pos.col < BOARD_WIDTH;
}

/** 棋子是否在某方的楚河汉界以内 */
export function inCountry(row: number, player: Player): boolean {
  if (!(row >= 0 && row < BOARD_HEIGHT)) {
    return false;
  }
  const baseRow = player === Player.Red ? BOARD_HEIGHT - 1 : 0;
  return Math.abs(row - baseRow) < Math.floor(BOARD_HEIGHT / 2);
}

/** 棋子是否在九宫格内 */
export function inPalace(pos: Position, player: Player): boolean {
  if (player === Player.Black) {
    return pos.row >= 0 && pos.row < 3 && pos.col >= 3 && pos.col < 6;
  }
  return pos.row >= 7 && pos.row < BOARD_HEIGHT && pos.col >= 3 && pos.col < 6;
}

// ---- 位置价值表（与 Rust 完全一致，已对齐 xq-web） ----

const KING_VALUE_TABLE: number[][] = [
  [0, 0, 0, 0, 0, 0, 0, 0, 0],
  [0, 0, 0, 0, 0, 0, 0, 0, 0],
  [0, 0, 0, 0, 0, 0, 0, 0, 0],
  [0, 0, 0, 0, 0, 0, 0, 0, 0],
  [0, 0, 0, 0, 0, 0, 0, 0, 0],
  [0, 0, 0, 0, 0, 0, 0, 0, 0],
  [0, 0, 0, 0, 0, 0, 0, 0, 0],
  [0, 0, 0, 1, 1, 1, 0, 0, 0],
  [0, 0, 0, 2, 2, 2, 0, 0, 0],
  [0, 0, 0, 11, 15, 11, 0, 0, 0],
];

const ADVISOR_VALUE_TABLE: number[][] = [
  [0, 0, 0, 0, 0, 0, 0, 0, 0],
  [0, 0, 0, 0, 0, 0, 0, 0, 0],
  [0, 0, 0, 0, 0, 0, 0, 0, 0],
  [0, 0, 0, 0, 0, 0, 0, 0, 0],
  [0, 0, 0, 0, 0, 0, 0, 0, 0],
  [0, 0, 0, 0, 0, 0, 0, 0, 0],
  [0, 0, 0, 0, 0, 0, 0, 0, 0],
  [0, 0, 0, 20, 0, 20, 0, 0, 0],
  [0, 0, 0, 0, 23, 0, 0, 0, 0],
  [0, 0, 0, 20, 0, 20, 0, 0, 0],
];

const BISHOP_VALUE_TABLE: number[][] = [
  [0, 0, 0, 0, 0, 0, 0, 0, 0],
  [0, 0, 0, 0, 0, 0, 0, 0, 0],
  [0, 0, 0, 0, 0, 0, 0, 0, 0],
  [0, 0, 0, 0, 0, 0, 0, 0, 0],
  [0, 0, 0, 0, 0, 0, 0, 0, 0],
  [0, 0, 20, 0, 0, 0, 20, 0, 0],
  [0, 0, 0, 0, 0, 0, 0, 0, 0],
  [18, 0, 0, 0, 23, 0, 0, 0, 18],
  [0, 0, 0, 0, 0, 0, 0, 0, 0],
  [0, 0, 20, 0, 0, 0, 20, 0, 0],
];

const ROOK_VALUE_TABLE: number[][] = [
  [206, 208, 207, 213, 214, 213, 207, 208, 206],
  [206, 212, 209, 216, 233, 216, 209, 212, 206],
  [206, 208, 207, 214, 216, 214, 207, 208, 206],
  [206, 213, 213, 216, 216, 216, 213, 213, 206],
  [208, 211, 211, 214, 215, 214, 211, 211, 208],
  [208, 212, 212, 214, 215, 214, 212, 212, 208],
  [204, 209, 204, 212, 214, 212, 204, 209, 204],
  [198, 208, 204, 212, 212, 212, 204, 208, 198],
  [200, 208, 206, 212, 200, 212, 206, 208, 200],
  [194, 206, 204, 212, 200, 212, 204, 206, 194],
];

const KNIGHT_VALUE_TABLE: number[][] = [
  [90, 90, 90, 96, 90, 96, 90, 90, 90],
  [90, 96, 103, 97, 94, 97, 103, 96, 90],
  [92, 98, 99, 103, 99, 103, 99, 98, 92],
  [93, 108, 100, 107, 100, 107, 100, 108, 93],
  [90, 100, 99, 103, 104, 103, 99, 100, 90],
  [90, 98, 101, 102, 103, 102, 101, 98, 90],
  [92, 94, 98, 95, 98, 95, 98, 94, 92],
  [93, 92, 94, 95, 92, 95, 94, 92, 93],
  [85, 90, 92, 93, 78, 93, 92, 90, 85],
  [88, 85, 90, 88, 90, 88, 90, 85, 88],
];

const CANNON_VALUE_TABLE: number[][] = [
  [100, 100, 96, 91, 90, 91, 96, 100, 100],
  [98, 98, 96, 92, 89, 92, 96, 98, 98],
  [97, 97, 96, 91, 92, 91, 96, 97, 97],
  [96, 99, 99, 98, 100, 98, 99, 99, 96],
  [96, 96, 96, 96, 100, 96, 96, 96, 96],
  [95, 96, 99, 96, 100, 96, 99, 96, 95],
  [96, 96, 96, 96, 96, 96, 96, 96, 96],
  [97, 96, 100, 99, 101, 99, 100, 96, 97],
  [96, 97, 98, 98, 98, 98, 98, 97, 96],
  [96, 96, 97, 99, 99, 99, 97, 96, 96],
];

const PAWN_VALUE_TABLE: number[][] = [
  [9, 9, 9, 11, 13, 11, 9, 9, 9],
  [19, 24, 34, 42, 44, 42, 34, 24, 19],
  [19, 24, 32, 37, 37, 37, 32, 24, 19],
  [19, 23, 27, 29, 30, 29, 27, 23, 19],
  [14, 18, 20, 27, 29, 27, 20, 18, 14],
  [7, 0, 13, 0, 16, 0, 13, 0, 7],
  [7, 0, 7, 0, 15, 0, 7, 0, 7],
  [0, 0, 0, 0, 0, 0, 0, 0, 0],
  [0, 0, 0, 0, 0, 0, 0, 0, 0],
  [0, 0, 0, 0, 0, 0, 0, 0, 0],
];

const INITIATIVE_BONUS = 3;

// ---- 对局历史（供裁判、AI 避让长将、悔棋使用） ----

export interface HistoryEntry {
  mv: Move;
  /** 走完 mv 之后是否正在将军对方 */
  isCheck: boolean;
  zobrist: bigint;
  zobristLock: bigint;
}

export class GameHistory {
  initialZobrist: bigint;
  initialZobristLock: bigint;
  entries: HistoryEntry[] = [];

  constructor(board: Board) {
    this.initialZobrist = board.zobristValue;
    this.initialZobristLock = board.zobristValueLock;
  }

  static fromMoves(initialBoard: Board, moves: Move[]): GameHistory {
    const board = initialBoard.clone();
    const history = new GameHistory(board);
    for (const mv of moves) {
      const normalized = board.normalizeMove(mv);
      board.doMove(normalized);
      history.push(normalized, board);
    }
    return history;
  }

  push(mv: Move, boardAfterMove: Board): void {
    const isCheck = boardAfterMove.isChecked(boardAfterMove.turn);
    this.entries.push({
      mv,
      isCheck,
      zobrist: boardAfterMove.zobristValue,
      zobristLock: boardAfterMove.zobristValueLock,
    });
  }

  pop(): HistoryEntry | undefined {
    return this.entries.pop();
  }

  clear(board: Board): void {
    this.initialZobrist = board.zobristValue;
    this.initialZobristLock = board.zobristValueLock;
    this.entries = [];
  }

  get length(): number {
    return this.entries.length;
  }

  isEmpty(): boolean {
    return this.entries.length === 0;
  }
}

// ---- 棋盘 ----

export class Board {
  chesses: Chess[][];
  turn: Player;
  zobristValue: bigint;
  zobristValueLock: bigint;
  selectPos: Position;
  vlRed: number;
  vlBlack: number;

  private constructor(chesses: Chess[][], turn: Player) {
    this.chesses = chesses;
    this.turn = turn;
    this.zobristValue = 0n;
    this.zobristValueLock = 0n;
    this.selectPos = new Position(-1, -1);
    this.vlRed = 0;
    this.vlBlack = 0;
  }

  static empty(): Board {
    const chesses = Array.from({ length: BOARD_HEIGHT }, () =>
      Array.from({ length: BOARD_WIDTH }, () => Chess.None),
    );
    return new Board(chesses, Player.Red);
  }

  /** 标准开局局面，红方先手 */
  static init(): Board {
    const board = Board.fromFen('rnbakabnr/9/1c5c1/p1p1p1p1p/9/9/P1P1P1P1P/1C5C1/9/RNBAKABNR w');
    return board;
  }

  static fromFen(fen: string): Board {
    const board = Board.empty();
    const parts = fen.trim().split(/\s+/);
    const pos = parts[0] ?? '';
    const rows = pos.split('/');
    for (let i = 0; i < rows.length; i++) {
      if (i >= BOARD_HEIGHT) break;
      let j = 0;
      for (const col of rows[i]) {
        if (j >= BOARD_WIDTH) break;
        const d = Number.parseInt(col, 10);
        if (!Number.isNaN(d) && /[0-9]/.test(col)) {
          j += d;
        } else {
          const chess = FEN_MAP.get(col);
          if (chess !== undefined) {
            board.setChess(new Position(i, j), chess);
          }
          j += 1;
        }
      }
    }
    if (parts[1] === 'b') {
      board.turn = Player.Black;
    }
    board.recalcZobrist();
    board.updateInitialValues();
    return board;
  }

  clone(): Board {
    const chesses = this.chesses.map((row) => row.slice());
    const b = new Board(chesses, this.turn);
    b.zobristValue = this.zobristValue;
    b.zobristValueLock = this.zobristValueLock;
    b.selectPos = this.selectPos;
    b.vlRed = this.vlRed;
    b.vlBlack = this.vlBlack;
    return b;
  }

  recalcZobrist(): void {
    this.zobristValue = ZOBRIST_TABLE.calcChesses(this.chesses, this.turn);
    this.zobristValueLock = ZOBRIST_TABLE_LOCK.calcChesses(this.chesses, this.turn);
  }

  normalizeMove(m: Move): Move {
    return new Move(this.turn, m.from, m.to, this.chessAt(m.from), this.chessAt(m.to));
  }

  applyMove(m: Move): void {
    const chess = this.chessAt(m.from);

    this.updateValue(m.player, m.from, chess, false);
    this.setChess(m.from, Chess.None);

    if (m.capture !== Chess.None) {
      const capturePlayer = m.capture.playerOf();
      if (capturePlayer !== null) {
        this.updateValue(capturePlayer, m.to, m.capture, false);
      }
    }

    this.updateValue(m.player, m.to, chess, true);
    this.setChess(m.to, chess);

    this.zobristValue = ZOBRIST_TABLE.applyMove(this.zobristValue, m);
    this.zobristValueLock = ZOBRIST_TABLE_LOCK.applyMove(this.zobristValueLock, m);
    this.turn = playerNext(m.player);
  }

  doMove(m: Move): void {
    this.applyMove(m);
  }

  undoMove(m: Move): void {
    const chess = this.chessAt(m.to);

    this.updateValue(m.player, m.to, chess, false);

    if (m.capture !== Chess.None) {
      const capturePlayer = m.capture.playerOf();
      if (capturePlayer !== null) {
        this.updateValue(capturePlayer, m.to, m.capture, true);
      }
    }

    this.updateValue(m.player, m.from, chess, true);

    this.setChess(m.from, chess);
    this.setChess(m.to, m.capture);
    this.zobristValue = ZOBRIST_TABLE.undoMove(this.zobristValue, m);
    this.zobristValueLock = ZOBRIST_TABLE_LOCK.undoMove(this.zobristValueLock, m);
    this.turn = m.player;
  }

  doNullMove(): void {
    this.turn = playerNext(this.turn);
    this.recalcZobrist();
  }

  undoNullMove(): void {
    this.turn = playerNext(this.turn);
    this.recalcZobrist();
  }

  isRepetition(historyZobrist: bigint[], threshold: number): boolean {
    const count = historyZobrist.filter((h) => h === this.zobristValue).length;
    return count >= threshold;
  }

  /** 判断当前玩家走 mv 是否触发重复局面 / 长将违例。对应 check_repetition_for_move */
  checkRepetitionForMove(history: GameHistory, mv: Move, repeatLimit: number): RepetitionStatus {
    const completeMv = this.normalizeMove(mv);
    const nextBoard = this.clone();
    nextBoard.applyMove(completeMv);

    const targetZobrist = nextBoard.zobristValue;
    const targetLock = nextBoard.zobristValueLock;
    const nextIsCheck = nextBoard.isChecked(nextBoard.turn);

    let priorCount = 0;
    let lastMatchStart: number | null = null;

    if (history.initialZobrist === targetZobrist && history.initialZobristLock === targetLock) {
      priorCount += 1;
      lastMatchStart = 0;
    }

    history.entries.forEach((entry, idx) => {
      if (entry.zobrist === targetZobrist && entry.zobristLock === targetLock) {
        priorCount += 1;
        lastMatchStart = idx + 1;
      }
    });

    if (priorCount + 1 < repeatLimit) {
      return RepetitionStatus.Allowed;
    }

    const cycleStart = lastMatchStart ?? 0;
    const mover = this.turn;
    const opponent = playerNext(mover);

    let moverHasMove = true; // 含当前候选着法
    let moverAllCheck = nextIsCheck;
    let oppHasMove = false;
    let oppAllCheck = true;

    for (const entry of history.entries.slice(cycleStart)) {
      if (entry.mv.player === mover) {
        moverHasMove = true;
        if (!entry.isCheck) moverAllCheck = false;
      } else if (entry.mv.player === opponent) {
        oppHasMove = true;
        if (!entry.isCheck) oppAllCheck = false;
      }
    }

    const moverPerpetualCheck = moverHasMove && moverAllCheck;
    const oppPerpetualCheck = oppHasMove && oppAllCheck;

    if (moverPerpetualCheck && !oppPerpetualCheck) {
      return RepetitionStatus.PerpetualCheckViolation;
    } else if (!moverPerpetualCheck && oppPerpetualCheck) {
      return RepetitionStatus.Allowed;
    } else {
      return RepetitionStatus.Draw;
    }
  }

  generateLegalMovesChecked(history: GameHistory, repeatLimit: number): Array<[Move, RepetitionStatus]> {
    const out: Array<[Move, RepetitionStatus]> = [];
    for (const m of this.generateLegalMoves(false)) {
      const status = this.checkRepetitionForMove(history, m, repeatLimit);
      if (status !== RepetitionStatus.PerpetualCheckViolation) {
        out.push([m, status]);
      }
    }
    return out;
  }

  getPlayerScore(player: Player): number {
    let score = 0;
    for (let i = 0; i < BOARD_HEIGHT; i++) {
      for (let j = 0; j < BOARD_WIDTH; j++) {
        const pos = new Position(i, j);
        const chess = this.chessAt(pos);
        if (chess.belongTo(player)) {
          const ct = chess.chessType();
          if (ct !== null) {
            score += this.getChessValue(pos, ct, player);
          }
        }
      }
    }
    return score;
  }

  chessAt(pos: Position): Chess {
    if (inBoard(pos)) {
      return this.chesses[pos.row][pos.col];
    }
    return Chess.None;
  }

  setChess(pos: Position, chess: Chess): void {
    if (inBoard(pos)) {
      this.chesses[pos.row][pos.col] = chess;
    }
  }

  countChessBetween(posa: Position, posb: Position): number {
    let count = 0;
    if (posa.row === posb.row) {
      for (let j = Math.min(posa.col, posb.col) + 1; j < Math.max(posb.col, posa.col); j++) {
        if (this.chessAt(new Position(posa.row, j)) !== Chess.None) count += 1;
      }
    } else if (posa.col === posb.col) {
      for (let i = Math.min(posa.row, posb.row) + 1; i < Math.max(posb.row, posa.row); i++) {
        if (this.chessAt(new Position(i, posa.col)) !== Chess.None) count += 1;
      }
    }
    return count;
  }

  hasChessBetween(posa: Position, posb: Position): boolean {
    return this.countChessBetween(posa, posb) > 0;
  }

  kingPosition(player: Player): Position | null {
    if (player === Player.Black) {
      for (let i = 0; i < 3; i++) {
        for (let j = 3; j < 6; j++) {
          if (this.chessAt(new Position(i, j)) === Chess.black(ChessType.King)) {
            return new Position(i, j);
          }
        }
      }
    } else {
      for (let i = 7; i < 10; i++) {
        for (let j = 3; j < 6; j++) {
          if (this.chessAt(new Position(i, j)) === Chess.red(ChessType.King)) {
            return new Position(i, j);
          }
        }
      }
    }
    return null;
  }

  kingEyeToEye(): boolean {
    const posa = this.kingPosition(Player.Red);
    if (posa === null) return false;
    const posb = this.kingPosition(Player.Black);
    if (posb === null) return false;
    return posa.col === posb.col && !this.hasChessBetween(posa, posb);
  }

  isMoveLegal(m: Move): boolean {
    if (!this.isValidMove(m)) return false;
    const tempBoard = this.clone();
    const completeMove = tempBoard.normalizeMove(m);
    tempBoard.applyMove(completeMove);
    return !tempBoard.isChecked(this.turn);
  }

  hasLegalMove(): boolean {
    const board = this.clone();
    const turn = board.turn;
    const moves = board.generateMove(false);
    for (const m of moves) {
      board.applyMove(m);
      const safe = !board.isChecked(turn);
      board.undoMove(m);
      if (safe) return true;
    }
    return false;
  }

  generateLegalMoves(captureOnly: boolean): Move[] {
    const turn = this.turn;
    const pseudoMoves = this.generateMove(captureOnly);
    const legalMoves: Move[] = [];
    for (const m of pseudoMoves) {
      this.applyMove(m);
      if (!this.isChecked(turn)) legalMoves.push(m);
      this.undoMove(m);
    }
    return legalMoves;
  }

  gameResult(): GameResult | null {
    if (this.hasLegalMove()) return null;
    return this.turn === Player.Red ? GameResult.BlackWin : GameResult.RedWin;
  }

  gameResultWithRepetition(history: GameHistory, repeatLimit: number): RepetitionGameResult | null {
    if (this.generateLegalMovesChecked(history, repeatLimit).length === 0) {
      const win = this.turn === Player.Red ? GameResult.BlackWin : GameResult.RedWin;
      return { kind: 'Win', result: win };
    }
    return null;
  }

  isCheckmate(): boolean {
    return this.isChecked(this.turn) && !this.hasLegalMove();
  }

  private isMoveValidForChessType(ct: ChessType, from: Position, to: Position): boolean {
    if (!inBoard(to) || from.eq(to)) return false;
    const rowDiff = Math.abs(from.row - to.row);
    const colDiff = Math.abs(from.col - to.col);

    switch (ct) {
      case ChessType.King:
        return rowDiff + colDiff === 1 && inPalace(to, this.turn);
      case ChessType.Advisor:
        return rowDiff === 1 && colDiff === 1 && inPalace(to, this.turn);
      case ChessType.Bishop:
        return (
          rowDiff === 2 &&
          colDiff === 2 &&
          inCountry(to.row, this.turn) &&
          this.chessAt(new Position((from.row + to.row) / 2, (from.col + to.col) / 2)) === Chess.None
        );
      case ChessType.Knight:
        if (rowDiff === 2 && colDiff === 1) {
          return this.chessAt(new Position((from.row + to.row) / 2, from.col)) === Chess.None;
        } else if (rowDiff === 1 && colDiff === 2) {
          return this.chessAt(new Position(from.row, (from.col + to.col) / 2)) === Chess.None;
        }
        return false;
      case ChessType.Rook:
        return (rowDiff === 0 || colDiff === 0) && !this.hasChessBetween(from, to);
      case ChessType.Cannon:
        if (rowDiff === 0 || colDiff === 0) {
          if (this.chessAt(to) === Chess.None) {
            return !this.hasChessBetween(from, to);
          }
          return this.countChessBetween(from, to) === 1;
        }
        return false;
      case ChessType.Pawn: {
        const forward = this.turn === Player.Red ? -1 : 1;
        if (to.row === from.row + forward && colDiff === 0) {
          return true;
        }
        return !inCountry(from.row, this.turn) && rowDiff === 0 && colDiff === 1;
      }
    }
  }

  /** 伪合法判定（不校验走后送将/王见王）。对应 is_valid_move */
  isValidMove(mv: Move): boolean {
    const from = mv.from;
    const to = mv.to;
    if (!inBoard(from) || !inBoard(to) || from.eq(to)) return false;

    const fromChess = this.chessAt(from);
    if (!fromChess.belongTo(this.turn)) return false;
    if (this.chessAt(to).belongTo(this.turn)) return false;

    const ct = fromChess.chessType();
    return ct === null ? false : this.isMoveValidForChessType(ct, from, to);
  }

  /** 某方是否被将军。对应 is_checked */
  isChecked(player: Player): boolean {
    const positionBase = this.kingPosition(player);
    if (positionBase === null) return true;
    const enemy = playerNext(player);

    // 被炮将军：用「炮在帅位能走到哪」反推攻击者
    for (const pos of this.generateMoveForChessType(ChessType.Cannon, positionBase)) {
      if (this.chessAt(pos).belongTo(enemy) && this.chessAt(pos).chessType() === ChessType.Cannon) {
        return true;
      }
    }

    // 被车将军
    for (const pos of this.generateMoveForChessType(ChessType.Rook, positionBase)) {
      if (this.chessAt(pos).belongTo(enemy) && this.chessAt(pos).chessType() === ChessType.Rook) {
        return true;
      }
    }

    // 被马将军：检查 8 个马位，且马腿（帅的斜向邻格）为空
    const knightTargets: Position[] = [];
    if (this.chessAt(positionBase.up(1).left(1)) === Chess.None) {
      knightTargets.push(positionBase.up(2).left(1));
      knightTargets.push(positionBase.up(1).left(2));
    }
    if (this.chessAt(positionBase.up(1).right(1)) === Chess.None) {
      knightTargets.push(positionBase.up(2).right(1));
      knightTargets.push(positionBase.up(1).right(2));
    }
    if (this.chessAt(positionBase.down(1).left(1)) === Chess.None) {
      knightTargets.push(positionBase.down(2).left(1));
      knightTargets.push(positionBase.down(1).left(2));
    }
    if (this.chessAt(positionBase.down(1).right(1)) === Chess.None) {
      knightTargets.push(positionBase.down(2).right(1));
      knightTargets.push(positionBase.down(1).right(2));
    }
    for (const pos of knightTargets) {
      if (this.chessAt(pos).belongTo(enemy) && this.chessAt(pos).chessType() === ChessType.Knight) {
        return true;
      }
    }

    // 被兵将军
    const pawnTargets = [
      positionBase.left(1),
      positionBase.right(1),
      player === Player.Red ? positionBase.up(1) : positionBase.down(1),
    ];
    for (const pos of pawnTargets) {
      if (this.chessAt(pos).belongTo(enemy) && this.chessAt(pos).chessType() === ChessType.Pawn) {
        return true;
      }
    }

    return this.kingEyeToEye();
  }

  /** 某棋种从某位置可达的目标格（伪合法，不含归属/九宫过滤）。对应 generate_move_for_chess_type */
  generateMoveForChessType(ct: ChessType, positionBase: Position): Position[] {
    const targets: Position[] = [];
    switch (ct) {
      case ChessType.King:
        targets.push(positionBase.up(1), positionBase.down(1), positionBase.left(1), positionBase.right(1));
        break;
      case ChessType.Advisor:
        targets.push(
          positionBase.up(1).left(1),
          positionBase.up(1).right(1),
          positionBase.down(1).left(1),
          positionBase.down(1).right(1),
        );
        break;
      case ChessType.Bishop:
        if (this.chessAt(positionBase.up(1).left(1)) === Chess.None) targets.push(positionBase.up(2).left(2));
        if (this.chessAt(positionBase.up(1).right(1)) === Chess.None) targets.push(positionBase.up(2).right(2));
        if (this.chessAt(positionBase.down(1).left(1)) === Chess.None) targets.push(positionBase.down(2).left(2));
        if (this.chessAt(positionBase.down(1).right(1)) === Chess.None) targets.push(positionBase.down(2).right(2));
        break;
      case ChessType.Knight:
        if (this.chessAt(positionBase.up(1)) === Chess.None) {
          targets.push(positionBase.up(2).left(1), positionBase.up(2).right(1));
        }
        if (this.chessAt(positionBase.down(1)) === Chess.None) {
          targets.push(positionBase.down(2).left(1), positionBase.down(2).right(1));
        }
        if (this.chessAt(positionBase.left(1)) === Chess.None) {
          targets.push(positionBase.up(1).left(2), positionBase.down(1).left(2));
        }
        if (this.chessAt(positionBase.right(1)) === Chess.None) {
          targets.push(positionBase.up(1).right(2), positionBase.down(1).right(2));
        }
        break;
      case ChessType.Rook:
        for (let delta = 1; delta < positionBase.row + 1; delta++) {
          const pos = positionBase.up(delta);
          targets.push(pos);
          if (this.chessAt(pos) !== Chess.None) break;
        }
        for (let delta = 1; delta < BOARD_HEIGHT - positionBase.row; delta++) {
          const pos = positionBase.down(delta);
          targets.push(pos);
          if (this.chessAt(pos) !== Chess.None) break;
        }
        for (let delta = 1; delta < positionBase.col + 1; delta++) {
          const pos = positionBase.left(delta);
          targets.push(pos);
          if (this.chessAt(pos) !== Chess.None) break;
        }
        for (let delta = 1; delta < BOARD_WIDTH - positionBase.col; delta++) {
          const pos = positionBase.right(delta);
          targets.push(pos);
          if (this.chessAt(pos) !== Chess.None) break;
        }
        break;
      case ChessType.Cannon: {
        const scan = (step: (d: number) => Position, limit: number) => {
          let hasChess = false;
          for (let delta = 1; delta < limit; delta++) {
            const pos = step(delta);
            if (!hasChess) {
              if (this.chessAt(pos) !== Chess.None) {
                hasChess = true;
              } else {
                targets.push(pos);
              }
            } else if (this.chessAt(pos) !== Chess.None) {
              targets.push(pos);
              break;
            }
          }
        };
        scan((d) => positionBase.up(d), positionBase.row + 1);
        scan((d) => positionBase.down(d), BOARD_HEIGHT - positionBase.row);
        scan((d) => positionBase.left(d), positionBase.col + 1);
        scan((d) => positionBase.right(d), BOARD_WIDTH - positionBase.col);
        break;
      }
      case ChessType.Pawn:
        if (!inCountry(positionBase.row, this.turn)) {
          targets.push(positionBase.left(1), positionBase.right(1));
        }
        if (this.turn === Player.Black) {
          targets.push(positionBase.down(1));
        } else {
          targets.push(positionBase.up(1));
        }
        break;
    }
    return targets;
  }

  /** 生成当前玩家所有伪合法走子。对应 generate_move */
  generateMove(captureOnly: boolean): Move[] {
    const moves: Move[] = [];
    for (let i = 0; i < BOARD_HEIGHT; i++) {
      for (let j = 0; j < BOARD_WIDTH; j++) {
        const positionBase = new Position(i, j);
        const chess = this.chessAt(positionBase);
        if (!chess.belongTo(this.turn)) continue;
        const ct = chess.chessType();
        if (ct === null) continue;

        const targets = this.generateMoveForChessType(ct, positionBase);
        const moveBase = new Move(this.turn, positionBase, positionBase, chess, Chess.None);
        for (const target of targets) {
          let valid: boolean;
          if (ct === ChessType.King || ct === ChessType.Advisor) {
            valid = inPalace(target, this.turn);
          } else if (ct === ChessType.Bishop) {
            valid = inCountry(target.row, this.turn) && inBoard(target);
          } else {
            valid = inBoard(target);
          }
          if (!valid) continue;

          const targetChess = this.chessAt(target);
          if (!targetChess.belongTo(this.turn) && (!captureOnly || targetChess.chessType() !== null)) {
            moves.push(moveBase.withTarget(target, targetChess));
          }
        }
      }
    }
    return moves;
  }

  /** 评估函数：正数表示 player 优势。对应 evaluate */
  evaluate(player: Player): number {
    if (player === Player.Red) {
      return this.vlRed - this.vlBlack + INITIATIVE_BONUS;
    }
    return this.vlBlack - this.vlRed + INITIATIVE_BONUS;
  }

  private getChessValue(posIn: Position, chessType: ChessType, player: Player): number {
    const pos = player === Player.Black ? posIn.flip() : posIn;
    switch (chessType) {
      case ChessType.King: return KING_VALUE_TABLE[pos.row][pos.col];
      case ChessType.Advisor: return ADVISOR_VALUE_TABLE[pos.row][pos.col];
      case ChessType.Bishop: return BISHOP_VALUE_TABLE[pos.row][pos.col];
      case ChessType.Knight: return KNIGHT_VALUE_TABLE[pos.row][pos.col];
      case ChessType.Rook: return ROOK_VALUE_TABLE[pos.row][pos.col];
      case ChessType.Cannon: return CANNON_VALUE_TABLE[pos.row][pos.col];
      case ChessType.Pawn: return PAWN_VALUE_TABLE[pos.row][pos.col];
    }
  }

  private updateValue(player: Player, pos: Position, chess: Chess, isAdd: boolean): void {
    const ct = chess.chessType();
    if (ct === null) return;
    const val = this.getChessValue(pos, ct, player) + materialValue(ct);
    if (player === Player.Red) {
      this.vlRed += isAdd ? val : -val;
    } else {
      this.vlBlack += isAdd ? val : -val;
    }
  }

  private updateInitialValues(): void {
    this.vlRed = 0;
    this.vlBlack = 0;
    for (let i = 0; i < BOARD_HEIGHT; i++) {
      for (let j = 0; j < BOARD_WIDTH; j++) {
        const pos = new Position(i, j);
        const chess = this.chessAt(pos);
        const player = chess.playerOf();
        if (player !== null) {
          this.updateValue(player, pos, chess, true);
        }
      }
    }
  }
}
