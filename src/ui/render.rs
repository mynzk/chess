use engine::board::{BOARD_HEIGHT, BOARD_WIDTH, Chess, GameResult, Player, Position};
use gpui::*;

use super::{CHESS_BOARD_HEIGHT, CHESS_BOARD_WIDTH, CHESS_SIZE, ChessView, cell_top_left};

impl Render for ChessView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.ensure_anim_frame(window, cx);

        let flipped = self.human_side == Player::Black;

        div()
            .flex()
            .size_full()
            .bg(rgb(0x1e1e1e))
            // 左侧：521x577 棋盘容器
            .child(
                div()
                    .relative()
                    .w(px(CHESS_BOARD_WIDTH as f32))
                    .h(px(CHESS_BOARD_HEIGHT as f32))
                    // 1. 棋盘底图
                    .child(img("board.jpg").absolute().inset_0().size_full())
                    // 2. 所有静止棋子
                    .children(self.render_all_pieces(flipped))
                    // 3. 上一步高亮圈（叠在棋盘与棋子外缘，确保起点和终点均可见）
                    .children(self.render_last_move_highlight(flipped))
                    // 4. 当前选中棋子高亮圈
                    .children(self.render_selection_highlight(flipped))
                    // 5. 移动动画中的棋子
                    .children(self.render_animating_piece(flipped))
                    // 6. 90 个格子透明点击热区
                    .children(self.render_click_targets(cx))
                    // 7. 对局结束半透明遮罩
                    .children(
                        self.game_over
                            .map(|result| self.render_game_over_overlay(result)),
                    ),
            )
            // 右侧：状态与操作面板
            .child(self.render_sidebar(cx))
    }
}

impl ChessView {
    fn render_last_move_highlight(&self, flipped: bool) -> Vec<Div> {
        let Some(m) = self.ui_search.move_history.last().cloned() else {
            return vec![];
        };
        let from = if flipped { m.from.flip() } else { m.from };
        let to = if flipped { m.to.flip() } else { m.to };

        [from, to]
            .into_iter()
            .map(|pos| {
                let (x, y) = cell_top_left(pos);
                div()
                    .absolute()
                    .left(px(x + 2.0))
                    .top(px(y + 2.0))
                    .size(px(CHESS_SIZE as f32 - 4.0))
                    .rounded_full()
                    .border_3()
                    .border_color(rgb(0xff3333))
            })
            .collect()
    }

    fn render_selection_highlight(&self, flipped: bool) -> Option<Div> {
        if self.game.select_pos.row == -1 {
            return None;
        }
        let pos = if flipped {
            self.game.select_pos.flip()
        } else {
            self.game.select_pos
        };
        let (x, y) = cell_top_left(pos);

        Some(
            div()
                .absolute()
                .left(px(x))
                .top(px(y))
                .size(px(CHESS_SIZE as f32 - 1.0))
                .rounded_full()
                .border_4()
                .border_color(rgb(0x00c8ff)),
        )
    }

    fn render_all_pieces(&self, flipped: bool) -> Vec<Div> {
        let mut pieces = Vec::new();
        for row in 0..BOARD_HEIGHT as usize {
            for col in 0..BOARD_WIDTH as usize {
                let chess = self.game.chesses[row][col];
                if chess == Chess::None {
                    continue;
                }

                if let Some(ref anim) = self.anim {
                    if Position::new(row as i32, col as i32) == anim.mv.from {
                        continue;
                    }
                }

                let display_pos = if flipped {
                    Position::new(
                        BOARD_HEIGHT as i32 - 1 - row as i32,
                        BOARD_WIDTH as i32 - 1 - col as i32,
                    )
                } else {
                    Position::new(row as i32, col as i32)
                };

                let (x, y) = cell_top_left(display_pos);
                pieces.push(Self::build_piece_element(x, y, chess));
            }
        }
        pieces
    }

    fn render_animating_piece(&self, flipped: bool) -> Option<Div> {
        let anim = self.anim.as_ref()?;
        let from_display = if flipped {
            anim.mv.from.flip()
        } else {
            anim.mv.from
        };
        let to_display = if flipped {
            anim.mv.to.flip()
        } else {
            anim.mv.to
        };

        let (fx, fy) = cell_top_left(from_display);
        let (tx, ty) = cell_top_left(to_display);

        let t = anim.progress as f32;
        let x = fx + (tx - fx) * t;
        let y = fy + (ty - fy) * t;

        Some(Self::build_piece_element(x, y, anim.mv.chess))
    }

