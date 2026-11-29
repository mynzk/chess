/*
 * UCCI 引擎 —— 对应 Rust: engine.rs（含开局库查询 + UCCI 协议 + go）
 */

import { Board } from './board.ts';
import { FEN_MAP, Player, ZOBRIST_TABLE, ZOBRIST_TABLE_LOCK } from './constant.ts';
import { SearchState } from './search.ts';
import { BOARD_HEIGHT, BOARD_WIDTH, Chess, Move, Position } from './types.ts';

export interface PreLoad {
  zobristValue: bigint;
  zobristValueCheck: bigint;
  bestMove: string;
  weight: number;
}

export class UCCIEngine {
  board: Board;
  book: PreLoad[];
  searchState: SearchState;

  /**
   * 对应 Rust UCCIEngine::new(book_data: Option<&str>)
   * bookData 为 BOOK.DAT 的完整文本；传 null 则不加载开局库。
   */
  constructor(bookData: string | null) {
    this.board = Board.init();
    this.searchState = new SearchState();
    this.book = [];

    if (bookData !== null) {
      const start = Date.now();
      console.log('⏳ 开始解析开局库...');

      for (const raw of bookData.split('\n')) {
        const line = raw.trim();
        if (line.length === 0) continue;
        // splitn(3, " ")：move weight fen
        const first = line.indexOf(' ');
        if (first < 0) continue;
        const second = line.indexOf(' ', first + 1);
        if (second < 0) continue;
        const m = line.slice(0, first);
        const weightStr = line.slice(first + 1, second);
        const fen = line.slice(second + 1);

        const parsed = UCCIEngine.parseFenForZobrist(fen);
        if (parsed === null) continue;
        const weight = Number.parseInt(weightStr, 10);
        if (Number.isNaN(weight)) continue;

        this.book.push({
          zobristValue: parsed[0],
          zobristValueCheck: parsed[1],
          bestMove: m,
          weight,
        });
      }

      // 按主哈希排序，便于二分查找
      this.book.sort((a, b) => (a.zobristValue < b.zobristValue ? -1 : a.zobristValue > b.zobristValue ? 1 : 0));

      const elapsed = (Date.now() - start) / 1000;
      console.log(`✅ 开局库加载完成，共加载${this.book.length}个局面，耗时 ${elapsed.toFixed(2)}秒`);
    }
  }

  /** 轻量 FEN → (zobrist, zobrist_lock)，不构造 Board。对应 parse_fen_for_zobrist */
  static parseFenForZobrist(fen: string): [bigint, bigint] | null {
    const chesses: Chess[][] = Array.from({ length: BOARD_HEIGHT }, () =>
      Array.from({ length: BOARD_WIDTH }, () => Chess.None),
    );
    const parts = fen.split(' ');
    const pos = parts[0];
    if (pos === undefined) return null;

    let i = 0;
    for (const row of pos.split('/')) {
      let j = 0;
      for (const col of row) {
        if (/[0-9]/.test(col)) {
          j += Number.parseInt(col, 10);
        } else {
          const chess = FEN_MAP.get(col);
          if (chess !== undefined && i < 10 && j < 9) {
            chesses[i][j] = chess;
          }
          j += 1;
        }
      }
      i += 1;
    }

    const turn = parts[1];
    if (turn === undefined) return null;
    const player = turn === 'b' ? Player.Black : Player.Red;

    const zobristValue = ZOBRIST_TABLE.calcChesses(chesses, player);
    const zobristValueLock = ZOBRIST_TABLE_LOCK.calcChesses(chesses, player);
    return [zobristValue, zobristValueLock];
  }

  /** 查开局库，命中则随机返回一个着法串。对应 search_in_book */
  searchInBook(): string | null {
    if (this.book.length === 0) return null;

    // binary_search_by：命中则取该项（Rust 至多拿到 1 个），再用 lock 校验
    const idx = this.binarySearchZobrist(this.board.zobristValue);
    if (idx < 0) return null;
    const entry = this.book[idx];
    if (entry.zobristValueCheck !== this.board.zobristValueLock) return null;

    // candidates 长度为 1，随机 index 仍落在它身上
    return entry.bestMove;
  }

  private binarySearchZobrist(target: bigint): number {
    let lo = 0;
    let hi = this.book.length - 1;
    while (lo <= hi) {
      const mid = (lo + hi) >> 1;
      const v = this.book[mid].zobristValue;
      if (v === target) return mid;
      if (v < target) lo = mid + 1;
      else hi = mid - 1;
    }
    return -1;
  }

  getBookMove(): Move | null {
    const moveStr = this.searchInBook();
    return moveStr === null ? null : this.parseMoveString(moveStr);
  }

  private parseMoveString(moveStr: string): Move | null {
    if (moveStr.length !== 4) return null;
    const from = Position.fromUcci(moveStr.slice(0, 2));
    const to = Position.fromUcci(moveStr.slice(2));
    const m = new Move(this.board.turn, from, to, this.board.chessAt(from), this.board.chessAt(to));
    return this.board.isMoveLegal(m) ? m : null;
  }

  hasBookMove(): boolean {
    return this.searchInBook() !== null;
  }

  info(): void {
    console.log('id name nchess-ts 1.0');
    console.log('id copyright 2021-2022 www.nealian.cn');
    console.log('id author nealian');
    console.log('option usemillisec type check');
    console.log('ucciok');
  }

  isReady(): void {
    console.log('readyok');
  }

  /** 解析 position 指令。对应 position（Rust 用正则，这里等价手写解析） */
  position(param: string): void {
    const movesSplit = param.split(' moves ');
    const head = movesSplit[0].trim();
    const movesPart = movesSplit[1];

    if (head.startsWith('fen ')) {
      this.board = Board.fromFen(head.slice(4));
      this.searchState.reset();
    } else if (head === 'startpos') {
      this.board = Board.init();
      this.searchState.reset();
    }

    if (movesPart !== undefined) {
      for (const mStr of movesPart.trim().split(/\s+/)) {
        if (mStr.length < 4) continue;
        const from = Position.fromUcci(mStr.slice(0, 2));
        const to = Position.fromUcci(mStr.slice(2, 4));
        const m = new Move(this.board.turn, from, to, this.board.chessAt(from), this.board.chessAt(to));
        if (this.board.isMoveLegal(m)) {
          this.searchState.pushMove(this.board, m);
        }
      }
    }
  }

  /** 执行搜索并输出最佳走子。对应 go */
  go(depth: number): void {
    const bookMove = this.searchInBook();
    if (bookMove !== null) {
      console.log(`bestmove ${bookMove}`);
      return;
    }
    const [value, bestMove] = this.searchState.iterativeDeepening(this.board, depth);
    if (bestMove !== null && bestMove.isValid()) {
      console.log(`bestmove ${bestMove.from.toUcci()}${bestMove.to.toUcci()} value ${value}`);
      return;
    }
    console.log('nobestmove');
  }

  static quit(): void {
    console.log('bye');
  }
}
