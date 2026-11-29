use engine::board::{Board, Player};
use engine::engine::UCCIEngine;
use gpui::*;
use std::time::Duration;

use super::{ChessView, GameMode};

/// 局域网联机使用的固定端口
const PORT: u16 = 9981;

/// 当前所处的界面
enum Screen {
    /// 登录（输入昵称）
    Login,
    /// 游戏大厅（选择模式）
    Lobby,
    /// 联机设置（做房主 / 加入）
    MatchSetup,
    /// 匹配中（等待连接，可取消）
    Matching { status: String },
    /// 对局中
    Playing { mode: PlayMode },
}

#[derive(Clone, Copy, PartialEq)]
enum PlayMode {
    Ai,
    LocalPvp,
    Network,
}

/// 顶层视图：承载 登录 → 大厅 → 匹配 → 对局 的界面路由与局域网通信
pub struct RootView {
    focus_handle: FocusHandle,
    screen: Screen,
    nickname: String,
    /// 联机时对手昵称
    opponent: String,
    /// 当前界面的文本输入缓冲（登录昵称 / 加入 IP 共用）
    input: String,
    /// 提示信息（如连接失败、对手断开）
    notice: Option<String>,
    /// 对局视图实体
    chess: Option<Entity<ChessView>>,
    /// 联机出站通道（退出时发 BYE）
    net_out: Option<async_channel::Sender<String>>,
    /// 联机时本地所执一方
    local_side: Player,
    /// 连接 / 读 / 写 / 前台 drain 任务，drop 即取消
    tasks: Vec<Task<()>>,
    /// 输入框是否处于点击聚焦态（决定高亮边框与光标显示）
    input_focused: bool,
    /// 光标闪烁当前相位（可见为 true）
    caret_visible: bool,
    /// 光标闪烁定时任务，drop 即停止
    blink_task: Option<Task<()>>,
    /// 「复制 IP」后的短暂反馈态
    ip_copied: bool,
    /// 复制反馈的自动清除任务，drop 即取消
    copy_task: Option<Task<()>>,
}

