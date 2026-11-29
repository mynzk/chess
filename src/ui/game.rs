use engine::{
    board::{
        Board, Chess, DEFAULT_REPEAT_LIMIT, GameHistory, HistoryEntry, Move, Position,
        RepetitionStatus,
    },
    rules::{count_repeat, move_text},
    search::SearchState,
};
use gpui::*;

use super::{ChessView, GameMode};

/// 结合当前棋盘与历史着法列表，逆推重建完整的 GameHistory（同时兼容开局与残局 FEN）
fn build_game_history(current_board: &Board, move_history: &[Move]) -> GameHistory {
    let mut b = current_board.clone();
    let mut entries = Vec::with_capacity(move_history.len());

    for mv in move_history.iter().rev() {
        entries.push(HistoryEntry {
            mv: *mv,
            is_check: b.is_checked(b.turn),
            zobrist: b.zobrist_value,
            zobrist_lock: b.zobrist_value_lock,
        });
        b.undo_move(mv);
    }

    entries.reverse();
    GameHistory {
        initial_zobrist: b.zobrist_value,
        initial_zobrist_lock: b.zobrist_value_lock,
        entries,
    }
}

/// 当搜索返回的着法触发「本方长将违例」时，从剩余允许着法中用 2-ply 极小极大兜底选出最优变着
fn pick_best_non_perpetual_move(board: &mut Board, history: &GameHistory) -> Option<Move> {
    let ai_side = board.turn;
    let candidates = board.generate_legal_moves_checked(history, DEFAULT_REPEAT_LIMIT);
    if candidates.is_empty() {
        return None;
    }

    let mut best_move = candidates[0].0;
    let mut best_score = i32::MIN;

    for (mv, status) in candidates {
        if status == RepetitionStatus::Draw {
            // 仅在没有更优走法时考虑和棋（0 分）
            if 0 > best_score {
                best_score = 0;
                best_move = mv;
            }
            continue;
        }

        board.apply_move(&mv);
        let opp_moves = board.generate_legal_moves(false);
        let score = if opp_moves.is_empty() {
            // 走完直接将死或困毙对手
            100_000
        } else {
            let mut min_reply = i32::MAX;
            for opp_mv in opp_moves {
                board.apply_move(&opp_mv);
                let val = board.evaluate(ai_side);
                board.undo_move(&opp_mv);
                if val < min_reply {
                    min_reply = val;
                }
            }
            min_reply
        };
        board.undo_move(&mv);

        if score > best_score {
            best_score = score;
            best_move = mv;
        }
    }

    Some(best_move)
}

impl ChessView {
    pub fn captured_summary(&self) -> (String, String) {
        let mut red_lost = vec![];
        let mut black_lost = vec![];

        for m in &self.ui_search.move_history {
            match m.capture {
                Chess::Red(ct) => red_lost.push(ct.name_value()),
                Chess::Black(ct) => black_lost.push(ct.name_value()),
                _ => {}
            }
        }

        let fmt_list = |list: Vec<&str>| -> String {
            if list.is_empty() {
                "-".to_string()
            } else {
                list.join(" ")
            }
        };

        (fmt_list(red_lost), fmt_list(black_lost))
    }

    pub fn handle_click(&mut self, col: i32, row: i32, cx: &mut Context<Self>) {
        if self.ai_thinking || self.anim.is_some() || self.game_over.is_some() {
            return;
        }

        // 本地双人：轮到谁谁都可落子；人机/联机：仅当轮到本方（human_side）时可落子
        let can_control = match self.mode {
            GameMode::HumanVsHuman => true,
            GameMode::HumanVsAi | GameMode::NetworkPvp => self.game.turn == self.human_side,
        };
        if !can_control {
            return;
        }

        let raw_pos = Position::new(row, col);
        let pos = if self.board_flipped() {
            raw_pos.flip()
        } else {
            raw_pos
        };

        let chess = self.game.chess_at(pos);

        if chess.player() == Some(self.game.turn) {
            self.game.select_pos = pos;
            self.sound.play_select();
            cx.notify();
        } else if self.game.select_pos.row != -1 {
            let from = self.game.select_pos;
            let from_chess = self.game.chess_at(from);
            if from_chess.player() == Some(self.game.turn) {
                let m = self.game.normalize_move(&Move {
                    player: self.game.turn,
                    from,
                    to: pos,
                    chess: from_chess,
                    capture: self.game.chess_at(pos),
                });
                if self.game.is_move_legal(&m) {
                    match self.repetition_status(&m) {
                        RepetitionStatus::PerpetualCheckViolation => {
                            self.notice = Some(format!(
                                "着法「{}」属于长将违例（重复 {} 次），必须变着！",
                                move_text(&m),
                                DEFAULT_REPEAT_LIMIT
                            ));
                            self.game.select_pos = Position { row: -1, col: -1 };
                            cx.notify();
                            return;
                        }
                        RepetitionStatus::Draw => {
                            // 双方闲着循环或互将达上限：提示和棋（若你的 game_over 支持和棋变体，也可在此直接判和）
                            self.notice = Some(format!(
                                "着法「{}」形成 {} 次重复局面，按规则可判和棋。",
                                move_text(&m),
                                DEFAULT_REPEAT_LIMIT
                            ));
                        }
                        RepetitionStatus::Allowed => {}
                    }
                    self.game.select_pos = Position { row: -1, col: -1 };
                    self.start_anim(m, cx);
                    return;
                }
            }
            self.game.select_pos = Position { row: -1, col: -1 };
            cx.notify();
        }
    }

