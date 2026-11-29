mod sound;
mod anim;
mod game;
mod render;
mod app;

use sound::SoundEngine;

pub use app::RootView;

use std::{
    borrow::Cow,
    time::{Duration, Instant},
};

use engine::{
    board::{Board, GameResult, Move, Player, Position},
    engine::UCCIEngine,
    search::SearchState,
};
use gpui::*;

pub const CHESS_SIZE: usize = 57;
pub const CHESS_BOARD_WIDTH: i32 = 521;
pub const CHESS_BOARD_HEIGHT: i32 = 577;
pub const ANIM_DURATION: Duration = Duration::from_millis(180);

/// 嵌入式资源源：将 resources/board.jpg 编译进二进制
pub struct ChessAssets;

impl AssetSource for ChessAssets {
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        match path {
            "board.jpg" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../../resources/board.png"
            )))),
            _ => Ok(None),
        }
    }

    fn list(&self, _path: &str) -> anyhow::Result<Vec<SharedString>> {
        Ok(vec!["board.png".into()])
    }
}

pub struct AnimState {
    pub mv: Move,
    pub progress: f64,
    pub started_at: Instant,
    pub frame_scheduled: bool,
}

/// 对弈模式：人机对弈 / 本地双人 / 局域网联机
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum GameMode {
    /// 人机对弈：人类执一方，另一方由 AI 走棋
    HumanVsAi,
    /// 本地双人：同一设备上两名玩家轮流落子，不启用 AI
    HumanVsHuman,
    /// 局域网联机：本地只控制 `human_side` 一方，另一方着法经网络同步
    NetworkPvp,
}

pub struct ChessView {
    pub game: Board,
    pub ui_search: SearchState,
    pub engine: UCCIEngine,
    pub ai_thinking: bool,
    pub human_side: Player,
    /// 当前对弈模式（人机 / 人人）
    pub mode: GameMode,
    pub anim: Option<AnimState>,
    pub game_over: Option<GameResult>,
    /// 提示信息（如重复着法警告）
    pub notice: Option<String>,
    /// 将军提示
    pub check_notice: Option<String>,
    /// 对局代次编号，防止重置/悔棋后旧后台搜索结果串入新局
    pub game_epoch: u64,
    pub sound: SoundEngine,
    pub in_check: bool,
    /// 局域网联机时的出站通道：本方落子后把 `MOVE <iccs>` 行发给对端
    pub net_out: Option<async_channel::Sender<String>>,
}

/// 严格沿用原版坐标系偏移，确保棋子落在 board.jpg 的交叉点上
pub fn cell_top_left(pos: Position) -> (f32, f32) {
    let x = (pos.col + 1) * CHESS_SIZE as i32 - CHESS_SIZE as i32 / 2 - 24;
    let y = (pos.row + 1) * CHESS_SIZE as i32 - CHESS_SIZE as i32 / 2 - 24;
    (x as f32, y as f32)
}

impl ChessView {
    pub fn new(game: Board, engine: UCCIEngine) -> Self {
        Self {
            game,
            ui_search: SearchState::new(),
            engine,
            ai_thinking: false,
            human_side: Player::Red,
            mode: GameMode::HumanVsAi,
            anim: None,
            game_over: None,
            notice: None,
            check_notice: None,
            game_epoch: 0,
            sound: SoundEngine::new(),
            in_check: false,
            net_out: None,
        }
    }

    /// 构造一个局域网联机对局视图：本地只操控 `local_side` 一方
    pub fn new_network(
        game: Board,
        engine: UCCIEngine,
        local_side: Player,
        net_out: async_channel::Sender<String>,
    ) -> Self {
        let mut view = Self::new(game, engine);
        view.mode = GameMode::NetworkPvp;
        view.human_side = local_side;
        view.net_out = Some(net_out);
        view
    }

    pub fn toggle_side(&mut self, cx: &mut Context<Self>) {
        let next_side = self.human_side.next();
        self.new_game(next_side, cx);
    }

    /// 棋盘是否需要翻转显示（人机对弈或联机对弈且本方执黑时翻转，使己方棋子位于下方）；
    /// 本地双人始终保持红方在下的固定视角
    pub fn board_flipped(&self) -> bool {
        self.mode != GameMode::HumanVsHuman && self.human_side == Player::Black
    }