impl RootView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            screen: Screen::Login,
            nickname: String::new(),
            opponent: String::new(),
            input: String::new(),
            notice: None,
            chess: None,
            net_out: None,
            local_side: Player::Red,
            tasks: Vec::new(),
            input_focused: false,
            caret_visible: false,
            blink_task: None,
            ip_copied: false,
            copy_task: None,
        }
    }

    fn accepts_text(&self) -> bool {
        matches!(self.screen, Screen::Login | Screen::MatchSetup)
    }

    fn on_key(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) {
        if !self.accepts_text() {
            return;
        }
        // 粘贴：Ctrl+V（Windows/Linux）或 Cmd+V（macOS）
        let m = &ev.keystroke.modifiers;
        if ev.keystroke.key == "v" && (m.control || m.platform) {
            self.paste_into_input(cx);
            return;
        }
        match ev.keystroke.key.as_str() {
            "backspace" => {
                self.input.pop();
                cx.notify();
            }
            "enter" => match self.screen {
                Screen::Login => self.enter_lobby(cx),
                Screen::MatchSetup => self.start_join(cx),
                _ => {}
            },
            _ => {
                if let Some(ch) = ev.keystroke.key_char.clone() {
                    if !ch.is_empty() && ch.chars().all(|c| !c.is_control()) {
                        self.input.push_str(&ch);
                        cx.notify();
                    }
                }
            }
        }
    }

    /// 从剪贴板粘贴到当前输入框：按单行处理，滤除换行与控制字符
    fn paste_into_input(&mut self, cx: &mut Context<Self>) {
        let Some(item) = cx.read_from_clipboard() else {
            return;
        };
        let Some(text) = item.text() else {
            return;
        };
        let cleaned: String = text.chars().filter(|c| !c.is_control()).collect();
        let cleaned = cleaned.trim();
        if !cleaned.is_empty() {
            self.input.push_str(cleaned);
            cx.notify();
        }
    }

    // ---------- 输入聚焦与光标闪烁 ----------

    /// 点击输入框：抢占键盘焦点，进入高亮聚焦态并启动光标闪烁
    fn focus_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.accepts_text() {
            return;
        }
        window.focus(&self.focus_handle, cx);
        self.input_focused = true;
        self.caret_visible = true;
        self.start_blink(cx);
        cx.notify();
    }

    /// 以 530ms 为周期翻转光标可见性；失焦或离开界面即自行结束
    fn start_blink(&mut self, cx: &mut Context<Self>) {
        let bg = cx.background_executor().clone();
        let task = cx.spawn(async move |weak, cx| {
            loop {
                bg.timer(Duration::from_millis(530)).await;
                let keep = weak
                    .update(cx, |this, cx| {
                        if !this.input_focused {
                            return false;
                        }
                        this.caret_visible = !this.caret_visible;
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if !keep {
                    break;
                }
            }
        });
        self.blink_task = Some(task);
    }

    /// 退出聚焦态并停止光标闪烁、清除复制反馈（切换界面时调用）
    fn reset_input_focus(&mut self) {
        self.input_focused = false;
        self.caret_visible = false;
        self.blink_task = None;
        self.ip_copied = false;
        self.copy_task = None;
    }

    /// 复制本机 IP 到剪贴板，并短暂显示「已复制」反馈（1.4s 后自动复原）
    fn copy_ip(&mut self, ip: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(ip));
        self.ip_copied = true;
        cx.notify();
        let bg = cx.background_executor().clone();
        let task = cx.spawn(async move |weak, cx| {
            bg.timer(Duration::from_millis(1400)).await;
            let _ = weak.update(cx, |this, cx| {
                this.ip_copied = false;
                cx.notify();
            });
        });
        self.copy_task = Some(task);
    }

    // ---------- 界面流转 ----------

    fn enter_lobby(&mut self, cx: &mut Context<Self>) {
        let name = self.input.trim();
        self.nickname = if name.is_empty() {
            "玩家".to_string()
        } else {
            name.to_string()
        };
        self.input.clear();
        self.reset_input_focus();
        self.notice = None;
        self.screen = Screen::Lobby;
        cx.notify();
    }

    fn start_ai(&mut self, cx: &mut Context<Self>) {
        let chess = cx.new(|_cx| ChessView::new(Board::init(), fresh_engine()));
        self.chess = Some(chess);
        self.notice = None;
        self.screen = Screen::Playing { mode: PlayMode::Ai };
        cx.notify();
    }

    fn start_local_pvp(&mut self, cx: &mut Context<Self>) {
        let chess = cx.new(|_cx| {
            let mut v = ChessView::new(Board::init(), fresh_engine());
            v.mode = GameMode::HumanVsHuman;
            v
        });
        self.chess = Some(chess);
        self.notice = None;
        self.screen = Screen::Playing {
            mode: PlayMode::LocalPvp,
        };
        cx.notify();
    }

    fn enter_match_setup(&mut self, cx: &mut Context<Self>) {
        self.input.clear();
        self.reset_input_focus();
        self.notice = None;
        self.screen = Screen::MatchSetup;
        cx.notify();
    }

    fn back_to_lobby(&mut self, cx: &mut Context<Self>) {
        self.tasks.clear();
        self.input.clear();
        self.reset_input_focus();
        self.notice = None;
        self.screen = Screen::Lobby;
        cx.notify();
    }

    fn cancel_matching(&mut self, cx: &mut Context<Self>) {
        self.tasks.clear();
        self.reset_input_focus();
        self.screen = Screen::MatchSetup;
        cx.notify();
    }

    // ---------- 网络 ----------

    fn start_host(&mut self, cx: &mut Context<Self>) {
        self.reset_input_focus();
        self.notice = None;
        self.screen = Screen::Matching {
            status: format!("等待对手加入…（端口 {}）", PORT),
        };
        cx.notify();

        let (res_tx, res_rx) = async_channel::bounded::<std::io::Result<async_net::TcpStream>>(1);
        let bg = cx.background_spawn(async move {
            let result = async {
                let listener = async_net::TcpListener::bind(("0.0.0.0", PORT)).await?;
                let (stream, _addr) = listener.accept().await?;
                Ok::<_, std::io::Error>(stream)
            }
            .await;
            let _ = res_tx.send(result).await;
        });
        let fg = cx.spawn(async move |weak, cx| {
            if let Ok(result) = res_rx.recv().await {
                let _ = weak.update(cx, |root, cx| match result {
                    Ok(stream) => root.on_connected(stream, Player::Red, cx),
                    Err(e) => root.on_connect_failed(format!("监听失败: {}", e), cx),
                });
            }
        });
        self.tasks.push(bg);
        self.tasks.push(fg);
    }

    fn start_join(&mut self, cx: &mut Context<Self>) {
        let ip = self.input.trim().to_string();
        if ip.is_empty() {
            self.notice = Some("请输入房主 IP 地址".to_string());
            cx.notify();
            return;
        }
        self.reset_input_focus();
        self.notice = None;
        self.screen = Screen::Matching {
            status: format!("正在连接 {}:{} …", ip, PORT),
        };
        cx.notify();

        let addr = format!("{}:{}", ip, PORT);
        let (res_tx, res_rx) = async_channel::bounded::<std::io::Result<async_net::TcpStream>>(1);
        let bg = cx.background_spawn(async move {
            let result = async_net::TcpStream::connect(addr).await;
            let _ = res_tx.send(result).await;
        });
        let fg = cx.spawn(async move |weak, cx| {
            if let Ok(result) = res_rx.recv().await {
                let _ = weak.update(cx, |root, cx| match result {
                    Ok(stream) => root.on_connected(stream, Player::Black, cx),
                    Err(e) => root.on_connect_failed(format!("连接失败: {}", e), cx),
                });
            }
        });
        self.tasks.push(bg);
        self.tasks.push(fg);
    }

    fn on_connect_failed(&mut self, msg: String, cx: &mut Context<Self>) {
        self.tasks.clear();
        self.reset_input_focus();
        self.notice = Some(msg);
        self.screen = Screen::MatchSetup;
        cx.notify();
    }

    fn on_connected(
        &mut self,
        stream: async_net::TcpStream,
        local_side: Player,
        cx: &mut Context<Self>,
    ) {
        // 连接阶段的 listener/connect 任务已完成，清理
        self.tasks.clear();

        let (out_tx, out_rx) = async_channel::unbounded::<String>();
        let (inbox_tx, inbox_rx) = async_channel::unbounded::<String>();

        let mut writer = stream.clone();
        let reader = stream.clone();
        drop(stream);

        // 写任务：把出站行写进 socket
        let write_task = cx.background_spawn(async move {
            use futures_lite::AsyncWriteExt;
            while let Ok(line) = out_rx.recv().await {
                if writer.write_all(line.as_bytes()).await.is_err() {
                    break;
                }
                if writer.flush().await.is_err() {
                    break;
                }
            }
        });

        // 读任务：逐行读 socket，转发到 inbox；断线时补发一行 BYE
        let read_task = cx.background_spawn(async move {
            use futures_lite::{AsyncBufReadExt, StreamExt};
            let buffered = futures_lite::io::BufReader::new(reader);
            let mut lines = buffered.lines();
            while let Some(item) = lines.next().await {
                match item {
                    Ok(line) => {
                        if inbox_tx.send(line).await.is_err() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
            let _ = inbox_tx.send("BYE".to_string()).await;
        });

        // 前台 drain：把收到的行应用到 UI
        let drain_task = cx.spawn(async move |weak, cx| {
            while let Ok(line) = inbox_rx.recv().await {
                if weak
                    .update(cx, |root, cx| root.handle_net_message(line, cx))
                    .is_err()
                {
                    break;
                }
            }
        });

        let chess =
            cx.new(|_cx| ChessView::new_network(Board::init(), fresh_engine(), local_side, out_tx.clone()));

        self.chess = Some(chess);
        self.net_out = Some(out_tx.clone());
        self.local_side = local_side;
        self.opponent.clear();
        self.tasks = vec![write_task, read_task, drain_task];

        // 握手：互发昵称
        let _ = out_tx.try_send(format!("HELLO {}\n", self.nickname));

        self.notice = None;
        self.screen = Screen::Playing {
            mode: PlayMode::Network,
        };
        cx.notify();
    }

    fn handle_net_message(&mut self, line: String, cx: &mut Context<Self>) {
        let line = line.trim();
        if line.is_empty() {
            return;
        }
        if let Some(name) = line.strip_prefix("HELLO ") {
            self.opponent = name.trim().to_string();
            cx.notify();
        } else if let Some(mv) = line.strip_prefix("MOVE ") {
            let mv = mv.trim().to_string();
            if let Some(chess) = self.chess.clone() {
                chess.update(cx, |v, cx| v.apply_remote_move(&mv, cx));
            }
        } else if line == "BYE" {
            self.on_disconnected(cx);
        }
        // 未识别的行忽略，保证前向兼容
    }

    fn on_disconnected(&mut self, cx: &mut Context<Self>) {
        self.tasks.clear();
        self.net_out = None;
        self.chess = None;
        self.opponent.clear();
        self.notice = Some("对手已断开连接".to_string());
        self.screen = Screen::Lobby;
        cx.notify();
    }

    fn leave_game(&mut self, cx: &mut Context<Self>) {
        if let Some(tx) = &self.net_out {
            let _ = tx.try_send("BYE\n".to_string());
        }
        self.tasks.clear();
        self.net_out = None;
        self.chess = None;
        self.opponent.clear();
        self.notice = None;
        self.screen = Screen::Lobby;
        cx.notify();
    }

    // ---------- 渲染 ----------

    /// 房主信息区：显示本机 IP，并提供一键复制按钮
    fn ip_info(&self, ip: Option<String>, cx: &mut Context<Self>) -> Div {
        let Some(ip) = ip else {
            return div()
                .text_size(px(12.0))
                .text_color(rgb(0xacc4b6))
                .child(format!("端口 {}（请在系统设置中查看本机 IP）", PORT));
        };

        let for_click = ip.clone();
        let (btn_label, btn_bg) = if self.ip_copied {
            ("✓ 已复制", rgba(0x2f6049e6))
        } else {
            ("复制 IP", rgba(0xffffff1a))
        };

        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .text_size(px(13.0))
                            .text_color(rgb(0xe8f0ea))
                            .child(format!("本机 IP：{}", ip)),
                    )
                    .child(
                        div()
                            .id("btn-copy-ip")
                            .px(px(9.0))
                            .h(px(24.0))
                            .rounded_md()
                            .bg(btn_bg)
                            .border_1()
                            .border_color(rgb(0x56a07c))
                            .hover(|s| s.bg(rgba(0xffffff33)))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(11.0))
                            .text_color(rgb(0xdcefe3))
                            .child(btn_label)
                            .on_click(cx.listener(move |this, _e, _w, cx| {
                                this.copy_ip(for_click.clone(), cx)
                            })),
                    ),
            )
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(rgb(0x8ba89b))
                    .child(format!("端口 {}  ·  复制后发给对方加入", PORT)),
            )
    }

    fn text_field(&self, placeholder: &str, cx: &mut Context<Self>) -> Stateful<Div> {
        let focused = self.input_focused;
        // 聚焦且处于点亮相位时显示金色光标；其余时候透明（保持排版宽度稳定）
        let caret_color = if focused && self.caret_visible {
            rgb(0xe9cf86)
        } else {
            rgba(0x00000000)
        };
        let caret = || div().text_color(caret_color).child("▏");

        let body = if self.input.is_empty() {
            let row = div().flex().items_center();
            let row = if focused { row.child(caret()) } else { row };
            row.child(div().text_color(rgb(0x6f8579)).child(placeholder.to_string()))
        } else {
            let row = div()
                .flex()
                .items_center()
                .text_color(rgb(0xf0ead6))
                .child(self.input.clone());
            if focused { row.child(caret()) } else { row }
        };

        // 聚焦态：金色高亮边框 + 柔和光环；静息态：低调墨绿描边、无光环
        let border = if focused { rgb(0xc89b3c) } else { rgb(0x3d544a) };
        let ring = if focused {
            rgba(0xc89b3c66)
        } else {
            rgba(0x00000000)
        };

        div()
            .id("text-input")
            .w(px(252.0))
            .h(px(42.0))
            .px_3()
            .rounded_md()
            .bg(rgba(0x0e1613cc))
            .border_1()
            .border_color(border)
            .cursor_pointer()
            .shadow(vec![
                // 金色聚焦光环（静息态为透明，不显示）
                BoxShadow {
                    color: ring.into(),
                    offset: point(px(0.0), px(0.0)),
                    blur_radius: px(7.0),
                    spread_radius: px(1.0),
                    inset: false,
                },
                // 内阴影，营造凹陷输入区
                BoxShadow {
                    color: rgba(0x00000066).into(),
                    offset: point(px(0.0), px(1.0)),
                    blur_radius: px(3.0),
                    spread_radius: px(0.0),
                    inset: true,
                },
            ])
            .flex()
            .items_center()
            .text_size(px(15.0))
            .child(body)
            .on_click(cx.listener(|this, _e, window, cx| this.focus_input(window, cx)))
    }

    fn render_login(&self, cx: &mut Context<Self>) -> Div {
        card()
            .child(emblem())
            .child(title("中国象棋"))
            .child(subtitle("输入昵称，落子手谈"))
            .child(self.text_field("输入昵称…", cx))
            .children(self.notice.clone().map(notice_banner))
            .child(
                primary_button("btn-login", "进入大厅")
                    .on_click(cx.listener(|this, _e, _w, cx| this.enter_lobby(cx))),
            )
    }

    fn render_lobby(&self, cx: &mut Context<Self>) -> Div {
        card()
            .child(title("游戏大厅"))
            .child(subtitle(&format!("欢迎，{}", self.nickname)))
            .children(self.notice.clone().map(notice_banner))
            .child(
                primary_button("btn-ai", "人机对弈")
                    .on_click(cx.listener(|this, _e, _w, cx| this.start_ai(cx))),
            )
            .child(
                menu_button("btn-local", "本地双人（同屏）")
                    .on_click(cx.listener(|this, _e, _w, cx| this.start_local_pvp(cx))),
            )
            .child(
                menu_button("btn-online", "联机对弈（局域网）")
                    .on_click(cx.listener(|this, _e, _w, cx| this.enter_match_setup(cx))),
            )
    }

    fn render_match_setup(&self, cx: &mut Context<Self>) -> Div {
        let ip = local_ip();
        card()
            .child(title("联机对弈"))
            .child(subtitle("房主创建房间后，把本机 IP 告诉对方"))
            .children(self.notice.clone().map(notice_banner))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_2()
                    .w(px(268.0))
                    .p_3()
                    .rounded_md()
                    .bg(rgba(0xffffff0d))
                    .border_1()
                    .border_color(rgb(0x3d544a))
                    .child(self.ip_info(ip, cx))
                    .child(
                        primary_button("btn-host", "创建房间（做房主）")
                            .on_click(cx.listener(|this, _e, _w, cx| this.start_host(cx))),
                    ),
            )
            .child(subtitle("— 或 —"))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_2()
                    .child(self.text_field("输入房主 IP，如 192.168.1.5", cx))
                    .child(
                        primary_button("btn-join", "加入房间")
                            .on_click(cx.listener(|this, _e, _w, cx| this.start_join(cx))),
                    ),
            )
            .child(
                menu_button("btn-back", "返回大厅")
                    .on_click(cx.listener(|this, _e, _w, cx| this.back_to_lobby(cx))),
            )
    }

    fn render_matching(&self, status: String, cx: &mut Context<Self>) -> Div {
        card()
            .child(title("匹配中"))
            .child(subtitle(&status))
            .child(
                menu_button("btn-cancel", "取消")
                    .on_click(cx.listener(|this, _e, _w, cx| this.cancel_matching(cx))),
            )
    }

    fn render_playing(&self, mode: PlayMode, cx: &mut Context<Self>) -> AnyElement {
        let Some(chess) = self.chess.clone() else {
            return div().into_any_element();
        };

        let center = match mode {
            PlayMode::Ai => "人机对弈".to_string(),
            PlayMode::LocalPvp => "本地双人".to_string(),
            PlayMode::Network => {
                if self.opponent.is_empty() {
                    "联机对弈 · 等待对手…".to_string()
                } else {
                    format!("联机对弈 · 对手: {}", self.opponent)
                }
            }
        };
        let you = if mode == PlayMode::Network {
            let side = if self.local_side == Player::Red {
                "执红"
            } else {
                "执黑"
            };
            format!("你: {} ({})", self.nickname, side)
        } else {
            format!("你: {}", self.nickname)
        };

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(0x1e1e1e))
            .child(
                div()
                    .h(px(44.0))
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_4()
                    .bg(rgb(0x2a2a2a))
                    .border_b_1()
                    .border_color(rgb(0x3a3a3a))
                    .child(
                        div()
                            .text_size(px(13.0))
                            .text_color(rgb(0xdddddd))
                            .child(you),
                    )
                    .child(
                        div()
                            .text_size(px(13.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(0xf0c060))
                            .child(center),
                    )
                    .child(
                        div()
                            .id("btn-exit")
                            .px_3()
                            .h(px(30.0))
                            .rounded_md()
                            .bg(rgb(0x5a2a2a))
                            .hover(|s| s.bg(rgb(0x6a3030)))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(13.0))
                            .text_color(rgb(0xffdddd))
                            .child("退出")
                            .on_click(cx.listener(|this, _e, _w, cx| this.leave_game(cx))),
                    ),
            )
            .child(chess)
            .into_any_element()
    }
}

