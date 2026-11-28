/*
 * 详细中文注释 - 象棋棋盘模块（Board 与棋子表示）
 *
 * 设计要点
 * - 棋盘尺寸为 9 列 x 10 行，红方在下，黑方在上
 * - 棋子用 Chess 枚举表示，分黑方/红方与具体棋种；Chess::None 表示空格
 * - ChessType 定义了具体棋子的类型（King/Advisor/Bishop/Knight/Rook/Cannon/Pawn）及其属性
 * - Player 表示当前轮到的玩家（Red/Black）
 * - Position 表示棋子在棋盘上的坐标，行列从 0 开始，内部实现与坐标系紧密绑定
 * - Move 记录一次落子信息，包括起点、终点、走子的棋种以及吃子信息
 * - Board 保存当前局面的状态：棋子排布、轮到哪一方、增量评估值、Zobrist 哈希量等
 * - GameHistory 记录对局历史局面哈希与将军标记，用于长将违例与重复判和
 *
 * 主要功能
 * - 初始化棋盘、从 FEN/类 FEN 字符串加载局面
 * - 移动的应用、撤销、空着、以及合法/伪合法走法的判定
 * - 走法生成：
 *   - generate_move：生成伪合法走法（供搜索高效使用，未过滤送将/王见王）
 *   - generate_legal_moves：生成严格合法走法（已过滤送将与王见王）
 *   - generate_legal_moves_checked：结合历史记录过滤掉长将违例的合法走法
 * - 重复与长将判定：
 *   - check_repetition_for_move：区分单方长将（必须变着）、被迫应将（允许）与闲着/互将重复（判和）
 * - 评估函数：
 *   - 基于子力价值 (Material) 和 位置价值表 (Piece-Square Tables)
 *   - 价值表已与 xq-web 引擎完全同步
 * - Zobrist 哈希：包含棋子布局与当前回合方 (Turn) 信息
 *
 * 注意
 * - 本模块核心逻辑（搜索、评估、哈希）已与 xq-web (TypeScript) 版本高度对齐，以保证棋力表现
 */

use crate::constant::{FEN_MAP, ZOBRIST_TABLE, ZOBRIST_TABLE_LOCK};

pub const BOARD_WIDTH: i32 = 9;
pub const BOARD_HEIGHT: i32 = 10;

/// 象棋默认重复局面判罚阈值（同一局面累计出现 3 次触发）
pub const DEFAULT_REPEAT_LIMIT: usize = 3;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Chess {
    Black(ChessType),
    Red(ChessType),
    None,
}

