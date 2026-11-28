use std::num::NonZero;

use rodio::{DeviceSinkBuilder, MixerDeviceSink, buffer::SamplesBuffer};

const SAMPLE_RATE: u32 = 44_100;

pub struct SoundEngine {
    /// 必须一直持有 MixerDeviceSink，一旦 drop 声音就会中断
    _sink: Option<MixerDeviceSink>,
    pub muted: bool,
    select_buf: SamplesBuffer,
    move_buf: SamplesBuffer,
    capture_buf: SamplesBuffer,
    check_buf: SamplesBuffer, // 新增：将军警示音
    win_buf: SamplesBuffer,
}

impl SoundEngine {
    pub fn new() -> Self {
        // 如果设备无声卡，优雅降级为静音模式，绝不 panic
        let mut sink = DeviceSinkBuilder::open_default_sink().ok();
        if let Some(ref mut s) = sink {
            s.log_on_drop(false);
        }

        Self {
            _sink: sink,
            muted: false,
            select_buf: synth_jade_tap(0.035, 1950.0, 820.0, 0.28, 0.002),
            move_buf: synth_jade_tap(0.095, 1180.0, 340.0, 0.55, 0.004),
            capture_buf: synth_jade_tap(0.140, 1520.0, 260.0, 0.80, 0.007),
            check_buf: synth_check_alert(), // 新增
            win_buf: synth_chime(),
        }
    }

    pub fn play_select(&self) {
        self.play_buf(&self.select_buf);
    }

    pub fn play_move(&self) {
        self.play_buf(&self.move_buf);
    }

    pub fn play_capture(&self) {
        self.play_buf(&self.capture_buf);
    }

    pub fn play_game_over(&self) {
        self.play_buf(&self.win_buf);
    }

    fn play_buf(&self, buf: &SamplesBuffer) {
        if self.muted {
            return;
        }
        if let Some(ref sink) = self._sink {
            // 直接扔进混音器后台播放，不阻塞 UI，且支持快速连走时的音效自然叠加
            sink.mixer().add(buf.clone());
        }
    }

    pub fn play_check(&self) {
        self.play_buf(&self.check_buf);
    }
}

/// 物理建模简化合成：模拟玉棋子落在木棋盘上的“哒/啪”声（敲击瞬态噪声 + 玉脆谐波 + 木腔共鸣）
fn synth_jade_tap(
    duration_sec: f32,
    jade_freq: f32,
    wood_freq: f32,
    volume: f32,
    noise_ms: f32,
) -> SamplesBuffer {
    let total = (SAMPLE_RATE as f32 * duration_sec) as usize;
    let mut samples = Vec::with_capacity(total);
    let mut rng: u32 = 0x9E37_79B9;

    for i in 0..total {
        let t = i as f32 / SAMPLE_RATE as f32;

        // 快速 Xorshift 伪随机白噪声，用于模拟最初几毫秒的硬物碰撞声
        rng ^= rng << 13;
        rng ^= rng >> 17;
        rng ^= rng << 5;
        let white = (rng as f32 / u32::MAX as f32) * 2.0 - 1.0;

        let attack = (t / 0.0008).min(1.0);
        let click_env = (-t / noise_ms).exp();
        let jade_env = (-t / (duration_sec * 0.18)).exp();
        let wood_env = (-t / (duration_sec * 0.28)).exp();

        let jade_tone = (2.0 * std::f32::consts::PI * jade_freq * t).sin() * 0.55
            + (2.0 * std::f32::consts::PI * (jade_freq * 2.37) * t).sin() * 0.25;
        let wood_body = (2.0 * std::f32::consts::PI * wood_freq * t).sin() * 0.70;

        let sample = attack
            * volume
            * (white * click_env * 0.75 + jade_tone * jade_env * 0.45 + wood_body * wood_env * 0.55);

        samples.push(sample.clamp(-1.0, 1.0));
    }

    SamplesBuffer::new(
        NonZero::new(1).unwrap(),
        NonZero::new(SAMPLE_RATE).unwrap(),
        samples,
    )
}

/// 胜负结束时的玉磬双音提示
fn synth_chime() -> SamplesBuffer {
    let duration_sec = 0.45;
    let total = (SAMPLE_RATE as f32 * duration_sec) as usize;
    let mut samples = Vec::with_capacity(total);

    for i in 0..total {
        let t = i as f32 / SAMPLE_RATE as f32;
        let f1 = 523.25; // C5
        let f2 = 659.25; // E5（0.08s 后响起）

        let env1 = (t / 0.005).min(1.0) * (-t / 0.14).exp();
        let s1 = (2.0 * std::f32::consts::PI * f1 * t).sin() * env1 * 0.32;

        let t2 = (t - 0.08).max(0.0);
        let env2 = if t > 0.08 {
            (t2 / 0.005).min(1.0) * (-t2 / 0.18).exp()
        } else {
            0.0
        };
        let s2 = (2.0 * std::f32::consts::PI * f2 * t2).sin() * env2 * 0.32;

        samples.push((s1 + s2).clamp(-1.0, 1.0));
    }

    SamplesBuffer::new(
        NonZero::new(1).unwrap(),
        NonZero::new(SAMPLE_RATE).unwrap(),
        samples,
    )
}

/// 将军警示音：清脆玉磬紧促双响（A5 -> D6），提醒玩家老将受危
fn synth_check_alert() -> SamplesBuffer {
    let duration_sec = 0.36;
    let total = (SAMPLE_RATE as f32 * duration_sec) as usize;
    let mut samples = Vec::with_capacity(total);

    for i in 0..total {
        let t = i as f32 / SAMPLE_RATE as f32;

        // 第一声：清亮短促 A5 (880Hz) + 泛音
        let env1 = (t / 0.002).min(1.0) * (-t / 0.06).exp();
        let s1 = ((2.0 * std::f32::consts::PI * 880.0 * t).sin() * 0.65
            + (2.0 * std::f32::consts::PI * 1760.0 * t).sin() * 0.25)
            * env1
            * 0.42;

        // 第二声：0.075s 后上扬 D6 (1174.66Hz)，形成警觉感
        let t2 = (t - 0.075).max(0.0);
        let s2 = if t > 0.075 {
            let env2 = (t2 / 0.002).min(1.0) * (-t2 / 0.11).exp();
            ((2.0 * std::f32::consts::PI * 1174.66 * t2).sin() * 0.7
                + (2.0 * std::f32::consts::PI * 2349.32 * t2).sin() * 0.25)
                * env2
                * 0.48
        } else {
            0.0
        };

        samples.push((s1 + s2).clamp(-1.0, 1.0));
    }

    SamplesBuffer::new(
        NonZero::new(1).unwrap(),
        NonZero::new(SAMPLE_RATE).unwrap(),
        samples,
    )
}