impl Render for RootView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content: Div = match &self.screen {
            Screen::Login => self.render_login(cx),
            Screen::Lobby => self.render_lobby(cx),
            Screen::MatchSetup => self.render_match_setup(cx),
            Screen::Matching { status } => self.render_matching(status.clone(), cx),
            Screen::Playing { mode } => return self.render_playing(*mode, cx),
        };

        div()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _w, cx| this.on_key(ev, cx)))
            .size_full()
            .bg(linear_gradient(
                160.0,
                linear_color_stop(rgb(0x1c2822), 0.0),
                linear_color_stop(rgb(0x0d1410), 1.0),
            ))
            .flex()
            .items_center()
            .justify_center()
            .child(content)
            .into_any_element()
    }
}

// ---------- 无状态渲染辅助 ----------

fn card() -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap_4()
        .w(px(340.0))
        .p(px(30.0))
        .rounded_lg()
        .bg(linear_gradient(
            160.0,
            linear_color_stop(rgb(0x25352d), 0.0),
            linear_color_stop(rgb(0x18231e), 1.0),
        ))
        .border_1()
        .border_color(rgb(0x3b5248))
        .shadow(vec![
            // 托起卡片的柔和落影
            BoxShadow {
                color: rgba(0x00000099).into(),
                offset: point(px(0.0), px(18.0)),
                blur_radius: px(44.0),
                spread_radius: px(-10.0),
                inset: false,
            },
            // 顶缘一线暖金高光
            BoxShadow {
                color: rgba(0xf2e6c018).into(),
                offset: point(px(0.0), px(1.0)),
                blur_radius: px(0.0),
                spread_radius: px(0.0),
                inset: true,
            },
        ])
}

