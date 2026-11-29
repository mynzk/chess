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
                    .child(self.render_marble_board())
                    //.child(img("board.png").absolute().inset_0().size_full())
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

    /// 计算第 row 行、第 col 列交叉点的精确中心坐标（与 cell_top_left 完全对齐）
    fn grid_center(row: i32, col: i32) -> (f32, f32) {
        let (x, y) = cell_top_left(Position::new(row, col));
        let half = CHESS_SIZE as f32 * 0.5;
        (x + half, y + half)
    }

    /// 渲染立体深墨绿黑金大理石棋盘（底板 + 浅玉/淡金石纹 + 抛光反光 + 暗金阴刻线 + 楚河汉界）
    fn render_marble_board(&self) -> Div {
        let bw = CHESS_BOARD_WIDTH as f32;
        let bh = CHESS_BOARD_HEIGHT as f32;
        let (_, r4_y) = Self::grid_center(4, 0);
        let (_, r5_y) = Self::grid_center(5, 0);
        let river_top = r4_y;
        let river_h = r5_y - r4_y;

        div()
            .absolute()
            .inset_0()
            .overflow_hidden()
            // 1. 深墨绿大理石石板底色
            .bg(linear_gradient(
                135.0,
                linear_color_stop(rgb(0x222c27), 0.0),
                linear_color_stop(rgb(0x141b17), 1.0),
            ))
            // 石板边缘打磨倒角内阴影（适配深色石材的克制微光 + 深邃暗边）
            .shadow(vec![
                BoxShadow {
                    color: rgba(0xdbe8e024).into(),
                    offset: point(px(2.0), px(2.0)),
                    blur_radius: px(4.0),
                    spread_radius: px(0.0),
                    inset: true,
                },
                BoxShadow {
                    color: rgba(0x000000aa).into(),
                    offset: point(px(-3.0), px(-3.0)),
                    blur_radius: px(6.0),
                    spread_radius: px(0.0),
                    inset: true,
                },
            ])
            // 2. Canvas：浅玉灰白 & 淡金天然石纹 + 暗金阴刻棋盘线条
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| {
                        let ox = bounds.origin.x;
                        let oy = bounds.origin.y;
                        let p = |x: f32, y: f32| point(ox + px(x), oy + px(y));

                        // -------- A. 天然大理石矿物纹脉（浅玉灰白 + 淡金色） --------
                        let veins: &[(f32, Hsla, &[(f32, f32, f32, f32)])] = &[
                            // 浅玉灰白粗石云暗脉
                            (
                                18.0,
                                rgba(0xdbe8e016).into(),
                                &[
                                    (0.05, 0.22, 0.35, 0.14),
                                    (0.35, 0.14, 0.72, 0.32),
                                    (0.72, 0.32, 0.98, 0.24),
                                ],
                            ),
                            (
                                14.0,
                                rgba(0xdbe8e016).into(),
                                &[
                                    (-0.02, 0.78, 0.28, 0.66),
                                    (0.28, 0.66, 0.68, 0.84),
                                    (0.68, 0.84, 1.02, 0.70),
                                ],
                            ),
                            // 浅玉灰白中等主脉
                            (
                                3.2,
                                rgba(0xdbe8e016).into(),
                                &[
                                    (0.00, 0.18, 0.22, 0.28),
                                    (0.22, 0.28, 0.56, 0.16),
                                    (0.56, 0.16, 0.85, 0.38),
                                    (0.85, 0.38, 1.02, 0.30),
                                ],
                            ),
                            (
                                2.4,
                                rgba(0xdbe8e016).into(),
                                &[
                                    (0.12, 0.98, 0.34, 0.74),
                                    (0.34, 0.74, 0.62, 0.56),
                                    (0.62, 0.56, 0.96, 0.42),
                                ],
                            ),
                            (
                                1.8,
                                rgba(0xdbe8e016).into(),
                                &[
                                    (0.00, 0.52, 0.28, 0.46),
                                    (0.28, 0.46, 0.50, 0.62),
                                    (0.50, 0.62, 0.88, 0.50),
                                ],
                            ),
                            // 淡金色矿物分支金丝
                            (
                                1.1,
                                rgba(0xd4af3726).into(),
                                &[
                                    (0.18, 0.26, 0.36, 0.38),
                                    (0.36, 0.38, 0.60, 0.44),
                                    (0.60, 0.44, 0.76, 0.60),
                                ],
                            ),
                            (
                                0.9,
                                rgba(0xd4af3726).into(),
                                &[
                                    (0.42, 0.02, 0.54, 0.24),
                                    (0.54, 0.24, 0.74, 0.34),
                                    (0.74, 0.34, 0.98, 0.18),
                                ],
                            ),
                        ];

                        for &(width, color, segs) in veins {
                            let mut pb = PathBuilder::stroke(px(width));
                            if let Some(&(sx, sy, _, _)) = segs.first() {
                                pb.move_to(p(sx * bw, sy * bh));
                                for &(x0, y0, x1, y1) in segs {
                                    let mx = (x0 + x1) * 0.5 + 0.04;
                                    let my = (y0 + y1) * 0.5 - 0.04;
                                    pb.curve_to(p(x1 * bw, y1 * bh), p(mx * bw, my * bh));
                                }
                                if let Ok(path) = pb.build() {
                                    window.paint_path(path, color);
                                }
                            }
                        }

                        // -------- B. 阴刻暗金棋盘线（先画深黑刻槽阴影，再画暗金主线） --------
                        let mut draw_grid_pass =
                            |dx: f32, dy: f32, line_color: Hsla, outer_w: f32, inner_w: f32| {
                                let pt = |x: f32, y: f32| p(x + dx, y + dy);
                                let (x0, y0) = Self::grid_center(0, 0);
                                let (x8, y9) = Self::grid_center(9, 8);
                                let (_, y4) = Self::grid_center(4, 0);
                                let (_, y5) = Self::grid_center(5, 0);

                                // 1. 粗外边框
                                let pad = 5.0;
                                let mut frame = PathBuilder::stroke(px(outer_w));
                                frame.move_to(pt(x0 - pad, y0 - pad));
                                frame.line_to(pt(x8 + pad, y0 - pad));
                                frame.line_to(pt(x8 + pad, y9 + pad));
                                frame.line_to(pt(x0 - pad, y9 + pad));
                                frame.line_to(pt(x0 - pad, y0 - pad));
                                if let Ok(path) = frame.build() {
                                    window.paint_path(path, line_color);
                                }

                                // 2. 网格线 + 九宫斜线 + 花星
                                let mut pb = PathBuilder::stroke(px(inner_w));

                                // 10 条横线
                                for r in 0..10 {
                                    let (_, ry) = Self::grid_center(r, 0);
                                    pb.move_to(pt(x0, ry));
                                    pb.line_to(pt(x8, ry));
                                }

                                // 9 条竖线
                                for c in 0..9 {
                                    let (cx, _) = Self::grid_center(0, c);
                                    if c == 0 || c == 8 {
                                        pb.move_to(pt(cx, y0));
                                        pb.line_to(pt(cx, y9));
                                    } else {
                                        pb.move_to(pt(cx, y0));
                                        pb.line_to(pt(cx, y4));
                                        pb.move_to(pt(cx, y5));
                                        pb.line_to(pt(cx, y9));
                                    }
                                }

                                // 上下九宫格斜线
                                let (p3_0x, p3_0y) = Self::grid_center(0, 3);
                                let (p5_2x, p5_2y) = Self::grid_center(2, 5);
                                let (p5_0x, p5_0y) = Self::grid_center(0, 5);
                                let (p3_2x, p3_2y) = Self::grid_center(2, 3);
                                pb.move_to(pt(p3_0x, p3_0y));
                                pb.line_to(pt(p5_2x, p5_2y));
                                pb.move_to(pt(p5_0x, p5_0y));
                                pb.line_to(pt(p3_2x, p3_2y));

                                let (p3_7x, p3_7y) = Self::grid_center(7, 3);
                                let (p5_9x, p5_9y) = Self::grid_center(9, 5);
                                let (p5_7x, p5_7y) = Self::grid_center(7, 5);
                                let (p3_9x, p3_9y) = Self::grid_center(9, 3);
                                pb.move_to(pt(p3_7x, p3_7y));
                                pb.line_to(pt(p5_9x, p5_9y));
                                pb.move_to(pt(p5_7x, p5_7y));
                                pb.line_to(pt(p3_9x, p3_9y));

                                // 14 个炮位 & 兵位直角花星
                                let marks = [
                                    (2, 1), (2, 7), (7, 1), (7, 7),
                                    (3, 0), (3, 2), (3, 4), (3, 6), (3, 8),
                                    (6, 0), (6, 2), (6, 4), (6, 6), (6, 8),
                                ];
                                let gap = 4.0;
                                let arm = 8.0;
                                for (r, c) in marks {
                                    let (mx, my) = Self::grid_center(r, c);
                                    if c > 0 {
                                        pb.move_to(pt(mx - gap - arm, my - gap));
                                        pb.line_to(pt(mx - gap, my - gap));
                                        pb.line_to(pt(mx - gap, my - gap - arm));

                                        pb.move_to(pt(mx - gap - arm, my + gap));
                                        pb.line_to(pt(mx - gap, my + gap));
                                        pb.line_to(pt(mx - gap, my + gap + arm));
                                    }
                                    if c < 8 {
                                        pb.move_to(pt(mx + gap + arm, my - gap));
                                        pb.line_to(pt(mx + gap, my - gap));
                                        pb.line_to(pt(mx + gap, my - gap - arm));

                                        pb.move_to(pt(mx + gap + arm, my + gap));
                                        pb.line_to(pt(mx + gap, my + gap));
                                        pb.line_to(pt(mx + gap, my + gap + arm));
                                    }
                                }

                                if let Ok(path) = pb.build() {
                                    window.paint_path(path, line_color);
                                }
                            };

                        // 深黑刻槽阴影边（向右下偏 0.8px）
                        draw_grid_pass(0.8, 0.8, rgba(0x00000088).into(), 2.6, 1.3);
                        // 暗金主刻线
                        draw_grid_pass(0.0, 0.0, rgba(0xc8a44ad9).into(), 2.6, 1.3);
                    },
                )
                .size_full(),
            )
            // 3. 暗金「楚河」「漢界」
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top(px(river_top))
                    .w_full()
                    .h(px(river_h))
                    .flex()
                    .items_center()
                    .justify_around()
                    .px(px(54.0))
                    .text_size(px(26.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgba(0xc8a44ad9))
                    .child("楚  河")
                    .child("漢  界"),
            )
            // 4. 抛光石材斜向玻璃镜面微高光
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .bg(linear_gradient(
                        120.0,
                        linear_color_stop(rgba(0xffffff18), 0.0),
                        linear_color_stop(rgba(0xffffff00), 0.55),
                    )),
            )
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