    pub fn new_game(&mut self, side: Player, cx: &mut Context<Self>) {
        self.game_epoch += 1;
        self.game = Board::init();
        self.ui_search = SearchState::new();
        self.human_side = side;
        self.ai_thinking = false;
        self.anim = None;
        self.game_over = None;
        self.notice = None;
        self.check_notice = None;
        self.in_check = false;
        cx.notify();

        // 仅人机对弈且人类执黑时，由 AI 先走红方第一手
        if self.mode == GameMode::HumanVsAi && side == Player::Black {
            self.trigger_ai(cx);
        }
    }

    pub fn undo(&mut self, cx: &mut Context<Self>) {
        if self.anim.is_some() || self.ai_thinking {
            return;
        }

        match self.mode {
            // 人人对弈：悔掉最近一手即可
            GameMode::HumanVsHuman => {
                if let Some(last) = self.ui_search.move_history.last().cloned() {
                    self.ui_search.pop_move(&mut self.game, &last);
                    self.game.select_pos = Position { row: -1, col: -1 };
                    self.game_over = None;
                    self.check_notice = None;
                    self.in_check = self.game.is_checked(self.game.turn);
                    cx.notify();
                }
            }
            // 人机对弈：悔掉 AI 一手 + 自己一手，回到自己可落子的局面
            GameMode::HumanVsAi => {
                if self.game.turn == self.human_side {
                    if let Some(ai_move) = self.ui_search.move_history.last().cloned() {
                        self.ui_search.pop_move(&mut self.game, &ai_move);
                    }
                    if let Some(player_move) = self.ui_search.move_history.last().cloned() {
                        self.ui_search.pop_move(&mut self.game, &player_move);
                    }
                    self.game.select_pos = Position { row: -1, col: -1 };
                    self.game_over = None;
                    self.check_notice = None;
                    self.in_check = self.game.is_checked(self.game.turn);
                    cx.notify();
                }
            }
            // 联机对弈：悔棋需双方协调，暂不支持
            GameMode::NetworkPvp => {}
        }
    }

    /// 应用来自网络对端的一步棋（iccs 4 字符坐标，如 "b2e2"）：
    /// 用本地棋盘重建并校验合法后，走动画（复用既有落子/音效/终局流程）
    pub fn apply_remote_move(&mut self, iccs: &str, cx: &mut Context<Self>) {
        if self.anim.is_some() || self.game_over.is_some() {
            return;
        }
        let bytes = iccs.as_bytes();
        if bytes.len() != 4 {
            return;
        }
        // 校验格式 [a-i][0-9][a-i][0-9]，避免 Position::from 在非法输入时 panic
        let ok = (b'a'..=b'i').contains(&bytes[0])
            && bytes[1].is_ascii_digit()
            && (b'a'..=b'i').contains(&bytes[2])
            && bytes[3].is_ascii_digit();
        if !ok {
            return;
        }

        let from = Position::from(&iccs[0..2]);
        let to = Position::from(&iccs[2..4]);
        let m = self.game.normalize_move(&Move {
            player: self.game.turn,
            from,
            to,
            chess: self.game.chess_at(from),
            capture: self.game.chess_at(to),
        });
        if self.game.is_move_legal(&m) {
            self.game.select_pos = Position { row: -1, col: -1 };
            self.start_anim(m, cx);
        }
    }

    pub fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let status_text = if let Some(result) = self.game_over {
            match result {
                GameResult::RedWin => "红方胜！".to_string(),
                GameResult::BlackWin => "黑方胜！".to_string(),
            }
        } else if self.in_check {
            "将军！".to_string()
        } else if self.ai_thinking {
            "AI 思考中...".to_string()
        } else {
            let turn_str = if self.game.turn == Player::Red {
                "红方走"
            } else {
                "黑方走"
            };
            format!("轮到: {}", turn_str)
        };