/// 登录页徽标：金环玉面红字「帥」，呼应棋子质感
fn emblem() -> Div {
    div()
        .size(px(94.0))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(linear_gradient(
            145.0,
            linear_color_stop(rgb(0xe9cf86), 0.0),
            linear_color_stop(rgb(0xb8912f), 1.0),
        ))
        .shadow(vec![
            BoxShadow {
                color: rgba(0x00000066).into(),
                offset: point(px(0.0), px(6.0)),
                blur_radius: px(16.0),
                spread_radius: px(-2.0),
                inset: false,
            },
            // 柔和金色光晕
            BoxShadow {
                color: rgba(0xf5e9c04d).into(),
                offset: point(px(0.0), px(0.0)),
                blur_radius: px(20.0),
                spread_radius: px(2.0),
                inset: false,
            },
        ])
        .child(
            div()
                .size(px(76.0))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(linear_gradient(
                    160.0,
                    linear_color_stop(rgb(0xfbf4e0), 0.0),
                    linear_color_stop(rgb(0xe7d8b4), 1.0),
                ))
                .border_1()
                .border_color(rgba(0xffffffaa))
                .child(
                    div()
                        .text_size(px(42.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(0xb0241f))
                        .child("帥"),
                ),
        )
}

fn title(text: &str) -> Div {
    div()
        .text_size(px(28.0))
        .font_weight(FontWeight::BOLD)
        .text_color(rgb(0xf3ead0))
        .child(text.to_string())
}

fn subtitle(text: &str) -> Div {
    div()
        .text_size(px(13.0))
        .text_color(rgb(0x92a99b))
        .child(text.to_string())
}

fn primary_button(id: &'static str, label: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .w(px(252.0))
        .h(px(44.0))
        .rounded_md()
        .bg(linear_gradient(
            180.0,
            linear_color_stop(rgb(0x3f7a5e), 0.0),
            linear_color_stop(rgb(0x2f6049), 1.0),
        ))
        .border_1()
        .border_color(rgb(0x56a07c))
        .shadow(vec![BoxShadow {
            color: rgba(0x00000055).into(),
            offset: point(px(0.0), px(3.0)),
            blur_radius: px(8.0),
            spread_radius: px(-2.0),
            inset: false,
        }])
        .hover(|s| {
            s.bg(linear_gradient(
                180.0,
                linear_color_stop(rgb(0x4a8c6c), 0.0),
                linear_color_stop(rgb(0x387155), 1.0),
            ))
        })
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(15.0))
        .font_weight(FontWeight::BOLD)
        .text_color(rgb(0xf4ecd6))
        .child(label)
}

