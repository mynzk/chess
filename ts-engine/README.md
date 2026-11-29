# ts-engine — Rust 象棋引擎的 TypeScript 等价移植

把 `crates/engine`（Rust）的整套象棋 UCCI 引擎**忠实移植**为可运行的 TypeScript，用于和 Rust 版**逐模块对照逻辑**。
算法、常量、位置价值表、搜索流程全部 1:1 对齐，自测中连 `evaluate(Red)==7` 这类精确数值都与 Rust 单测一致。

## 运行

无需联网安装即可直接跑（仓库已有 `tsx` / Node 24）：

```bash
cd ts-engine

# 1) 自测：搬运了 Rust 的多条 #[test]，逐项核对行为
npx tsx src/selftest.ts

# 2) demo：从开局搜索并输出 bestmove（含开局库命中演示）
npx tsx src/main.ts --demo 5

# 3) UCCI 交互（读 stdin，和 Rust bin 一致）
npx tsx src/main.ts
#   ucci / isready / position startpos moves b2e2 / go depth 5 / quit

# 4) 不加载开局库（强制走搜索）
npx tsx src/main.ts --no-book --demo 5
```

> Node 24 也支持原生类型剥离：`node src/main.ts --demo 5`。
> 想跑类型检查：`npm install && npm run check`（需要 `@types/node`）。

开局库直接复用 Rust 工程的 `../crates/engine/BOOK.DAT`。
Zobrist 随机表在进程启动时生成，「按 FEN 算哈希入库」与「按棋盘算哈希查库」用同一张表，自洽——与 Rust 行为一致。

## 文件对照

| TypeScript | Rust | 内容 |
|---|---|---|
| `src/types.ts` | `board.rs`（顶部）+ 棋盘尺寸 | `Chess` / `ChessType` / `Player` / `Position` / `Move` |
| `src/zobrist.ts` | `zobrist.rs` | 64 位（BigInt）Zobrist 哈希，增量 XOR 更新 |
| `src/constant.ts` | `constant.rs` | `MIN/MAX/RECORD_SIZE/MAX_DEPTH`、`FEN_MAP`、两张 Zobrist 表 |
| `src/rules.ts` | `rules.rs` | 重复着法限制 `MAX_MOVE_REPEAT`、`count_repeat` 等 |
| `src/board.ts` | `board.rs` | 棋盘、走法生成、将军判断、评估（PST）、长将判定、`GameHistory` |
| `src/search.ts` | `search.rs` | **搜索核心**：Alpha-Beta PVS / 置换表 / 空着 / 杀手 / 历史 / 静态搜索 / 迭代加深 |
| `src/engine.ts` | `engine.rs` | `UCCIEngine`：开局库查询、UCCI 协议、`position`、`go` |
| `src/main.ts` | `bin/main.rs` + `engine.rs::start()` | 入口与 stdin 循环 |
| `src/selftest.ts` | 各模块 `#[cfg(test)]` | 行为核对 |

## 命名差异

- Rust `snake_case` → TS `camelCase`（如 `generate_move` → `generateMove`）。
- Rust `enum Chess { Red(ChessType), Black(ChessType), None }` 带数据 → TS 用 15 个驻留实例，可安全 `===` 比较（等价 Rust 的 `PartialEq` + `== Chess::None`）。
- Rust `u64` Zobrist → TS `bigint`，并用 `& ((1n<<64n)-1n)` 保持 64 位无符号语义。
- Rust `(zobrist & (RECORD_SIZE-1))` 的置换表下标用法原样保留（即便 `RECORD_SIZE-1` 并非 2 的幂次掩码）。

## 对照搜索逻辑的入口

想对比「开局库查不到 → 走搜索」这条链路，看这两处：

- `engine.ts` 的 `go()`：先 `searchInBook()`，命中直接 `bestmove`，否则进 `iterativeDeepening()`。
- `search.ts` 的 `alphaBetaPvsInternal()`：置换表探测 → 重复检测 → 叶子转静态搜索 → 空着裁剪 → PVS 主变例搜索 → Beta 剪枝，与 Rust `search.rs:277` 逐行对应。
