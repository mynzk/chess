use std::time::Instant;

use engine::board::Move;
use gpui::*;

use engine::rules::move_text;

use super::{ANIM_DURATION, AnimState, ChessView, GameMode};

impl ChessView {
    pub fn ensure_anim_frame(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(anim) = &mut self.anim {
            if !anim.frame_scheduled {
                anim.frame_scheduled = true;
                let view = cx.entity().clone();
                window.on_next_frame(move |_window, cx| {
                    view.update(cx, |this, cx| {
                        this.step_anim_tick(cx);
                    });
                });
            }
        }
    }

    pub fn start_anim(&mut self, m: Move, cx: &mut Context<Self>) {
        self.anim = Some(AnimState {
            mv: m,
            progress: 0.0,
            started_at: Instant::now(),
            frame_scheduled: false,
        });
        cx.notify();
    }

    pub fn step_anim_tick(&mut self, cx: &mut Context<Self>) {
        let Some(anim) = &mut self.anim else {
            return;
        };
        anim.frame_scheduled = false;

        let t = (anim.started_at.elapsed().as_secs_f64() / ANIM_DURATION.as_secs_f64()).min(1.0);
        if t >= 1.0 {
            self.finalize_anim(cx);
        } else {
            anim.progress = 1.0 - (1.0 - t).powi(3);
            cx.notify();
        }
    }

    pub fn finalize_anim(&mut self, cx: &mut Context<Self>) {
        if let Some(anim) = self.anim.take() {
            let is_human_move = anim.mv.player == self.human_side;
            let is_capture = anim.mv.capture != engine::board::Chess::None;

            self.ui_search.push_move(&mut self.game, &anim.mv);
            self.game_over = self.game.game_result();
            // 检查当前轮到走棋的一方（刚被攻击的一方）是否被将军
            self.in_check = self.game.is_checked(self.game.turn); // ← 函数名见第四步确认

            // 音效优先级：胜负绝杀 > 将军 > 吃子 > 普通落子
            if self.game_over.is_some() {
                self.sound.play_game_over();
            } else if self.in_check {
                self.sound.play_check();
            } else if is_capture {
                self.sound.play_capture();
            } else {
                self.sound.play_move();
            }

            cx.notify();

            // 仅对本方着法做后续处理：人机下触发 AI 应手；联机下把着法发给对端
            if is_human_move {
                match self.mode {
                    GameMode::HumanVsAi => {
                        if self.game_over.is_none() {
                            self.trigger_ai(cx);
                        }
                    }
                    GameMode::NetworkPvp => {
                        if let Some(tx) = &self.net_out {
                            // 终局着法也要发送，让对端看到绝杀
                            let _ = tx.try_send(format!("MOVE {}\n", move_text(&anim.mv)));
                        }
                    }
                    GameMode::HumanVsHuman => {}
                }
            }
        }
    }
}