fn menu_button(id: &'static str, label: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .w(px(252.0))
        .h(px(44.0))
        .rounded_md()
        .bg(rgba(0xffffff0d))
        .border_1()
        .border_color(rgb(0x3d544a))
        .hover(|s| s.bg(rgba(0xffffff1a)))
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(15.0))
        .text_color(rgb(0xcde0d5))
        .child(label)
}

fn notice_banner(text: String) -> Div {
    div()
        .w(px(252.0))
        .p_2()
        .rounded_md()
        .bg(rgba(0x4a3a1033))
        .border_1()
        .border_color(rgb(0x7a6520))
        .text_size(px(12.0))
        .text_color(rgb(0xe8cf86))
        .child(text)
}

/// 新建一局所需的引擎（开局库为内嵌静态数据，构造开销很小）
fn fresh_engine() -> UCCIEngine {
    UCCIEngine::new(Some(engine::book_data()))
}

/// 取本机局域网 IP（通过 UDP connect 选默认路由网卡，不实际发包）；失败返回 None
fn local_ip() -> Option<String> {
    let sock = std::net::UdpSocket::bind(("0.0.0.0", 0)).ok()?;
    sock.connect(("8.8.8.8", 80)).ok()?;
    Some(sock.local_addr().ok()?.ip().to_string())
}