        let (red_lost, black_lost) = self.captured_summary();
        let side_label = if self.human_side == Player::Red {
            "执红 (先手)"
        } else {
            "执黑 (后手)"
        };
        // 选边仅在人机对弈下有意义；联机/本地双人隐藏
        let show_side_btn = self.mode == GameMode::HumanVsAi;
        // 悔棋、重开仅本地可用；联机需双方协调，隐藏
        let show_local_ctrl = self.mode != GameMode::NetworkPvp;

        div()
            .w(px(180.0))
            .h_full()
            .bg(rgb(0xf4f4f6))
            .border_l_1()
            .border_color(rgb(0xdcdce0))
            .p_4()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .h(px(44.0))
                    .flex()
                    .items_center()
                    .text_size(px(16.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(0x323232))
                    .child(status_text),
            )
            .child(match &self.check_notice {
                Some(text) => div()
                    .h(px(36.0))
                    .rounded_md()
                    .bg(rgb(0xffe8e8))
                    .border_1()
                    .border_color(rgb(0xe07070))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(18.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(0xc02020))
                    .child(text.clone()),
                None => div().h(px(0.0)).w_full(),
            })
            .child(match &self.notice {
                Some(text) => div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p_2()
                    .rounded_md()
                    .bg(rgb(0xfff3cd))
                    .border_1()
                    .border_color(rgb(0xe0b800))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(0x8a6100))
                            .child("提示"),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(rgb(0x6b4e00))
                            .child(text.clone()),
                    ),
                None => div().h(px(0.0)).w_full(),
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p_2()
                    .rounded_md()
                    .bg(rgb(0xffffff))
                    .border_1()
                    .border_color(rgb(0xe5e5ea))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(0x646464))
                            .child("被吃棋子:"),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(rgb(0xb42828))
                            .child(format!("红: {}", red_lost)),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(rgb(0x283cb4))
                            .child(format!("黑: {}", black_lost)),
                    ),
            )
            .children(show_side_btn.then(|| {
                // 仅人机对弈下「执红 / 执黑」有意义
                div()
                    .id("btn-side")
                    .h(px(40.0))
                    .rounded_md()
                    .bg(rgb(0xf5f5f5))
                    .border_1()
                    .border_color(rgb(0xd0d0d5))
                    .hover(|s| s.bg(rgb(0xeaeaf0)))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(14.0))
                    .text_color(rgb(0x222222))
                    .child(side_label)
                    .on_click(cx.listener(|this, _ev, _window, cx| {
                        this.toggle_side(cx);
                    }))
            }))
            .children(show_local_ctrl.then(|| {
                div()
                    .id("btn-restart")
                    .h(px(40.0))
                    .rounded_md()
                    .bg(rgb(0xdce6ff))
                    .border_1()
                    .border_color(rgb(0xb8c8f0))
                    .hover(|s| s.bg(rgb(0xc8d8ff)))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(14.0))
                    .text_color(rgb(0x222222))
                    .child("重新开始")
                    .on_click(cx.listener(|this, _ev, _window, cx| {
                        let side = this.human_side;
                        this.new_game(side, cx);
                    }))
            }))
            .children(show_local_ctrl.then(|| {
                div()
                    .id("btn-undo")
                    .h(px(40.0))
                    .rounded_md()
                    .bg(rgb(0xffebeb))
                    .border_1()
                    .border_color(rgb(0xf0c8c8))
                    .hover(|s| s.bg(rgb(0xffd8d8)))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(14.0))
                    .text_color(rgb(0x222222))
                    .child("悔棋回手")
                    .on_click(cx.listener(|this, _ev, _window, cx| {
                        this.undo(cx);
                    }))
            }))
            .child(
              div()
                  .id("btn-sound")
                  .h(px(36.0))
                  .rounded_md()
                  .bg(rgb(0xeeeeee))
                  .border_1()
                  .border_color(rgb(0xd0d0d5))
                  .hover(|s| s.bg(rgb(0xe2e2e8)))
                  .cursor_pointer()
                  .flex()
                  .items_center()
                  .justify_center()
                  .text_size(px(13.0))
                  .text_color(rgb(0x333333))
                  .child(if self.sound.muted { "音效: 关" } else { "音效: 开" })
                  .on_click(cx.listener(|this, _ev, _window, cx| {
                      this.sound.muted = !this.sound.muted;
                      cx.notify();
                  })),
          )
    }
}