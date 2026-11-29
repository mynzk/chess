use engine::{board, engine::UCCIEngine};
use gpui::*;

mod ui;

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() -> anyhow::Result<()> {
    let game = board::Board::init();
    let engine = UCCIEngine::new(Some(engine::book_data()));

    gpui_platform::application()
        .with_assets(ui::ChessAssets)
        .run(move |cx: &mut App| {
            // 关闭最后一个窗口（点击左上角红叉）时彻底退出程序
            cx.on_window_closed(|cx, _window_id| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();

            let win_w = ui::CHESS_BOARD_WIDTH as f32 + 180.0;
            let win_h = ui::CHESS_BOARD_HEIGHT as f32;
            let bounds = Bounds::centered(None, size(px(win_w), px(win_h)), cx);

            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    titlebar: Some(TitlebarOptions {
                        title: Some("中国象棋".into()),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                |_window, cx| cx.new(|_cx| ui::ChessView::new(game, engine)),
            )
            .expect("Failed to open window");

            cx.activate(true);
        });

    Ok(())
}