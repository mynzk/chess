/*
 * 基础类型 —— 对应 Rust: board.rs 顶部的 Chess / ChessType / Player / Position / Move
 *
 * 说明：Rust 里这些类型和棋盘尺寸都定义在 board.rs，zobrist.rs 再从 board 引用。
 * TS 为了打断 constant <-> board <-> zobrist 的循环依赖，把「无依赖的纯类型」抽到本文件。
 * 逻辑与 Rust 完全一致。
 */

export const BOARD_WIDTH = 9;
export const BOARD_HEIGHT = 10;

/** 棋子种类，枚举数值与 Rust ChessType::value() 完全一致（King=0 … Pawn=6） */
export enum ChessType {
  King = 0,    // 帅
  Advisor = 1, // 士
  Bishop = 2,  // 相
  Knight = 3,  // 马
  Rook = 4,    // 车
  Cannon = 5,  // 炮
  Pawn = 6,    // 兵
}

/** 对应 Rust ChessType::material_value() */
export function materialValue(ct: ChessType): number {
  switch (ct) {
    case ChessType.King: return 10000;
    case ChessType.Advisor: return 20;
    case ChessType.Bishop: return 20;
    case ChessType.Knight: return 90;
    case ChessType.Rook: return 200;
    case ChessType.Cannon: return 100;
    case ChessType.Pawn: return 10;
  }
}

/** 玩家，Player::value() → Red=0 / Black=1 */
export enum Player {
  Red = 0,
  Black = 1,
}

export function playerNext(p: Player): Player {
  return p === Player.Red ? Player.Black : Player.Red;
}

/*
 * Chess —— 对应 Rust 的 `enum Chess { Black(ChessType), Red(ChessType), None }`
 *
 * 实现方式：15 个驻留(intern)的不可变实例（None + 2×7），因此可以安全地用 === / !== 比较，
 * 等价于 Rust 的 `#[derive(PartialEq)]` + `== Chess::None`。
 */
export class Chess {
  private constructor(
    readonly player: Player | null,
    readonly type: ChessType | null,
    readonly id: number,
  ) {}

  static readonly None = new Chess(null, null, 0);

  // 驻留表：index = player*7 + type，id = index + 1
  private static readonly registry: Chess[] = (() => {
    const arr: Chess[] = [];
    for (const player of [Player.Red, Player.Black]) {
      for (let t = ChessType.King; t <= ChessType.Pawn; t++) {
        const idx = player * 7 + t;
        arr[idx] = new Chess(player, t, idx + 1);
      }
    }
    return arr;
  })();

  static of(player: Player, type: ChessType): Chess {
    return Chess.registry[player * 7 + type];
  }

  static red(type: ChessType): Chess {
    return Chess.of(Player.Red, type);
  }

  static black(type: ChessType): Chess {
    return Chess.of(Player.Black, type);
  }

  chessType(): ChessType | null {
    return this.type;
  }

  playerOf(): Player | null {
    return this.player;
  }

  belongTo(player: Player): boolean {
    return this.player === player;
  }

  value(): number {
    return this.type === null ? 0 : this.type;
  }

  materialValue(): number {
    return this.type === null ? 0 : materialValue(this.type);
  }
}

/** 坐标。row/col 从 0 开始，红方在下（row 大），黑方在上（row 小）。对应 Rust Position */
export class Position {
  constructor(
    readonly row: number,
    readonly col: number,
  ) {}

  up(delta: number): Position {
    return new Position(this.row - delta, this.col);
  }
  down(delta: number): Position {
    return new Position(this.row + delta, this.col);
  }
  left(delta: number): Position {
    return new Position(this.row, this.col - delta);
  }
  right(delta: number): Position {
    return new Position(this.row, this.col + delta);
  }
  flip(): Position {
    return new Position(BOARD_HEIGHT - 1 - this.row, BOARD_WIDTH - 1 - this.col);
  }

  eq(o: Position): boolean {
    return this.row === o.row && this.col === o.col;
  }

  /** Rust `From<(i32,i32)>`：注意它会交换 —— row = value.1, col = value.0 */
  static fromTuple(a: number, b: number): Position {
    return new Position(b, a);
  }

  /** UCCI 坐标串，如 "b2" → Position。对应 Rust `impl From<&str> for Position` */
  static fromUcci(m: string): Position {
    const c0 = m.charCodeAt(0);
    const c1 = m.charCodeAt(1);
    if (
      m.length < 2 ||
      c0 < 'a'.charCodeAt(0) || c0 > 'i'.charCodeAt(0) ||
      c1 < '0'.charCodeAt(0) || c1 > '9'.charCodeAt(0)
    ) {
      throw new Error(`Invalid UCCI position string: ${m}`);
    }
    return new Position(
      BOARD_HEIGHT - 1 - (c1 - '0'.charCodeAt(0)),
      c0 - 'a'.charCodeAt(0),
    );
  }

  /** 对应 Rust Position::to_string()，输出如 "b2" */
  toUcci(): string {
    const colCh = String.fromCharCode(this.col + 'a'.charCodeAt(0));
    const rowCh = String.fromCharCode(BOARD_HEIGHT - 1 - this.row + '0'.charCodeAt(0));
    return `${colCh}${rowCh}`;
  }
}

/** 一次走子。对应 Rust Move */
export class Move {
  constructor(
    public player: Player,
    public from: Position,
    public to: Position,
    public chess: Chess,
    public capture: Chess,
  ) {}

  static stay(): Move {
    return new Move(Player.Red, new Position(0, 0), new Position(0, 0), Chess.None, Chess.None);
  }

  isValid(): boolean {
    return this.chess !== Chess.None && !this.from.eq(this.to);
  }

  withTarget(to: Position, capture: Chess): Move {
    return new Move(this.player, this.from, to, this.chess, capture);
  }

  /** 对应 Rust 对 Move 的 `#[derive(PartialEq)]`（逐字段比较） */
  eq(o: Move): boolean {
    return (
      this.player === o.player &&
      this.from.eq(o.from) &&
      this.to.eq(o.to) &&
      this.chess === o.chess &&
      this.capture === o.capture
    );
  }

  clone(): Move {
    return new Move(this.player, this.from, this.to, this.chess, this.capture);
  }
}