impl Chess {
    pub fn value(&self) -> i32 {
        match self.chess_type() {
            Some(ct) => ct.value(),
            None => 0,
        }
    }
    pub fn material_value(&self) -> i32 {
        match self.chess_type() {
            Some(ct) => ct.material_value(),
            None => 0,
        }
    }
    pub fn belong_to(&self, player: Player) -> bool {
        Some(player) == self.player()
    }
    pub fn chess_type(&self) -> Option<ChessType> {
        match self {
            Chess::Black(ct) => Some(*ct),
            Chess::Red(ct) => Some(*ct),
            Chess::None => None,
        }
    }
    pub fn player(&self) -> Option<Player> {
        match self {
            Chess::Black(_) => Some(Player::Black),
            Chess::Red(_) => Some(Player::Red),
            Chess::None => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ChessType {
    King,    // 帅
    Advisor, // 士
    Bishop,  // 相
    Knight,  // 马
    Rook,    // 车
    Cannon,  // 炮
    Pawn,    // 兵
}

impl ChessType {
    pub fn value(&self) -> i32 {
        match self {
            ChessType::King => 0,
            ChessType::Advisor => 1,
            ChessType::Bishop => 2,
            ChessType::Knight => 3,
            ChessType::Rook => 4,
            ChessType::Cannon => 5,
            ChessType::Pawn => 6,
        }
    }

    pub fn material_value(&self) -> i32 {
        match self {
            ChessType::King => 10000,
            ChessType::Advisor => 20,
            ChessType::Bishop => 20,
            ChessType::Knight => 90,
            ChessType::Rook => 200,
            ChessType::Cannon => 100,
            ChessType::Pawn => 10,
        }
    }

    pub fn type_value(&self) -> i32 {
        self.material_value()
    }

    pub fn move_value(&self) -> i32 {
        match self {
            ChessType::King => 1,
            ChessType::Advisor => 2,
            ChessType::Bishop => 2,
            ChessType::Knight => 5,
            ChessType::Rook => 6,
            ChessType::Cannon => 4,
            ChessType::Pawn => 3,
        }
    }

    pub fn name_value(&self) -> &'static str {
        match self {
            ChessType::King => "帅",
            ChessType::Advisor => "士",
            ChessType::Bishop => "相",
            ChessType::Knight => "马",
            ChessType::Rook => "车",
            ChessType::Cannon => "炮",
            ChessType::Pawn => "兵",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Player {
    Red,
    Black,
}

impl Player {
    pub fn value(&self) -> i32 {
        if self == &Player::Red { 0 } else { 1 }
    }
    pub fn next(&self) -> Player {
        if self == &Player::Red {
            Player::Black
        } else {
            Player::Red
        }
    }
}

/// 对局结果：由「当前轮到走棋的一方是否还有合法着法」判定。
/// 中国象棋中，轮到走棋的一方若无合法着法（被将死或困毙），该方告负。
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum GameResult {
    /// 红方胜（黑方被将死、困毙或长将违例判负）
    RedWin,
    /// 黑方胜（红方被将死、困毙或长将违例判负）
    BlackWin,
}

impl GameResult {
    /// 返回胜方
    pub fn winner(&self) -> Player {
        match self {
            GameResult::RedWin => Player::Red,
            GameResult::BlackWin => Player::Black,
        }
    }
}

/// 重复局面判定结果
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum RepetitionStatus {
    /// 允许走子（未达重复阈值，或本方处于被迫应将状态）
    Allowed,
    /// 本方单方长将违例，禁止走这一步，必须变着
    PerpetualCheckViolation,
    /// 双方均未长将（闲着循环）或双方互将，达到重复次数，应判和棋
    Draw,
}

/// 结合重复局面判定的终局结果
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum RepetitionGameResult {
    /// 分出胜负（将死 / 困毙 / 无非长将合法着法而判负）
    Win(GameResult),
    /// 重复局面和棋
    Draw,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Position {
    pub row: i32,
    pub col: i32,
}

impl From<(i32, i32)> for Position {
    fn from(value: (i32, i32)) -> Self {
        Position {
            row: value.1,
            col: value.0,
        }
    }
}

impl Position {
    pub fn new(row: i32, col: i32) -> Self {
        Position { row, col }
    }
    pub fn up(&self, delta: i32) -> Self {
        Position::new(self.row - delta, self.col)
    }
    pub fn down(&self, delta: i32) -> Self {
        Position::new(self.row + delta, self.col)
    }
    pub fn left(&self, delta: i32) -> Self {
        Position::new(self.row, self.col - delta)
    }
    pub fn right(&self, delta: i32) -> Self {
        Position::new(self.row, self.col + delta)
    }
    pub fn flip(&self) -> Self {
        Position::new(BOARD_HEIGHT - 1 - self.row, BOARD_WIDTH - 1 - self.col)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Move {
    pub player: Player, // 玩家
    pub from: Position, // 起手位置
    pub to: Position,   // 落子位置
    pub chess: Chess,   // 所走棋子
    pub capture: Chess, // 这一步吃的子
}

impl Move {
    pub fn stay() -> Move {
        Move {
            player: Player::Red,
            from: Position::new(0, 0),
            to: Position::new(0, 0),
            chess: Chess::None,
            capture: Chess::None,
        }
    }
    pub fn is_valid(&self) -> bool {
        self.chess != Chess::None && self.from != self.to
    }
    pub fn with_target(&self, to: Position, capture: Chess) -> Move {
        Move {
            player: self.player,
            from: self.from,
            to,
            chess: self.chess,
            capture,
        }
    }
}

impl From<&str> for Position {
    fn from(m: &str) -> Self {
        let mb = m.as_bytes();
        assert!(
            mb.len() >= 2
                && (b'a'..=b'i').contains(&mb[0])
                && (b'0'..=b'9').contains(&mb[1]),
            "Invalid UCCI position string: {}",
            m
        );
        Position::new(
            BOARD_HEIGHT - 1 - (mb[1] - b'0') as i32,
            (mb[0] - b'a') as i32,
        )
    }
}

impl ToString for Position {
    fn to_string(&self) -> String {
        format!(
            "{}{}",
            char::from_u32((self.col as u8 + b'a') as u32).unwrap(),
            char::from_u32(((BOARD_HEIGHT as u8 - 1 - self.row as u8) + b'0') as u32).unwrap()
        )
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum HashFlag {
    Alpha, // Score is an upper bound (Fail-low)
    Beta,  // Score is a lower bound (Fail-high)
    Exact, // Score is exact (PV node)
}

#[derive(Clone, Debug)]
pub struct Record {
    pub value: i32,
    pub depth: i32,
    pub flag: HashFlag,
    pub best_move: Option<Move>,
    pub zobrist_lock: u64,
}

#[derive(Clone, Debug)]
pub struct HistoryEntry {
    pub mv: Move,
    /// 走完 mv 之后，是否正在将军对方
    pub is_check: bool,
    /// 走完 mv 后的局面 Zobrist 哈希（含走棋方）
    pub zobrist: u64,
    pub zobrist_lock: u64,
}

/// 对局历史记录（供 UI 裁判、AI 根节点避让长将、以及悔棋使用）
#[derive(Clone, Debug)]
pub struct GameHistory {
    pub initial_zobrist: u64,
    pub initial_zobrist_lock: u64,
    pub entries: Vec<HistoryEntry>,
}

impl GameHistory {
    pub fn new(board: &Board) -> Self {
        Self {
            initial_zobrist: board.zobrist_value,
            initial_zobrist_lock: board.zobrist_value_lock,
            entries: Vec::new(),
        }
    }

    /// 从初始棋盘和着法序列重建历史记录
    pub fn from_moves(initial_board: &Board, moves: &[Move]) -> Self {
        let mut board = initial_board.clone();
        let mut history = Self::new(&board);
        for mv in moves {
            let normalized = board.normalize_move(mv);
            board.do_move(&normalized);
            history.push(normalized, &board);
        }
        history
    }

    /// 实际落子后调用（传入落子后的 board）
    pub fn push(&mut self, mv: Move, board_after_move: &Board) {
        let is_check = board_after_move.is_checked(board_after_move.turn);
        self.entries.push(HistoryEntry {
            mv,
            is_check,
            zobrist: board_after_move.zobrist_value,
            zobrist_lock: board_after_move.zobrist_value_lock,
        });
    }

    /// 悔棋回手时调用
    pub fn pop(&mut self) -> Option<HistoryEntry> {
        self.entries.pop()
    }

    /// 重新开始时清空历史
    pub fn clear(&mut self, board: &Board) {
        self.initial_zobrist = board.zobrist_value;
        self.initial_zobrist_lock = board.zobrist_value_lock;
        self.entries.clear();
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[derive(Clone, Debug)]
pub struct Board {
    // 9×10的棋盘，红方在下，黑方在上
    pub chesses: [[Chess; BOARD_WIDTH as usize]; BOARD_HEIGHT as usize],
    pub turn: Player,
    pub zobrist_value: u64,
    pub zobrist_value_lock: u64,
    /// 选中的棋子位置
    pub select_pos: Position,
    /// 评估值（红方/黑方）
    pub vl_red: i32,
    pub vl_black: i32,
}

// 棋子是否在棋盘内
pub fn in_board(pos: Position) -> bool {
    pos.row >= 0 && pos.row < BOARD_HEIGHT && pos.col >= 0 && pos.col < BOARD_WIDTH
}

// 棋子是否在玩家的楚河汉界以内（调用方需保证 row 在棋盘范围内）
pub fn in_country(row: i32, player: Player) -> bool {
    if !(0..BOARD_HEIGHT).contains(&row) {
        return false;
    }
    let base_row = if player == Player::Red {
        BOARD_HEIGHT - 1
    } else {
        0
    };
    (row - base_row).abs() < BOARD_HEIGHT / 2
}

// 棋子是否在九宫格内
pub fn in_palace(pos: Position, player: Player) -> bool {
    if player == Player::Black {
        pos.row >= 0 && pos.row < 3 && pos.col >= 3 && pos.col < 6
    } else {
        pos.row >= 7 && pos.row < BOARD_HEIGHT && pos.col >= 3 && pos.col < 6
    }
}

const KING_VALUE_TABLE: [[i32; BOARD_WIDTH as usize]; BOARD_HEIGHT as usize] = [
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

const ADVISOR_VALUE_TABLE: [[i32; BOARD_WIDTH as usize]; BOARD_HEIGHT as usize] = [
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

const BISHOP_VALUE_TABLE: [[i32; BOARD_WIDTH as usize]; BOARD_HEIGHT as usize] = [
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

const ROOK_VALUE_TABLE: [[i32; BOARD_WIDTH as usize]; BOARD_HEIGHT as usize] = [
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

const KNIGHT_VALUE_TABLE: [[i32; BOARD_WIDTH as usize]; BOARD_HEIGHT as usize] = [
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

const CANNON_VALUE_TABLE: [[i32; BOARD_WIDTH as usize]; BOARD_HEIGHT as usize] = [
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

const PAWN_VALUE_TABLE: [[i32; BOARD_WIDTH as usize]; BOARD_HEIGHT as usize] = [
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

const INITIATIVE_BONUS: i32 = 3;

impl Board {
    // 初始化标准象棋开局局面
    // 返回一个新的 Board 实例，棋子按标准布局摆放，红方先手
    pub fn init() -> Self {
        let mut board = Board {
            chesses: [
                [
                    Chess::Black(ChessType::Rook),
                    Chess::Black(ChessType::Knight),
                    Chess::Black(ChessType::Bishop),
                    Chess::Black(ChessType::Advisor),
                    Chess::Black(ChessType::King),
                    Chess::Black(ChessType::Advisor),
                    Chess::Black(ChessType::Bishop),
                    Chess::Black(ChessType::Knight),
                    Chess::Black(ChessType::Rook),
                ],
                [
                    Chess::None,
                    Chess::None,
                    Chess::None,
                    Chess::None,
                    Chess::None,
                    Chess::None,
                    Chess::None,
                    Chess::None,
                    Chess::None,
                ],
                [
                    Chess::None,
                    Chess::Black(ChessType::Cannon),
                    Chess::None,
                    Chess::None,
                    Chess::None,
                    Chess::None,
                    Chess::None,
                    Chess::Black(ChessType::Cannon),
                    Chess::None,
                ],
                [
                    Chess::Black(ChessType::Pawn),
                    Chess::None,
                    Chess::Black(ChessType::Pawn),
                    Chess::None,
                    Chess::Black(ChessType::Pawn),
                    Chess::None,
                    Chess::Black(ChessType::Pawn),
                    Chess::None,
                    Chess::Black(ChessType::Pawn),
                ],
                [
                    Chess::None,
                    Chess::None,
                    Chess::None,
                    Chess::None,
                    Chess::None,
                    Chess::None,
                    Chess::None,
                    Chess::None,
                    Chess::None,
                ],
                [
                    Chess::None,
                    Chess::None,
                    Chess::None,
                    Chess::None,
                    Chess::None,
                    Chess::None,
                    Chess::None,
                    Chess::None,
                    Chess::None,
                ],
                [
                    Chess::Red(ChessType::Pawn),
                    Chess::None,
                    Chess::Red(ChessType::Pawn),
                    Chess::None,
                    Chess::Red(ChessType::Pawn),
                    Chess::None,
                    Chess::Red(ChessType::Pawn),
                    Chess::None,
                    Chess::Red(ChessType::Pawn),
                ],
                [
                    Chess::None,
                    Chess::Red(ChessType::Cannon),
                    Chess::None,
                    Chess::None,
                    Chess::None,
                    Chess::None,
                    Chess::None,
                    Chess::Red(ChessType::Cannon),
                    Chess::None,
                ],
                [
                    Chess::None,
                    Chess::None,
                    Chess::None,
                    Chess::None,
                    Chess::None,
                    Chess::None,
                    Chess::None,
                    Chess::None,
                    Chess::None,
                ],
                [
                    Chess::Red(ChessType::Rook),
                    Chess::Red(ChessType::Knight),
                    Chess::Red(ChessType::Bishop),
                    Chess::Red(ChessType::Advisor),
                    Chess::Red(ChessType::King),
                    Chess::Red(ChessType::Advisor),
                    Chess::Red(ChessType::Bishop),
                    Chess::Red(ChessType::Knight),
                    Chess::Red(ChessType::Rook),
                ],
            ],
            turn: Player::Red,
            zobrist_value: 0,
            zobrist_value_lock: 0,
            select_pos: Position { row: -1, col: -1 },
            vl_red: 0,
            vl_black: 0,
        };
        board.update_initial_values();
        board.recalc_zobrist();
        board
    }

    pub fn empty() -> Self {
        Board {
            chesses: [[Chess::None; BOARD_WIDTH as usize]; BOARD_HEIGHT as usize],
            turn: Player::Red,
            zobrist_value: 0,
            zobrist_value_lock: 0,
            select_pos: Position { row: -1, col: -1 },
            vl_red: 0,
            vl_black: 0,
        }
    }

    pub fn from_fen(fen: &str) -> Self {
        let mut board = Board::empty();
        let mut parts = fen.split_whitespace();
        let pos = parts.next().unwrap_or("");
        for (i, row) in pos.split('/').enumerate() {
            if (i as i32) >= BOARD_HEIGHT {
                break;
            }
            let mut j = 0;
            for col in row.chars() {
                if j >= BOARD_WIDTH {
                    break;
                }
                if let Some(d) = col.to_digit(10) {
                    j += d as i32;
                } else {
                    if let Some(chess) = FEN_MAP.get(&col) {
                        board.set_chess(Position::new(i as i32, j), *chess);
                    }
                    j += 1;
                }
            }
        }
        if let Some("b") = parts.next() {
            board.turn = Player::Black;
        }
        board.recalc_zobrist();
        board.update_initial_values();
        board
    }

    // 根据当前局面全量刷新 Zobrist 哈希
    pub fn recalc_zobrist(&mut self) {
        self.zobrist_value = ZOBRIST_TABLE.calc_chesses(&self.chesses, self.turn);
        self.zobrist_value_lock = ZOBRIST_TABLE_LOCK.calc_chesses(&self.chesses, self.turn);
    }

    // 按当前棋盘状态补齐走法的 player / chess / capture 字段
    pub fn normalize_move(&self, m: &Move) -> Move {
        Move {
            player: self.turn,
            from: m.from,
            to: m.to,
            chess: self.chess_at(m.from),
            capture: self.chess_at(m.to),
        }
    }

    // 将走子应用到棋盘并增量更新评估值与 Zobrist 哈希
    // 注意：调用方需确保 m 的 player / chess / capture 与当前局面一致（可用 normalize_move 生成）
    pub fn apply_move(&mut self, m: &Move) {
        let chess = self.chess_at(m.from);

        // 增量更新评估值：移除起点的棋子价值
        self.update_value(m.player, m.from, chess, false);
        self.set_chess(m.from, Chess::None);

        // 如果有吃子，移除被吃棋子的价值
        if m.capture != Chess::None {
            if let Some(capture_player) = m.capture.player() {
                self.update_value(capture_player, m.to, m.capture, false);
            }
        }

        // 增量更新评估值：添加终点的棋子价值
        self.update_value(m.player, m.to, chess, true);
        self.set_chess(m.to, chess);

        self.zobrist_value = ZOBRIST_TABLE.apply_move(self.zobrist_value, m);
        self.zobrist_value_lock = ZOBRIST_TABLE_LOCK.apply_move(self.zobrist_value_lock, m);
        self.turn = m.player.next();
    }

    // 执行走子（历史记录请通过 GameHistory::push 维护）
    pub fn do_move(&mut self, m: &Move) {
        self.apply_move(m);
    }

    // 撤销走子并增量恢复棋盘、评估值与 Zobrist 哈希
    pub fn undo_move(&mut self, m: &Move) {
        let chess = self.chess_at(m.to);

        // 反向恢复增量评估值
        self.update_value(m.player, m.to, chess, false);

        if m.capture != Chess::None {
            if let Some(capture_player) = m.capture.player() {
                self.update_value(capture_player, m.to, m.capture, true);
            }
        }

        self.update_value(m.player, m.from, chess, true);

        self.set_chess(m.from, chess);
        self.set_chess(m.to, m.capture);
        self.zobrist_value = ZOBRIST_TABLE.undo_move(self.zobrist_value, m);
        self.zobrist_value_lock = ZOBRIST_TABLE_LOCK.undo_move(self.zobrist_value_lock, m);
        self.turn = m.player;
    }

    // 执行空着 (Null Move)：交换走棋方并同步更新 Zobrist 哈希
    pub fn do_null_move(&mut self) {
        self.turn = self.turn.next();
        self.recalc_zobrist();
    }

    // 撤销空着：恢复走棋方并同步恢复 Zobrist 哈希
    pub fn undo_null_move(&mut self) {
        self.turn = self.turn.next();
        self.recalc_zobrist();
    }

    // 检查当前局面在给定历史哈希栈中是否已重复至少 threshold 次
    pub fn is_repetition(&self, history_zobrist: &[u64], threshold: usize) -> bool {
        let count = history_zobrist
            .iter()
            .filter(|&&h| h == self.zobrist_value)
            .count();
        count >= threshold
    }

    /// 判断当前玩家走 `mv` 是否触发重复局面 / 长将违例
    /// - `repeat_limit`: 触发判定的局面累计出现次数，象棋常规为 `DEFAULT_REPEAT_LIMIT` (3)
    pub fn check_repetition_for_move(
        &self,
        history: &GameHistory,
        mv: &Move,
        repeat_limit: usize,
    ) -> RepetitionStatus {
        let complete_mv = self.normalize_move(mv);
        let mut next_board = self.clone();
        next_board.apply_move(&complete_mv);

        let target_zobrist = next_board.zobrist_value;
        let target_lock = next_board.zobrist_value_lock;
        let next_is_check = next_board.is_checked(next_board.turn);

        let mut prior_count = 0usize;
        let mut last_match_start: Option<usize> = None;

        if history.initial_zobrist == target_zobrist
            && history.initial_zobrist_lock == target_lock
        {
            prior_count += 1;
            last_match_start = Some(0);
        }

        for (idx, entry) in history.entries.iter().enumerate() {
            if entry.zobrist == target_zobrist && entry.zobrist_lock == target_lock {
                prior_count += 1;
                last_match_start = Some(idx + 1);
            }
        }

        // 加上本次走子共出现 prior_count + 1 次，未达阈值则正常允许
        if prior_count + 1 < repeat_limit {
            return RepetitionStatus::Allowed;
        }

        // 取出最近一个完整循环周期 [cycle_start..] + 当前候选着法
        let cycle_start = last_match_start.unwrap_or(0);
        let mover = self.turn;
        let opponent = mover.next();

        let mut mover_has_move = true; // 包含当前候选着法
        let mut mover_all_check = next_is_check;
        let mut opp_has_move = false;
        let mut opp_all_check = true;

        for entry in &history.entries[cycle_start..] {
            if entry.mv.player == mover {
                mover_has_move = true;
                if !entry.is_check {
                    mover_all_check = false;
                }
            } else if entry.mv.player == opponent {
                opp_has_move = true;
                if !entry.is_check {
                    opp_all_check = false;
                }
            }
        }

        let mover_perpetual_check = mover_has_move && mover_all_check;
        let opp_perpetual_check = opp_has_move && opp_all_check;

        if mover_perpetual_check && !opp_perpetual_check {
            // 仅本方在长将（对方在应将）：本方违例，必须变着
            RepetitionStatus::PerpetualCheckViolation
        } else if !mover_perpetual_check && opp_perpetual_check {
            // 对方在长将、本方只是被迫应将：完全允许，不限制应将方
            RepetitionStatus::Allowed
        } else {
            // 双方均非长将（闲着循环）或双方互相长将：判和
            RepetitionStatus::Draw
        }
    }

    /// 生成排除「长将违例」后的严格合法走法（供 UI 提示与 AI 根节点选步）
    pub fn generate_legal_moves_checked(
        &mut self,
        history: &GameHistory,
        repeat_limit: usize,
    ) -> Vec<(Move, RepetitionStatus)> {
        self.generate_legal_moves(false)
            .into_iter()
            .filter_map(|m| {
                let status = self.check_repetition_for_move(history, &m, repeat_limit);
                if status == RepetitionStatus::PerpetualCheckViolation {
                    None
                } else {
                    Some((m, status))
                }
            })
            .collect()
    }

    pub fn get_player_score(&self, player: Player) -> i32 {
        let mut score = 0;
        for i in 0..BOARD_HEIGHT as usize {
            for j in 0..BOARD_WIDTH as usize {
                let pos = Position::new(i as i32, j as i32);
                let chess = self.chess_at(pos);
                if chess.belong_to(player) {
                    if let Some(ct) = chess.chess_type() {
                        score += self.get_chess_value(pos, ct, player);
                    }
                }
            }
        }
        score
    }

    pub fn chess_at(&self, pos: Position) -> Chess {
        if in_board(pos) {
            self.chesses[pos.row as usize][pos.col as usize]
        } else {
            Chess::None
        }
    }

    pub fn set_chess(&mut self, pos: Position, chess: Chess) {
        if in_board(pos) {
            self.chesses[pos.row as usize][pos.col as usize] = chess;
        }
    }

    pub fn count_chess_between(&self, posa: Position, posb: Position) -> i32 {
        let mut count = 0;
        if posa.row == posb.row {
            for j in (posa.col.min(posb.col) + 1)..posb.col.max(posa.col) {
                if self.chess_at(Position::new(posa.row, j)) != Chess::None {
                    count += 1;
                }
            }
        } else if posa.col == posb.col {
            for i in (posa.row.min(posb.row) + 1)..posb.row.max(posa.row) {
                if self.chess_at(Position::new(i, posa.col)) != Chess::None {
                    count += 1;
                }
            }
        }
        count
    }

    pub fn has_chess_between(&self, posa: Position, posb: Position) -> bool {
        self.count_chess_between(posa, posb) > 0
    }

    pub fn king_position(&self, player: Player) -> Option<Position> {
        if player == Player::Black {
            for i in 0..3 {
                for j in 3..6 {
                    if self.chess_at(Position::new(i, j)) == Chess::Black(ChessType::King) {
                        return Some(Position::new(i, j));
                    }
                }
            }
        } else {
            for i in 7..10 {
                for j in 3..6 {
                    if self.chess_at(Position::new(i, j)) == Chess::Red(ChessType::King) {
                        return Some(Position::new(i, j));
                    }
                }
            }
        }
        None
    }

    pub fn king_eye_to_eye(&self) -> bool {
        let posa = match self.king_position(Player::Red) {
            Some(pos) => pos,
            None => return false,
        };
        let posb = match self.king_position(Player::Black) {
            Some(pos) => pos,
            None => return false,
        };
        posa.col == posb.col && !self.has_chess_between(posa, posb)
    }

    // 检查走子是否完全合法（包括棋种规则、不送将、不王见王）
    // 即使外部传入的 Move 中 player/chess/capture 未填准确，也会按当前局面校正后校验
    pub fn is_move_legal(&self, m: &Move) -> bool {
        if !self.is_valid_move(m) {
            return false;
        }

        let mut temp_board = self.clone();
        let complete_move = temp_board.normalize_move(m);
        temp_board.apply_move(&complete_move);
        !temp_board.is_checked(self.turn)
    }

    // 当前走棋方是否还存在至少一个合法着法
    // （合法 = 走子符合规则，且走完后本方不被将军、不王见王）
    pub fn has_legal_move(&self) -> bool {
        let mut board = self.clone();
        let turn = board.turn;
        let moves = board.generate_move(false);
        for m in moves {
            board.apply_move(&m);
            let safe = !board.is_checked(turn);
            board.undo_move(&m);
            if safe {
                return true;
            }
        }
        false
    }

    // 生成当前玩家的所有严格合法走子（已过滤送将与王见王）
    pub fn generate_legal_moves(&mut self, capture_only: bool) -> Vec<Move> {
        let turn = self.turn;
        let pseudo_moves = self.generate_move(capture_only);
        let mut legal_moves = Vec::with_capacity(pseudo_moves.len());
        for m in pseudo_moves {
            self.apply_move(&m);
            if !self.is_checked(turn) {
                legal_moves.push(m);
            }
            self.undo_move(&m);
        }
        legal_moves
    }

    // 判断当前局面是否已分出胜负
    // 若当前走棋方无合法着法（被将死或困毙），则该方告负，返回胜方；
    // 否则返回 None 表示对局继续。
    pub fn game_result(&self) -> Option<GameResult> {
        if self.has_legal_move() {
            return None;
        }
        match self.turn {
            Player::Red => Some(GameResult::BlackWin),
            Player::Black => Some(GameResult::RedWin),
        }
    }

    /// 结合历史记录判断当前局面是否已终局（含长将违例无可走而判负）
    pub fn game_result_with_repetition(
        &mut self,
        history: &GameHistory,
        repeat_limit: usize,
    ) -> Option<RepetitionGameResult> {
        if self.generate_legal_moves_checked(history, repeat_limit).is_empty() {
            let win = match self.turn {
                Player::Red => GameResult::BlackWin,
                Player::Black => GameResult::RedWin,
            };
            return Some(RepetitionGameResult::Win(win));
        }
        None
    }

    // 当前走棋方是否被将死（无合法着法，且正被将军）
    // 用于区分「将死」与「困毙」，困毙时本方未被将但仍无着可走
    pub fn is_checkmate(&self) -> bool {
        self.is_checked(self.turn) && !self.has_legal_move()
    }

    fn is_move_valid_for_chess_type(&self, ct: ChessType, from: Position, to: Position) -> bool {
        if !in_board(to) || from == to {
            return false;
        }
        let row_diff = (from.row - to.row).abs();
        let col_diff = (from.col - to.col).abs();

        match ct {
            ChessType::King => row_diff + col_diff == 1 && in_palace(to, self.turn),
            ChessType::Advisor => row_diff == 1 && col_diff == 1 && in_palace(to, self.turn),
            ChessType::Bishop => {
                row_diff == 2
                    && col_diff == 2
                    && in_country(to.row, self.turn)
                    && self.chess_at(Position::new((from.row + to.row) / 2, (from.col + to.col) / 2))
                        == Chess::None
            }
            ChessType::Knight => {
                if row_diff == 2 && col_diff == 1 {
                    self.chess_at(Position::new((from.row + to.row) / 2, from.col)) == Chess::None
                } else if row_diff == 1 && col_diff == 2 {
                    self.chess_at(Position::new(from.row, (from.col + to.col) / 2)) == Chess::None
                } else {
                    false
                }
            }
            ChessType::Rook => {
                (row_diff == 0 || col_diff == 0) && !self.has_chess_between(from, to)
            }
            ChessType::Cannon => {
                if row_diff == 0 || col_diff == 0 {
                    if self.chess_at(to) == Chess::None {
                        !self.has_chess_between(from, to)
                    } else {
                        self.count_chess_between(from, to) == 1
                    }
                } else {
                    false
                }
            }
            ChessType::Pawn => {
                let forward = if self.turn == Player::Red { -1 } else { 1 };
                if to.row == from.row + forward && col_diff == 0 {
                    true
                } else {
                    !in_country(from.row, self.turn) && row_diff == 0 && col_diff == 1
                }
            }
        }
    }

    // 检查走子是否符合伪合法规则 (Pseudo-legal)
    // 不检查走子后本方是否被将军或王见王
    pub fn is_valid_move(&self, mv: &Move) -> bool {
        let from = mv.from;
        let to = mv.to;

        if !in_board(from) || !in_board(to) || from == to {
            return false;
        }

        let from_chess = self.chess_at(from);
        if !from_chess.belong_to(self.turn) {
            return false;
        }

        if self.chess_at(to).belong_to(self.turn) {
            return false;
        }

        match from_chess.chess_type() {
            Some(ct) => self.is_move_valid_for_chess_type(ct, from, to),
            None => false,
        }
    }

    pub fn is_checked(&self, player: Player) -> bool {
        let position_base = match self.king_position(player) {
            Some(pos) => pos,
            None => return true,
        };

        // 是否被炮将军
        let targets = self.generate_move_for_chess_type(ChessType::Cannon, position_base);
        for pos in targets {
            if self.chess_at(pos).belong_to(player.next())
                && self.chess_at(pos).chess_type() == Some(ChessType::Cannon)
            {
                return true;
            }
        }

        // 是否被车将军
        let targets = self.generate_move_for_chess_type(ChessType::Rook, position_base);
        for pos in targets {
            if self.chess_at(pos).belong_to(player.next())
                && self.chess_at(pos).chess_type() == Some(ChessType::Rook)
            {
                return true;
            }
        }

        // 是否被马将军：能攻击到帅的 8 个马位，其马腿落在帅的四个斜向邻格上
        let mut targets = Vec::with_capacity(8);
        if self.chess_at(position_base.up(1).left(1)) == Chess::None {
            targets.push(position_base.up(2).left(1));
            targets.push(position_base.up(1).left(2));
        }
        if self.chess_at(position_base.up(1).right(1)) == Chess::None {
            targets.push(position_base.up(2).right(1));
            targets.push(position_base.up(1).right(2));
        }
        if self.chess_at(position_base.down(1).left(1)) == Chess::None {
            targets.push(position_base.down(2).left(1));
            targets.push(position_base.down(1).left(2));
        }
        if self.chess_at(position_base.down(1).right(1)) == Chess::None {
            targets.push(position_base.down(2).right(1));
            targets.push(position_base.down(1).right(2));
        }
        for pos in targets {
            if self.chess_at(pos).belong_to(player.next())
                && self.chess_at(pos).chess_type() == Some(ChessType::Knight)
            {
                return true;
            }
        }

        // 是否被兵将军
        for pos in [
            position_base.left(1),
            position_base.right(1),
            if player == Player::Red {
                position_base.up(1)
            } else {
                position_base.down(1)
            },
        ] {
            if self.chess_at(pos).belong_to(player.next())
                && self.chess_at(pos).chess_type() == Some(ChessType::Pawn)
            {
                return true;
            }
        }

        self.king_eye_to_eye()
    }

    pub fn generate_move_for_chess_type(
        &self,
        ct: ChessType,
        position_base: Position,
    ) -> Vec<Position> {
        let mut targets = vec![];
        match ct {
            ChessType::King => {
                targets.push(position_base.up(1));
                targets.push(position_base.down(1));
                targets.push(position_base.left(1));
                targets.push(position_base.right(1));
            }
            ChessType::Advisor => {
                targets.push(position_base.up(1).left(1));
                targets.push(position_base.up(1).right(1));
                targets.push(position_base.down(1).left(1));
                targets.push(position_base.down(1).right(1));
            }
            ChessType::Bishop => {
                if self.chess_at(position_base.up(1).left(1)) == Chess::None {
                    targets.push(position_base.up(2).left(2));
                }
                if self.chess_at(position_base.up(1).right(1)) == Chess::None {
                    targets.push(position_base.up(2).right(2));
                }
                if self.chess_at(position_base.down(1).left(1)) == Chess::None {
                    targets.push(position_base.down(2).left(2));
                }
                if self.chess_at(position_base.down(1).right(1)) == Chess::None {
                    targets.push(position_base.down(2).right(2));
                }
            }
            ChessType::Knight => {
                if self.chess_at(position_base.up(1)) == Chess::None {
                    targets.push(position_base.up(2).left(1));
                    targets.push(position_base.up(2).right(1));
                }
                if self.chess_at(position_base.down(1)) == Chess::None {
                    targets.push(position_base.down(2).left(1));
                    targets.push(position_base.down(2).right(1));
                }
                if self.chess_at(position_base.left(1)) == Chess::None {
                    targets.push(position_base.up(1).left(2));
                    targets.push(position_base.down(1).left(2));
                }
                if self.chess_at(position_base.right(1)) == Chess::None {
                    targets.push(position_base.up(1).right(2));
                    targets.push(position_base.down(1).right(2));
                }
            }
            ChessType::Rook => {
                for delta in 1..(position_base.row + 1) {
                    let pos = position_base.up(delta);
                    targets.push(pos);
                    if self.chess_at(pos) != Chess::None {
                        break;
                    }
                }
                for delta in 1..(BOARD_HEIGHT - position_base.row) {
                    let pos = position_base.down(delta);
                    targets.push(pos);
                    if self.chess_at(pos) != Chess::None {
                        break;
                    }
                }
                for delta in 1..(position_base.col + 1) {
                    let pos = position_base.left(delta);
                    targets.push(pos);
                    if self.chess_at(pos) != Chess::None {
                        break;
                    }
                }
                for delta in 1..(BOARD_WIDTH - position_base.col) {
                    let pos = position_base.right(delta);
                    targets.push(pos);
                    if self.chess_at(pos) != Chess::None {
                        break;
                    }
                }
            }
            ChessType::Cannon => {
                let mut has_chess = false;
                for delta in 1..(position_base.row + 1) {
                    let pos = position_base.up(delta);
                    if !has_chess {
                        if self.chess_at(pos) != Chess::None {
                            has_chess = true;
                        } else {
                            targets.push(pos);
                        }
                    } else if self.chess_at(pos) != Chess::None {
                        targets.push(pos);
                        break;
                    }
                }
                let mut has_chess = false;
                for delta in 1..(BOARD_HEIGHT - position_base.row) {
                    let pos = position_base.down(delta);
                    if !has_chess {
                        if self.chess_at(pos) != Chess::None {
                            has_chess = true;
                        } else {
                            targets.push(pos);
                        }
                    } else if self.chess_at(pos) != Chess::None {
                        targets.push(pos);
                        break;
                    }
                }
                let mut has_chess = false;
                for delta in 1..(position_base.col + 1) {
                    let pos = position_base.left(delta);
                    if !has_chess {
                        if self.chess_at(pos) != Chess::None {
                            has_chess = true;
                        } else {
                            targets.push(pos);
                        }
                    } else if self.chess_at(pos) != Chess::None {
                        targets.push(pos);
                        break;
                    }
                }
                let mut has_chess = false;
                for delta in 1..(BOARD_WIDTH - position_base.col) {
                    let pos = position_base.right(delta);
                    if !has_chess {
                        if self.chess_at(pos) != Chess::None {
                            has_chess = true;
                        } else {
                            targets.push(pos);
                        }
                    } else if self.chess_at(pos) != Chess::None {
                        targets.push(pos);
                        break;
                    }
                }
            }
            ChessType::Pawn => {
                // 过河兵可以左右走
                if !in_country(position_base.row, self.turn) {
                    targets.push(position_base.left(1));
                    targets.push(position_base.right(1));
                }
                if self.turn == Player::Black {
                    targets.push(position_base.down(1));
                } else {
                    targets.push(position_base.up(1));
                }
            }
        }
        targets
    }

    // 生成当前玩家的伪合法走子（未过滤走后送将/王见王，供搜索引擎使用）
    // 若需严格合法走子（如 UI 提示），请使用 generate_legal_moves
    // 参数 capture_only: true 只生成吃子走子，false 生成所有伪合法走子
    pub fn generate_move(&mut self, capture_only: bool) -> Vec<Move> {
        let mut moves = vec![];
        for i in 0..BOARD_HEIGHT {
            for j in 0..BOARD_WIDTH {
                let position_base = Position::new(i, j);
                let chess = self.chess_at(position_base);
                if chess.belong_to(self.turn) {
                    if let Some(ct) = chess.chess_type() {
                        let targets = self.generate_move_for_chess_type(ct, position_base);
                        let move_base = Move {
                            player: self.turn,
                            from: position_base,
                            to: position_base,
                            chess,
                            capture: Chess::None,
                        };
                        for target in targets {
                            let valid = if ct == ChessType::King || ct == ChessType::Advisor {
                                // 帅和士要在九宫格内
                                in_palace(target, self.turn)
                            } else if ct == ChessType::Bishop {
                                // 象不能过河
                                in_country(target.row, self.turn) && in_board(target)
                            } else {
                                in_board(target)
                            };

                            if valid {
                                let target_chess = self.chess_at(target);
                                if !target_chess.belong_to(self.turn)
                                    && (!capture_only || target_chess.chess_type().is_some())
                                {
                                    moves.push(move_base.with_target(target, target_chess));
                                }
                            }
                        }
                    }
                }
            }
        }
        moves
    }

    // 简单的评价函数，计算双方棋子的子力差（包括位置加成）
    // 参数 player: 当前评估的玩家
    // 返回: 评估分数，正数表示 player 优势
    pub fn evaluate(&self, player: Player) -> i32 {
        if player == Player::Red {
            self.vl_red - self.vl_black + INITIATIVE_BONUS
        } else {
            self.vl_black - self.vl_red + INITIATIVE_BONUS
        }
    }

    // 计算单个棋子在特定位置的价值
    fn get_chess_value(&self, pos: Position, chess_type: ChessType, player: Player) -> i32 {
        let pos = if player == Player::Black {
            pos.flip()
        } else {
            pos
        };
        match chess_type {
            ChessType::King => KING_VALUE_TABLE[pos.row as usize][pos.col as usize],
            ChessType::Advisor => ADVISOR_VALUE_TABLE[pos.row as usize][pos.col as usize],
            ChessType::Bishop => BISHOP_VALUE_TABLE[pos.row as usize][pos.col as usize],
            ChessType::Knight => KNIGHT_VALUE_TABLE[pos.row as usize][pos.col as usize],
            ChessType::Rook => ROOK_VALUE_TABLE[pos.row as usize][pos.col as usize],
            ChessType::Cannon => CANNON_VALUE_TABLE[pos.row as usize][pos.col as usize],
            ChessType::Pawn => PAWN_VALUE_TABLE[pos.row as usize][pos.col as usize],
        }
    }

    // 更新增量评估值
    fn update_value(&mut self, player: Player, pos: Position, chess: Chess, is_add: bool) {
        if let Some(ct) = chess.chess_type() {
            let val = self.get_chess_value(pos, ct, player) + ct.material_value();
            if player == Player::Red {
                if is_add {
                    self.vl_red += val;
                } else {
                    self.vl_red -= val;
                }
            } else if is_add {
                self.vl_black += val;
            } else {
                self.vl_black -= val;
            }
        }
    }

    // 初始化/全量计算评估值
    fn update_initial_values(&mut self) {
        self.vl_red = 0;
        self.vl_black = 0;
        for i in 0..BOARD_HEIGHT as usize {
            for j in 0..BOARD_WIDTH as usize {
                let pos = Position::new(i as i32, j as i32);
                let chess = self.chess_at(pos);
                if let Some(player) = chess.player() {
                    self.update_value(player, pos, chess, true);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::board::*;

    #[test]
    fn test_generate_move() {
        let mut board = Board::init();
        for _ in 0..1_000 {
            board.generate_move(false);
        }
        assert_eq!(
            Board::init().generate_move(false).len(),
            5 + 24 + 4 + 4 + 4 + 2 + 1
        );
    }

    #[test]
    fn test_is_checked() {
        let board = Board::init();
        for _ in 0..10_000 {
            assert!(!board.is_checked(Player::Red));
        }
        assert_eq!(
            Board::init().generate_move(false).len(),
            5 + 24 + 4 + 4 + 4 + 2 + 1
        );
    }

    #[test]
    fn test_move_and_unmove() {
        let mut board = Board::init();
        let orig_zobrist = board.zobrist_value;
        let orig_lock = board.zobrist_value_lock;
        let orig_red = board.vl_red;
        let orig_black = board.vl_black;

        for _i in 0..8_000 {
            let m = Move {
                player: Player::Red,
                from: Position::new(9, 0),
                to: Position::new(8, 0),
                chess: Chess::Red(ChessType::Rook),
                capture: Chess::None,
            };
            board.apply_move(&m);
            board.undo_move(&m);
        }

        assert_eq!(board.zobrist_value, orig_zobrist);
        assert_eq!(board.zobrist_value_lock, orig_lock);
        assert_eq!(board.vl_red, orig_red);
        assert_eq!(board.vl_black, orig_black);
        assert_eq!(board.turn, Player::Red);
        assert_eq!(
            Board::init().generate_move(false).len(),
            5 + 24 + 4 + 4 + 4 + 2 + 1
        );
    }

    #[test]
    fn test_null_move_zobrist() {
        let mut board = Board::init();
        let orig_zobrist = board.zobrist_value;
        let orig_lock = board.zobrist_value_lock;

        board.do_null_move();
        assert_eq!(board.turn, Player::Black);
        assert_ne!(board.zobrist_value, orig_zobrist);
        assert_eq!(
            board.zobrist_value,
            ZOBRIST_TABLE.calc_chesses(&board.chesses, Player::Black)
        );
        assert_eq!(
            board.zobrist_value_lock,
            ZOBRIST_TABLE_LOCK.calc_chesses(&board.chesses, Player::Black)
        );

        board.undo_null_move();
        assert_eq!(board.turn, Player::Red);
        assert_eq!(board.zobrist_value, orig_zobrist);
        assert_eq!(board.zobrist_value_lock, orig_lock);
    }

    #[test]
    fn test_generate_legal_moves_filters_illegal() {
        // 红帅 (9,4)，黑帅 (0,4)，中间由红仕 (8,4) 挡住。
        // 红仕若离开第4列会造成王见王；因此所有斜走都不合法，generate_legal_moves 应过滤掉这些走法。
        let mut board = Board::from_fen("4k4/9/9/9/9/9/9/9/4A4/4K4 w - - 0 1");
        let pseudo = board.generate_move(false);
        let legal = board.generate_legal_moves(false);

        assert!(pseudo.iter().any(|m| m.from == Position::new(8, 4)));
        assert!(!legal.iter().any(|m| m.from == Position::new(8, 4)));
        assert_eq!(legal.len(), 2);
    }

    #[test]
    fn test_is_move_legal_with_incomplete_fields() {
        let board = Board::from_fen("4k4/9/9/9/9/9/9/9/9/4K4 b - - 0 1");
        let incomplete_valid = Move {
            player: Player::Red, // 实际轮到 Black
            from: Position::new(0, 4),
            to: Position::new(0, 3),
            chess: Chess::None,
            capture: Chess::Red(ChessType::Rook),
        };
        assert!(board.is_move_legal(&incomplete_valid));

        let stay_move = Move {
            player: Player::Black,
            from: Position::new(0, 4),
            to: Position::new(0, 4),
            chess: Chess::Black(ChessType::King),
            capture: Chess::None,
        };
        assert!(!board.is_move_legal(&stay_move));
    }

    #[test]
    fn test_repetition_check() {
        let board = Board::init();
        let history = vec![board.zobrist_value, 12345, board.zobrist_value];
        assert!(board.is_repetition(&history, 2));
        assert!(!board.is_repetition(&history, 3));
    }

    #[test]
    fn test_screenshot_perpetual_check_rule() {
        // 还原截图局面：红帅 e0，黑车 d0 将军，黑帅 d9
        let mut board =
            Board::from_fen("2bk1ab2/2N1a4/8n/p1p1n1p1p/1c7/2P6/P8/4B4/9/2BrKAR1c w - - 0 1");
        let mut history = GameHistory::new(&board);

        let e0e1 = board.normalize_move(&Move {
            player: Player::Red,
            from: Position::from("e0"),
            to: Position::from("e1"),
            chess: Chess::None,
            capture: Chess::None,
        });
        // 红方全盘唯一合法走法就是 e0e1
        assert_eq!(board.generate_legal_moves(false), vec![e0e1]);

        // 模拟：红 e0e1 -> 黑 d0d1(将) -> 红 e1e0 -> 黑 d1d0(将) 循环两轮
        for _ in 0..2 {
            let mv_red_up = board.normalize_move(&Move {
                player: Player::Red,
                from: Position::from("e0"),
                to: Position::from("e1"),
                chess: Chess::None,
                capture: Chess::None,
            });
            assert_eq!(
                board.check_repetition_for_move(&history, &mv_red_up, DEFAULT_REPEAT_LIMIT),
                RepetitionStatus::Allowed
            );
            board.do_move(&mv_red_up);
            history.push(mv_red_up, &board);

            let mv_black_up = board.normalize_move(&Move {
                player: Player::Black,
                from: Position::from("d0"),
                to: Position::from("d1"),
                chess: Chess::None,
                capture: Chess::None,
            });
            board.do_move(&mv_black_up);
            history.push(mv_black_up, &board);

            let mv_red_down = board.normalize_move(&Move {
                player: Player::Red,
                from: Position::from("e1"),
                to: Position::from("e0"),
                chess: Chess::None,
                capture: Chess::None,
            });
            assert_eq!(
                board.check_repetition_for_move(&history, &mv_red_down, DEFAULT_REPEAT_LIMIT),
                RepetitionStatus::Allowed
            );
            board.do_move(&mv_red_down);
            history.push(mv_red_down, &board);

            let mv_black_down = board.normalize_move(&Move {
                player: Player::Black,
                from: Position::from("d1"),
                to: Position::from("d0"),
                chess: Chess::None,
                capture: Chess::None,
            });
            board.do_move(&mv_black_down);
            history.push(mv_black_down, &board);
        }

        // 第 3 次轮到红方走 e0e1：红方是应将方，必须依然 Allowed
        let red_evade = board.normalize_move(&e0e1);
        assert_eq!(
            board.check_repetition_for_move(&history, &red_evade, DEFAULT_REPEAT_LIMIT),
            RepetitionStatus::Allowed
        );
        board.do_move(&red_evade);
        history.push(red_evade, &board);

        // 接下来轮到黑方第 3 次走 d0d1 长将：黑方触发 PerpetualCheckViolation，必须变着
        let black_check_again = board.normalize_move(&Move {
            player: Player::Black,
            from: Position::from("d0"),
            to: Position::from("d1"),
            chess: Chess::None,
            capture: Chess::None,
        });
        assert_eq!(
            board.check_repetition_for_move(&history, &black_check_again, DEFAULT_REPEAT_LIMIT),
            RepetitionStatus::PerpetualCheckViolation
        );

        // 对黑方过滤后，d0d1 不应再出现在允许的候选走法中
        let black_allowed = board.generate_legal_moves_checked(&history, DEFAULT_REPEAT_LIMIT);
        assert!(!black_allowed.iter().any(|(m, _)| *m == black_check_again));
    }

    #[test]
    fn test_idle_repetition_draw() {
        // 双方均未将军的闲着循环，第 3 次重复判 Draw（和棋），而非报错卡死
        let mut board = Board::from_fen("4k4/9/9/9/9/9/9/9/9/R3K4 w - - 0 1");
        let mut history = GameHistory::new(&board);

        for round in 0..2 {
            let r_up = board.normalize_move(&Move {
                player: Player::Red,
                from: Position::from("a0"),
                to: Position::from("a1"),
                chess: Chess::None,
                capture: Chess::None,
            });
            board.do_move(&r_up);
            history.push(r_up, &board);

            let b_left = board.normalize_move(&Move {
                player: Player::Black,
                from: Position::from("e9"),
                to: Position::from("d9"),
                chess: Chess::None,
                capture: Chess::None,
            });
            board.do_move(&b_left);
            history.push(b_left, &board);

            let r_down = board.normalize_move(&Move {
                player: Player::Red,
                from: Position::from("a1"),
                to: Position::from("a0"),
                chess: Chess::None,
                capture: Chess::None,
            });
            board.do_move(&r_down);
            history.push(r_down, &board);

            let b_right = board.normalize_move(&Move {
                player: Player::Black,
                from: Position::from("d9"),
                to: Position::from("e9"),
                chess: Chess::None,
                capture: Chess::None,
            });
            if round == 1 {
                assert_eq!(
                    board.check_repetition_for_move(&history, &b_right, DEFAULT_REPEAT_LIMIT),
                    RepetitionStatus::Draw
                );
            }
            board.do_move(&b_right);
            history.push(b_right, &board);
        }
    }

    #[test]
    fn test_evaluate() {
        let mut board = Board::init();
        board.apply_move(&Move {
            player: Player::Red,
            from: Position { row: 9, col: 8 },
            to: Position { row: 7, col: 8 },
            chess: Chess::Red(ChessType::Rook),
            capture: Chess::None,
        });
        for _ in 0..10_000 {
            board.evaluate(Player::Red);
        }
        assert_eq!(board.evaluate(Player::Red), 7);
    }

    #[test]
    fn test_alpha_beta_pvs() {
        use crate::constant::{MAX, MIN};
        use crate::search::SearchState;
        let mut board = Board::init();
        let mut search = SearchState::new();
        println!("{:?}", search.alpha_beta_pvs(&mut board, 1, MIN, MAX));
    }

    #[test]
    fn test_from_fen() {
        let fen = "rnb1kabnr/4a4/1c5c1/p1p3p2/4N4/8p/P1P3P1P/2C4C1/9/RNBAKAB1R w - - 0 1 moves e5d7";
        println!("{:?}", Board::from_fen(fen).chesses);
        let board_no_turn = Board::from_fen("4k4/9/9/9/9/9/9/9/9/4K4");
        assert_eq!(board_no_turn.turn, Player::Red);
    }

    #[test]
    fn test_knight_check_leg_blocked_false_positive() {
        let board = Board::from_fen("3k5/9/9/9/9/9/9/9/2np5/4K4 w - - 0 1");
        assert_eq!(
            board.chess_at(Position::new(8, 2)),
            Chess::Black(ChessType::Knight)
        );
        assert_eq!(
            board.chess_at(Position::new(8, 3)),
            Chess::Black(ChessType::Pawn)
        );
        assert_eq!(board.chess_at(Position::new(9, 3)), Chess::None);
        assert!(
            !board.is_checked(Player::Red),
            "黑马的马腿(8,3)被挡住，不应判定红帅被将"
        );
    }

    #[test]
    fn test_knight_check_real_positive() {
        let board = Board::from_fen("3k5/9/9/9/9/9/9/9/2n6/4K4 w - - 0 1");
        assert_eq!(board.chess_at(Position::new(8, 3)), Chess::None);
        assert!(
            board.is_checked(Player::Red),
            "黑马马腿畅通，应判定红帅被将"
        );
    }

    #[test]
    fn test_knight_check_all_four_legs() {
        let king = Position::new(7, 4);
        let black_king = Position::new(0, 3);

        let cases = [
            (Position::new(5, 3), Position::new(6, 3)),
            (Position::new(6, 2), Position::new(6, 3)),
            (Position::new(5, 5), Position::new(6, 5)),
            (Position::new(6, 6), Position::new(6, 5)),
            (Position::new(9, 3), Position::new(8, 3)),
            (Position::new(8, 2), Position::new(8, 3)),
            (Position::new(9, 5), Position::new(8, 5)),
            (Position::new(8, 6), Position::new(8, 5)),
        ];

        for (horse, leg) in cases {
            let mut b = Board::empty();
            b.set_chess(king, Chess::Red(ChessType::King));
            b.set_chess(black_king, Chess::Black(ChessType::King));
            b.set_chess(horse, Chess::Black(ChessType::Knight));
            b.turn = Player::Red;
            assert!(
                b.is_checked(Player::Red),
                "马位 {:?} 马腿 {:?} 畅通，应判定红帅被将",
                horse,
                leg
            );

            let mut b2 = Board::empty();
            b2.set_chess(king, Chess::Red(ChessType::King));
            b2.set_chess(black_king, Chess::Black(ChessType::King));
            b2.set_chess(horse, Chess::Black(ChessType::Knight));
            b2.set_chess(leg, Chess::Red(ChessType::Pawn));
            b2.turn = Player::Red;
            assert!(
                !b2.is_checked(Player::Red),
                "马位 {:?} 马腿 {:?} 被挡，不应判定红帅被将",
                horse,
                leg
            );
        }
    }

    #[test]
    fn test_knight_move_all_four_legs() {
        let horse = Position::new(5, 4);
        let legs = [
            (
                Position::new(4, 4),
                [Position::new(3, 3), Position::new(3, 5)],
            ),
            (
                Position::new(6, 4),
                [Position::new(7, 3), Position::new(7, 5)],
            ),
            (
                Position::new(5, 3),
                [Position::new(4, 2), Position::new(6, 2)],
            ),
            (
                Position::new(5, 5),
                [Position::new(4, 6), Position::new(6, 6)],
            ),
        ];

        for (leg, blocked_targets) in legs {
            let mut b = Board::empty();
            b.set_chess(horse, Chess::Red(ChessType::Knight));
            b.set_chess(leg, Chess::Red(ChessType::Pawn));
            b.turn = Player::Red;
            let targets = b.generate_move_for_chess_type(ChessType::Knight, horse);
            for t in blocked_targets {
                assert!(
                    !targets.contains(&t),
                    "堵住马腿 {:?} 后，落点 {:?} 不应出现",
                    leg,
                    t
                );
            }
        }

        let mut b = Board::empty();
        b.set_chess(horse, Chess::Red(ChessType::Knight));
        b.turn = Player::Red;
        let targets = b.generate_move_for_chess_type(ChessType::Knight, horse);
        for t in [
            Position::new(3, 3),
            Position::new(3, 5),
            Position::new(7, 3),
            Position::new(7, 5),
            Position::new(4, 2),
            Position::new(6, 2),
            Position::new(4, 6),
            Position::new(6, 6),
        ] {
            assert!(targets.contains(&t), "无阻挡时落点 {:?} 应存在", t);
        }
    }

    #[test]
    fn test_knight_leg_blocked() {
        let mut board = Board::from_fen("4k4/9/9/9/9/9/3P5/3N5/9/4K4 w - - 0 1");
        let horse_pos = Position::new(7, 3);
        let moves = board.generate_move(false);
        let horse_moves: Vec<Position> = moves
            .iter()
            .filter(|m| m.from == horse_pos)
            .map(|m| m.to)
            .collect();

        assert!(
            !horse_moves.contains(&Position::new(5, 2)),
            "上-左 (5,2) 不应可走（上方马腿被兵堵）"
        );
        assert!(
            !horse_moves.contains(&Position::new(5, 4)),
            "上-右 (5,4) 不应可走（上方马腿被兵堵）"
        );

        let m_blocked = Move {
            player: Player::Red,
            from: horse_pos,
            to: Position::new(5, 2),
            chess: Chess::Red(ChessType::Knight),
            capture: Chess::None,
        };
        assert!(
            !board.is_move_legal(&m_blocked),
            "is_move_legal 应拒绝被蹩马腿的走法"
        );

        assert!(
            horse_moves.contains(&Position::new(6, 1))
                || horse_moves.contains(&Position::new(8, 1)),
            "左腿方向应有合法走法"
        );
        assert!(
            horse_moves.contains(&Position::new(6, 5))
                || horse_moves.contains(&Position::new(8, 5)),
            "右腿方向应有合法走法"
        );
    }

    #[test]
    fn test_game_result() {
        let board = Board::init();
        assert_eq!(board.game_result(), None);
        assert!(board.has_legal_move());
        assert!(!board.is_checkmate());

        let mate = Board::from_fen("R3k4/8R/9/9/9/9/9/9/9/3K5 b - - 0 1");
        assert!(mate.is_checked(Player::Black));
        assert!(!mate.has_legal_move());
        assert!(mate.is_checkmate());
        assert_eq!(mate.game_result(), Some(GameResult::RedWin));

        let stalemate = Board::from_fen("3k5/4R4/9/9/9/9/9/9/9/4K4 b - - 0 1");
        assert!(!stalemate.is_checked(Player::Black));
        assert!(!stalemate.has_legal_move());
        assert!(!stalemate.is_checkmate());
        assert_eq!(stalemate.game_result(), Some(GameResult::RedWin));
    }

    #[test]
    fn test_king_eye_to_eye() {
        let board = Board::from_fen("rnbakabnr/9/1c5c1/9/9/9/9/1C5C1/9/RNBAKABNR w - - 0 1");
        assert!(!board.king_eye_to_eye());
        let board = Board::init();
        assert!(!board.king_eye_to_eye());
    }
}