    fn build_piece_element(x: f32, y: f32, chess: Chess) -> Div {
        let margin = 3.0;
        let diameter = CHESS_SIZE as f32 - margin * 2.0; // 51px

        let is_red = matches!(chess.player(), Some(Player::Red));
        let label = chess
            .chess_type()
            .map(|ct| ct.name_value())
            .unwrap_or("");

        // 配色方案：红方=羊脂白玉+朱砂红字 | 黑方=冰种青玉+深墨翠字
        let (rim_grad, rim_border, body_grad, groove_color, text_color) = if is_red {
            (
                linear_gradient(
                    135.0,
                    linear_color_stop(rgb(0xfffdf7), 0.0),
                    linear_color_stop(rgb(0xbcae93), 1.0),
                ),
                rgb(0x8c7c62),
                linear_gradient(
                    135.0,
                    linear_color_stop(rgb(0xfffef9), 0.0),
                    linear_color_stop(rgb(0xe6dac1), 1.0),
                ),
                rgba(0x9a866655),
                rgb(0xb81d13), // 朱砂红
            )
        } else {
            (
                linear_gradient(
                    135.0,
                    linear_color_stop(rgb(0xedf8f2), 0.0),
                    linear_color_stop(rgb(0x6c9680), 1.0),
                ),
                rgb(0x3f6452),
                linear_gradient(
                    135.0,
                    linear_color_stop(rgb(0xe4f5eb), 0.0),
                    linear_color_stop(rgb(0xa4cbb5), 1.0),
                ),
                rgba(0x28523d55),
                rgb(0x10382a), // 深墨翠
            )
        };

        // 1. 最外层：棋子投影 + 厚度底座斜边
        div()
            .absolute()
            .left(px(x + margin))
            .top(px(y + margin))
            .size(px(diameter))
            .rounded_full()
            .overflow_hidden()
            .flex()
            .items_center()
            .justify_center()
            .bg(rim_grad)
            .border_1()
            .border_color(rim_border)
            .shadow(vec![
                // 柔和环境投影（托起立体高度）
                BoxShadow {
                    color: rgba(0x00000055).into(),
                    offset: point(px(0.0), px(4.0)),
                    blur_radius: px(6.0),
                    spread_radius: px(0.0),
                    inset: false,
                },
                // 贴底硬阴影（防止像悬浮贴纸）
                BoxShadow {
                    color: rgba(0x00000066).into(),
                    offset: point(px(0.0), px(1.5)),
                    blur_radius: px(2.0),
                    spread_radius: px(0.0),
                    inset: false,
                },
            ])
            // 2. 玉石内凸面主体（带亮色受光倒角）
            .child(
                div()
                    .relative()
                    .size(px(diameter - 5.0))
                    .rounded_full()
                    .overflow_hidden()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(body_grad)
                    .border_1()
                    .border_color(rgba(0xffffffb0))
                    // 3. 顶部月牙形抛光玉面高光
                    .child(
                        div()
                            .absolute()
                            .top(px(1.5))
                            .w(px(diameter * 0.62))
                            .h(px(diameter * 0.34))
                            .rounded_full()
                            .bg(linear_gradient(
                                180.0,
                                linear_color_stop(rgba(0xffffffa8), 0.0),
                                linear_color_stop(rgba(0xffffff00), 1.0),
                            )),
                    )
                    // 4. 同心圆阴刻凹槽线
                    .child(
                        div()
                            .absolute()
                            .size(px(diameter - 12.0))
                            .rounded_full()
                            .border_1()
                            .border_color(groove_color),
                    )
                    // 5a. 刻字下沿反光层（错位 1px 制造阴刻凹陷感）
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .pt(px(1.5))
                            .pl(px(1.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(rgba(0xffffffb8))
                            .text_size(px(23.0))
                            .font_weight(FontWeight::BOLD)
                            .child(label),
                    )
                    // 5b. 主刻字层
                    .child(
                        div()
                            .relative()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(text_color)
                            .text_size(px(23.0))
                            .font_weight(FontWeight::BOLD)
                            .child(label),
                    ),
            )
    }

    fn render_click_targets(&self, cx: &mut Context<Self>) -> Vec<Div> {
        let mut cells = Vec::with_capacity((BOARD_HEIGHT * BOARD_WIDTH) as usize);
        for row in 0..BOARD_HEIGHT {
            for col in 0..BOARD_WIDTH {
                let (x, y) = cell_top_left(Position::new(row, col));
                cells.push(
                    div()
                        .absolute()
                        .left(px(x))
                        .top(px(y))
                        .size(px(CHESS_SIZE as f32))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _event, _window, cx| {
                                this.handle_click(col, row, cx);
                            }),
                        ),
                );
            }
        }
        cells
    }

    fn render_game_over_overlay(&self, result: GameResult) -> Div {
        let (text, text_color) = match result {
            GameResult::RedWin => ("红方胜！", rgb(0xff5050)),
            GameResult::BlackWin => ("黑方胜！", rgb(0x64a0ff)),
        };

        div()
            .absolute()
            .inset_0()
            .bg(rgba(0x00000080))
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .w_full()
                    .h(px(96.0))
                    .bg(rgba(0x141414e6))
                    .border_t_3()
                    .border_b_3()
                    .border_color(rgb(0xc8a028))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_1()
                    .child(
                        div()
                            .text_color(text_color)
                            .text_size(px(40.0))
                            .font_weight(FontWeight::BOLD)
                            .child(text),
                    )
                    .child(
                        div()
                            .text_color(rgb(0xc8c8c8))
                            .text_size(px(14.0))
                            .child("点击右侧「重新开始」再来一局"),
                    ),
            )
    }
}