    /// 某着法在当前对局中已出现的次数
    pub fn move_repeat_count(&self, m: &Move) -> i32 {
        count_repeat(&self.ui_search.move_history, m)
    }

    /// 结合局面历史判定候选着法的重复状态（区分长将违例、被动应将、以及重复判和）
    pub fn repetition_status(&self, m: &Move) -> RepetitionStatus {
        let game_history = build_game_history(&self.game, &self.ui_search.move_history);
        self.game
            .check_repetition_for_move(&game_history, m, DEFAULT_REPEAT_LIMIT)
    }

    /// 该着法是否因单方长将重复达到阈值而被禁止（必须变着）
    pub fn is_repeat_forbidden(&self, m: &Move) -> bool {
        self.repetition_status(m) == RepetitionStatus::PerpetualCheckViolation
    }

    pub fn trigger_ai(&mut self, cx: &mut Context<Self>) {
        self.engine.board = self.game.clone();

        if let Some(book_move) = self.engine.get_book_move() {
            let book_move = self.game.normalize_move(&book_move);
            if self.game.is_move_legal(&book_move)
                && self.repetition_status(&book_move) != RepetitionStatus::PerpetualCheckViolation
            {
                self.start_anim(book_move, cx);
                return;
            }
        }

        let mut board_for_search = self.game.clone();
        let expected_epoch = self.game_epoch;
        let history = self.ui_search.move_history.clone();
        let game_history = build_game_history(&board_for_search, &history);
        self.ai_thinking = true;
        cx.notify();

        let search_task = cx.background_spawn(async move {
            let mut search_state = SearchState::new();
            let candidate =
                search_state.search_avoiding_repetition(&mut board_for_search, 6, &history);

            match candidate {
                Some(m) => {
                    let m = board_for_search.normalize_move(&m);
                    if board_for_search.is_move_legal(&m)
                        && board_for_search.check_repetition_for_move(
                            &game_history,
                            &m,
                            DEFAULT_REPEAT_LIMIT,
                        ) != RepetitionStatus::PerpetualCheckViolation
                    {
                        (Some(m), false)
                    } else {
                        // 搜索返回的着法触发了长将违例，强制切换为允许的非长将变着
                        let fallback =
                            pick_best_non_perpetual_move(&mut board_for_search, &game_history);
                        let exhausted = fallback.is_none();
                        (fallback, exhausted)
                    }
                }
                None => (None, false),
            }
        });

        cx.spawn(async move |this, cx| {
            let (search_move, perpetual_exhausted) = search_task.await;
            let _ = this.update(cx, |view, cx| {
                if view.game_epoch != expected_epoch {
                    return;
                }
                view.ai_thinking = false;
                if let Some(m) = search_move {
                    let m = view.game.normalize_move(&m);
                    if view.game.is_move_legal(&m) {
                        if view.repetition_status(&m) == RepetitionStatus::Draw {
                            view.notice = Some(format!(
                                "着法「{}」形成 {} 次重复局面，按规则可判和棋。",
                                move_text(&m),
                                DEFAULT_REPEAT_LIMIT
                            ));
                        }
                        view.start_anim(m, cx);
                    }
                } else if perpetual_exhausted {
                    view.notice = Some("AI 长将违例且无可走变着，按规则判负！".to_string());
                }
                cx.notify();
            });
        })
        .detach();
    }
}