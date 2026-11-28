/*
 * 对局规则模块 - 重复着法限制
 *
 * 中国象棋中同一着法（同一方的同一颗棋子走到同一目标点）反复出现属于长打，
 * 达到阈值后必须变着。此模块提供重复计数与判定能力：
 * - 同一着法最多允许重复 MAX_MOVE_REPEAT 次
 * - 达到阈值后提示并禁止再次走该着法
 */

use crate::board::Move;

/// 同一着法最多允许重复的次数，达到该阈值后必须变着
pub const MAX_MOVE_REPEAT: i32 = 5;

/// 判断两个走法是否为“同样的着法”（同一方、同起点、同终点）
pub fn is_same_move(a: &Move, b: &Move) -> bool {
    a.player == b.player && a.from == b.from && a.to == b.to
}

/// 统计某个着法在历史中已出现的次数
pub fn count_repeat(history: &[Move], m: &Move) -> i32 {
    history
        .iter()
        .filter(|h| is_same_move(h, m))
        .count() as i32
}

/// 该着法是否已重复到阈值（必须变着）
pub fn is_repeat_forbidden(history: &[Move], m: &Move) -> bool {
    count_repeat(history, m) >= MAX_MOVE_REPEAT
}

/// 着法的文本形式，如 "b2e2"
pub fn move_text(m: &Move) -> String {
    format!("{}{}", m.from.to_string(), m.to.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::{Chess, Player, Position};

    fn sample_move(player: Player, from: (i32, i32), to: (i32, i32)) -> Move {
        Move {
            player,
            from: Position::new(from.0, from.1),
            to: Position::new(to.0, to.1),
            chess: Chess::None,
            capture: Chess::None,
        }
    }

    #[test]
    fn same_move_counts_by_side_and_squares() {
        let a = sample_move(Player::Red, (9, 0), (7, 0));
        let b = sample_move(Player::Red, (9, 0), (7, 0));
        let other_side = sample_move(Player::Black, (9, 0), (7, 0));
        let other_target = sample_move(Player::Red, (9, 0), (7, 2));

        assert!(is_same_move(&a, &b));
        assert!(!is_same_move(&a, &other_side));
        assert!(!is_same_move(&a, &other_target));

        let history = vec![a.clone(), a.clone(), b, other_side, other_target];
        assert_eq!(count_repeat(&history, &a), 3);
    }

    #[test]
    fn move_is_forbidden_after_reaching_threshold() {
        let m = sample_move(Player::Red, (9, 0), (7, 0));
        let mut history = vec![];

        for _ in 0..MAX_MOVE_REPEAT {
            assert!(!is_repeat_forbidden(&history, &m));
            history.push(m.clone());
        }
        assert!(is_repeat_forbidden(&history, &m));
    }
}
