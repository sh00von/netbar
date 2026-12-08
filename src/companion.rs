use crate::metrics::MetricsSnapshot;
use crate::render::{scale_px, BASE_WIDTH};
use windows::Win32::Foundation::RECT;

pub const CAT_STRIP_BASE_H: i32 = 48;
const CAT_BASE_W: f32 = 44.0;
const CAT_BASE_H: f32 = 38.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatActivity {
    Sit,
    Walk,
    Groom,
    Stretch,
    Play,
    Sleep,
    BoxSit,
    BoxSleep,
    Zoomies,
    Alert,
    Petted,
}

#[derive(Debug, Clone)]
pub struct CatCompanion {
    pub activity: CatActivity,
    pub x_base: f32,
    pub facing_right: bool,
    pub frame: u32,
    pub in_box: bool,
    pub extreme_load: bool,
    state_ticks: u32,
    state_duration: u32,
    quiet_ticks: u32,
    rng_state: u32,
    pub y_bounce_base: f32,
}

impl Default for CatCompanion {
    fn default() -> Self {
        Self::new()
    }
}

impl CatCompanion {
    pub fn new() -> Self {
        Self {
            activity: CatActivity::Sit,
            x_base: BASE_WIDTH as f32 - CAT_BASE_W - 10.0,
            facing_right: false,
            frame: 0,
            in_box: false,
            extreme_load: false,
            state_ticks: 0,
            state_duration: 24,
            quiet_ticks: 0,
            rng_state: 0x5EED_CAFE,
            y_bounce_base: 0.0,
        }
    }

    fn next_rand(&mut self) -> u32 {
        let mut x = self.rng_state;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng_state = x;
        x
    }

    pub fn pet(&mut self) {
        self.activity = CatActivity::Petted;
        self.state_ticks = 0;
        self.state_duration = 14;
        self.quiet_ticks = 0;
    }

    pub fn toggle_box(&mut self) {
        self.quiet_ticks = 0;
        self.state_ticks = 0;
        if self.in_box {
            self.in_box = false;
            self.activity = CatActivity::Sit;
            self.state_duration = 20;
        } else {
            self.in_box = true;
            self.activity = CatActivity::BoxSit;
            self.state_duration = 55;
        }
    }

    pub fn tick(&mut self, metrics: &MetricsSnapshot) {
        self.frame = self.frame.wrapping_add(1);
        self.state_ticks = self.state_ticks.saturating_add(1);

        let total_bps = metrics.down_bps + metrics.up_bps;
        let heavy_traffic = total_bps >= 500_000.0;
        let high_load = metrics.cpu_pct >= 80.0 || metrics.ram_pct >= 85.0;
        self.extreme_load = metrics.cpu_pct >= 95.0;
        let is_quiet = total_bps < 5_000.0 && metrics.cpu_pct < 15.0;

        if is_quiet {
            self.quiet_ticks = self.quiet_ticks.saturating_add(1);
        } else {
            self.quiet_ticks = 0;
        }

        // Priority system reactions (without interrupting an active pet animation)
        if self.activity != CatActivity::Petted {
            if high_load {
                if self.activity != CatActivity::Alert {
                    self.in_box = false;
                    self.activity = CatActivity::Alert;
                    self.state_ticks = 0;
                    self.state_duration = 20;
                }
            } else if heavy_traffic {
                if self.activity != CatActivity::Zoomies {
                    self.in_box = false;
                    self.activity = CatActivity::Zoomies;
                    self.state_ticks = 0;
                    self.state_duration = 24;
                }
            } else if self.activity == CatActivity::Alert || self.activity == CatActivity::Zoomies {
                self.activity = CatActivity::Sit;
                self.state_ticks = 0;
                self.state_duration = 18;
            }
        }

        // Wake up when system gets busy
        if (self.activity == CatActivity::Sleep || self.activity == CatActivity::BoxSleep)
            && !is_quiet
        {
            if self.activity == CatActivity::BoxSleep {
                self.activity = CatActivity::BoxSit;
                self.state_duration = 26;
            } else {
                self.activity = CatActivity::Stretch;
                self.state_duration = 16;
            }
            self.state_ticks = 0;
        }

        let min_x = 4.0_f32;
        let max_x = BASE_WIDTH as f32 - CAT_BASE_W - 4.0;

        self.y_bounce_base = match self.activity {
            CatActivity::Petted if self.state_ticks < 6 => {
                let p = self.state_ticks as f32 / 5.0;
                -(p * std::f32::consts::PI).sin() * if self.in_box { 2.5 } else { 4.5 }
            }
            CatActivity::BoxSit if self.state_ticks < 5 => {
                let p = self.state_ticks as f32 / 4.0;
                -(p * std::f32::consts::PI).sin() * 4.0
            }
            CatActivity::Play => -((self.frame as f32 * 0.7).sin().max(0.0) * 2.5),
            _ => 0.0,
        };

        match self.activity {
            CatActivity::Walk => {
                let step = 1.25_f32;
                if self.facing_right {
                    self.x_base += step;
                    if self.x_base >= max_x {
                        self.x_base = max_x;
                        self.facing_right = false;
                    }
                } else {
                    self.x_base -= step;
                    if self.x_base <= min_x {
                        self.x_base = min_x;
                        self.facing_right = true;
                    }
                }
            }
            CatActivity::Zoomies => {
                let step = 2.8_f32;
                if self.facing_right {
                    self.x_base += step;
                    if self.x_base >= max_x {
                        self.x_base = max_x;
                        self.facing_right = false;
                    }
                } else {
                    self.x_base -= step;
                    if self.x_base <= min_x {
                        self.x_base = min_x;
                        self.facing_right = true;
                    }
                }
            }
            _ => {}
        }

        if self.state_ticks >= self.state_duration {
            self.state_ticks = 0;
            if self.quiet_ticks >= 130 && !high_load && !heavy_traffic {
                if self.in_box {
                    self.activity = CatActivity::BoxSleep;
                } else if self.next_rand().is_multiple_of(3) {
                    self.in_box = true;
                    self.activity = CatActivity::BoxSleep;
                } else {
                    self.in_box = false;
                    self.activity = CatActivity::Sleep;
                }
                self.state_duration = 55;
                return;
            }

            let roll = self.next_rand() % 100;
            self.activity = match self.activity {
                CatActivity::Petted => {
                    if self.in_box {
                        CatActivity::BoxSit
                    } else {
                        CatActivity::Sit
                    }
                }
                CatActivity::BoxSit => {
                    if is_quiet && roll < 45 {
                        CatActivity::BoxSleep
                    } else if roll < 70 {
                        CatActivity::BoxSit
                    } else {
                        self.in_box = false;
                        CatActivity::Sit
                    }
                }
                CatActivity::BoxSleep => {
                    if self.quiet_ticks >= 130 {
                        CatActivity::BoxSleep
                    } else {
                        CatActivity::BoxSit
                    }
                }
                CatActivity::Sleep => {
                    if self.quiet_ticks >= 130 {
                        CatActivity::Sleep
                    } else {
                        CatActivity::Stretch
                    }
                }
                CatActivity::Walk => match roll {
                    0..=30 => CatActivity::Sit,
                    31..=48 => CatActivity::Groom,
                    49..=66 => CatActivity::Play,
                    67..=81 => {
                        self.in_box = true;
                        CatActivity::BoxSit
                    }
                    82..=91 => CatActivity::Stretch,
                    _ => {
                        self.facing_right = !self.facing_right;
                        CatActivity::Walk
                    }
                },
                _ => {
                    self.in_box = false;
                    match roll {
                        0..=39 => {
                            if self.x_base <= min_x + 3.0 {
                                self.facing_right = true;
                            } else if self.x_base >= max_x - 3.0 {
                                self.facing_right = false;
                            } else if (self.next_rand() & 1) == 0 {
                                self.facing_right = !self.facing_right;
                            }
                            CatActivity::Walk
                        }
                        40..=56 => CatActivity::Sit,
                        57..=71 => CatActivity::Groom,
                        72..=84 => CatActivity::Play,
                        85..=94 => {
                            self.in_box = true;
                            CatActivity::BoxSit
                        }
                        _ => CatActivity::Stretch,
                    }
                }
            };
            self.state_duration = match self.activity {
                CatActivity::Walk => 24 + (self.next_rand() % 24),
                CatActivity::Sleep | CatActivity::BoxSleep => 50,
                CatActivity::BoxSit => 38 + (self.next_rand() % 20),
                CatActivity::Play => 24,
                CatActivity::Groom => 22,
                CatActivity::Stretch => 16,
                _ => 20 + (self.next_rand() % 18),
            };
        }
    }

    pub fn sprite_rect(&self, dpi: u32) -> RECT {
        let strip_h = scale_px(CAT_STRIP_BASE_H, dpi);
        let s = dpi as f32 / 96.0;
        let w = (CAT_BASE_W * s).round() as i32;
        let h = (CAT_BASE_H * s).round() as i32;
        let left = (self.x_base * s).round() as i32;
        let top = (strip_h - h + (self.y_bounce_base * s).round() as i32).max(0);
        RECT {
            left,
            top,
            right: left + w,
            bottom: (top + h).min(strip_h),
        }
    }

    pub fn draw_to_bgra(
        &self,
        buf: &mut [u32],
        stride_px: i32,
        strip_h: i32,
        dpi: u32,
        opacity: u8,
    ) {
        let s = dpi as f32 / 96.0;
        let max_origin_x = (stride_px as f32 - CAT_BASE_W * s).max(0.0);
        let origin_x = (self.x_base * s).clamp(0.0, max_origin_x);
        let ground_y = strip_h as f32 + self.y_bounce_base * s;

        let mut c = CatCanvas {
            buf,
            stride_px,
            max_h: strip_h,
            origin_x,
            ground_y,
            s,
            facing_right: self.facing_right,
            opacity,
        };

        let outline = (22, 25, 34);
        let coat = (54, 61, 78);
        let coat_hi = (72, 81, 102);
        let cream = (246, 247, 250);
        let pink = (255, 145, 170);
        let blush = (255, 120, 150);
        let eye_amber = (255, 206, 84);
        let eye_mint = (45, 226, 175);
        let phase = self.frame as f32 * 0.35;

        match self.activity {
            CatActivity::Walk | CatActivity::Zoomies => {
                let is_zoom = self.activity == CatActivity::Zoomies;
                let spd = if is_zoom { 0.85 } else { 0.5 };
                let p = self.frame as f32 * spd;
                let leg_a = p.sin() * 3.8;
                let leg_b = (p + std::f32::consts::PI).sin() * 3.8;
                let bob = (p * 2.0).sin().abs() * 1.1;

                // Speed dust puffs behind paws during Zoomies
                if is_zoom {
                    for i in 0..3 {
                        let age = ((self.frame + i * 3) % 9) as f32 / 9.0;
                        let px = 4.0 - age * 7.0;
                        let py = -2.2 - age * 3.0;
                        let r = 2.6 * (1.0 - age * 0.45);
                        c.circle_alpha(px, py, r, (215, 224, 238), 1.0 - age);
                    }
                }

                // Flowing tail
                let tail_wave = (p * 0.8).sin() * 2.4;
                c.capsule(11.0, -9.5 - bob, 5.0, -15.5 + tail_wave - bob, 2.5, outline);
                c.capsule(11.0, -9.5 - bob, 5.0, -15.5 + tail_wave - bob, 1.6, coat);
                c.circle(4.8, -15.6 + tail_wave - bob, 1.5, cream);

                // Far legs
                c.capsule(14.5, -6.0 - bob, 14.5 + leg_b, -2.0, 2.3, outline);
                c.capsule(14.5, -6.0 - bob, 14.5 + leg_b, -2.0, 1.5, coat);
                c.circle(14.5 + leg_b, -1.8, 1.5, cream);

                c.capsule(25.5, -6.0 - bob, 25.5 + leg_a, -2.0, 2.3, outline);
                c.capsule(25.5, -6.0 - bob, 25.5 + leg_a, -2.0, 1.5, coat);
                c.circle(25.5 + leg_a, -1.8, 1.5, cream);

                // Torso
                c.ellipse(19.5, -10.5 - bob, 9.8, 6.2, outline);
                c.ellipse(19.5, -10.5 - bob, 8.8, 5.2, coat);
                c.ellipse(22.0, -9.2 - bob, 5.0, 3.6, cream);

                // Near legs
                c.capsule(12.5, -6.5 - bob, 12.5 + leg_a, -1.8, 2.5, outline);
                c.capsule(12.5, -6.5 - bob, 12.5 + leg_a, -1.8, 1.6, coat_hi);
                c.circle(12.5 + leg_a, -1.6, 1.6, cream);

                c.capsule(24.0, -6.5 - bob, 24.0 + leg_b, -1.8, 2.5, outline);
                c.capsule(24.0, -6.5 - bob, 24.0 + leg_b, -1.8, 1.6, coat_hi);
                c.circle(24.0 + leg_b, -1.6, 1.6, cream);

                // Head
                c.draw_head(
                    29.5,
                    -18.5 - bob,
                    if is_zoom { eye_mint } else { eye_amber },
                    false,
                    is_zoom,
                    0.8,
                );
            }
            CatActivity::Sleep => {
                let breath = (self.frame as f32 * 0.18).sin() * 0.55;

                // Curled body loaf
                c.ellipse(22.0, -7.8 - breath * 0.5, 13.5, 8.2 + breath, outline);
                c.ellipse(22.0, -7.8 - breath * 0.5, 12.4, 7.2 + breath, coat);
                c.ellipse(22.5, -9.5 - breath * 0.5, 9.0, 4.4, coat_hi);

                // Wrapped tail around front
                c.capsule(11.5, -3.5, 25.5, -2.5, 2.6, outline);
                c.capsule(11.5, -3.5, 25.5, -2.5, 1.7, coat_hi);
                c.circle(25.8, -2.5, 1.6, cream);

                // Resting head
                c.draw_head(26.5, -11.5 - breath * 0.5, eye_amber, true, false, 0.2);

                // Floating soft Zzz
                for i in 0..2 {
                    let t = ((self.frame + i * 10) % 20) as f32 / 20.0;
                    let zx = 34.5 + i as f32 * 3.0 + (t * 3.0).sin() * 1.2;
                    let zy = -23.0 - t * 14.0;
                    c.draw_z(zx, zy, 3.2 - t * 0.6, (165, 215, 255), 1.0 - t * 0.85);
                }
            }
            CatActivity::Stretch => {
                // Classic cat yoga stretch: front low, rump high
                c.capsule(9.5, -14.0, 6.0, -24.0, 2.5, outline);
                c.capsule(9.5, -14.0, 6.0, -24.0, 1.6, coat);
                c.circle(6.0, -24.2, 1.5, cream);

                // Arched back + chest drop
                c.capsule(13.0, -12.5, 25.5, -6.5, 6.4, outline);
                c.capsule(13.0, -12.5, 25.5, -6.5, 5.4, coat);
                c.ellipse(25.0, -6.0, 4.8, 3.5, cream);

                // Hind legs standing tall
                c.capsule(11.5, -11.5, 11.0, -1.8, 2.5, outline);
                c.capsule(11.5, -11.5, 11.0, -1.8, 1.6, coat);
                c.circle(11.0, -1.7, 1.6, cream);

                // Extended front paws on ground
                c.capsule(25.0, -4.5, 33.5, -1.8, 2.3, outline);
                c.capsule(25.0, -4.5, 33.5, -1.8, 1.4, coat_hi);
                c.circle(33.8, -1.8, 1.6, cream);

                c.draw_head(29.0, -13.0, eye_amber, true, false, 0.5);
            }
            CatActivity::Play => {
                // Playful crouch + bouncing mint yarn ball
                let wag = (phase * 1.6).sin() * 3.5;
                c.capsule(13.5, -7.5, 6.5, -14.0 + wag, 2.4, outline);
                c.capsule(13.5, -7.5, 6.5, -14.0 + wag, 1.5, coat);
                c.circle(6.4, -14.1 + wag, 1.4, cream);

                c.ellipse(19.5, -8.5, 8.8, 6.5, outline);
                c.ellipse(19.5, -8.5, 7.8, 5.5, coat);
                c.ellipse(22.5, -7.2, 4.4, 3.8, cream);

                // Front paw batting forward
                let bat = (self.frame as f32 * 0.7).sin().max(0.0) * 3.0;
                c.capsule(24.0, -5.0, 29.0 + bat, -3.0 - bat * 0.5, 2.3, outline);
                c.capsule(24.0, -5.0, 29.0 + bat, -3.0 - bat * 0.5, 1.4, coat_hi);
                c.circle(29.2 + bat, -3.0 - bat * 0.5, 1.5, cream);

                c.draw_head(23.5, -19.0, eye_mint, false, true, 0.4);

                // Bouncing yarn ball
                let ball_hop = (self.frame as f32 * 0.7 + 1.2).sin().abs() * 5.0;
                let bx = 37.5;
                let by = -3.8 - ball_hop;
                c.circle(bx, by, 3.8, outline);
                c.circle(bx, by, 2.9, eye_mint);
                c.capsule(bx - 1.6, by - 1.0, bx + 1.4, by + 1.2, 0.6, (205, 255, 240));
            }
            CatActivity::BoxSit | CatActivity::BoxSleep | CatActivity::Petted if self.in_box => {
                let box_dark = (128, 88, 54);
                let box_kraft = (204, 156, 108);
                let box_hi = (224, 180, 134);
                let box_tape = (238, 224, 198);

                let flap_wiggle = if (self.activity == CatActivity::BoxSit && self.state_ticks < 6)
                    || self.activity == CatActivity::Petted
                {
                    (phase * 2.4).sin() * 2.0
                } else {
                    0.0
                };
                let is_box_sleep = self.activity == CatActivity::BoxSleep;
                let is_box_petted = self.activity == CatActivity::Petted;
                let breath = if is_box_sleep {
                    (self.frame as f32 * 0.18).sin() * 0.45
                } else {
                    0.0
                };
                let head_y = if is_box_sleep {
                    -18.0 + breath
                } else {
                    -22.0 + (phase * 0.6).sin() * 0.4
                };

                // Back interior of cardboard box
                c.rect(9.0, -16.5, 35.0, -1.0, outline);
                c.rect(10.0, -15.5, 34.0, -2.0, box_dark);

                // Cat peeking out of the box
                c.ellipse(22.0, -14.0, 8.8, 5.5, coat);
                c.draw_head(
                    22.0,
                    head_y,
                    eye_amber,
                    is_box_sleep || is_box_petted || self.frame.is_multiple_of(26),
                    false,
                    if is_box_sleep {
                        0.0
                    } else {
                        (phase * 0.35).sin() * 0.7
                    },
                );

                // Front face of cardboard box ("If I fits, I sits")
                c.rect(9.0, -12.5, 35.0, 0.0, outline);
                c.rect(10.0, -11.5, 34.0, -0.8, box_kraft);
                // Side flaps bouncing slightly
                c.capsule(9.5, -12.2, 6.2, -9.2 + flap_wiggle, 1.5, outline);
                c.capsule(9.5, -12.2, 6.2, -9.2 + flap_wiggle, 0.9, box_hi);
                c.capsule(34.5, -12.2, 37.8, -9.2 - flap_wiggle, 1.5, outline);
                c.capsule(34.5, -12.2, 37.8, -9.2 - flap_wiggle, 0.9, box_hi);
                // Packaging tape accent on box front
                c.rect(19.5, -11.5, 24.5, -6.5, box_tape);

                // Cute cream paws draped over front rim of box
                c.ellipse(15.5, -12.2, 2.7, 2.0, outline);
                c.ellipse(15.5, -12.2, 1.9, 1.3, cream);
                c.ellipse(28.5, -12.2, 2.7, 2.0, outline);
                c.ellipse(28.5, -12.2, 1.9, 1.3, cream);

                if is_box_petted {
                    c.ellipse_alpha(15.3, head_y + 2.0, 2.0, 1.1, blush, 0.65);
                    c.ellipse_alpha(28.7, head_y + 2.0, 2.0, 1.1, blush, 0.65);
                    let t = (self.state_ticks as f32 / 13.0).clamp(0.0, 1.0);
                    let hy = -35.0 - t * 8.0;
                    c.draw_heart(22.0, hy, 4.2, blush, 1.0 - t * 0.65);
                }

                if is_box_sleep {
                    for i in 0..2 {
                        let t = ((self.frame + i * 10) % 20) as f32 / 20.0;
                        let zx = 33.5 + i as f32 * 3.0 + (t * 3.0).sin() * 1.1;
                        let zy = -25.0 - t * 13.0;
                        c.draw_z(zx, zy, 3.1 - t * 0.6, (165, 215, 255), 1.0 - t * 0.85);
                    }
                }
            }
            _ => {
                // Sit, Groom, Alert, Petted
                let is_petted = self.activity == CatActivity::Petted;
                let is_alert = self.activity == CatActivity::Alert;
                let is_panic = is_alert && self.extreme_load;
                let is_groom = self.activity == CatActivity::Groom;
                let tail_sway = if is_panic {
                    (phase * 3.0).sin() * 4.5
                } else {
                    (phase * 0.75).sin() * 2.8
                };
                let blinking =
                    !is_alert && (is_petted || is_groom || self.frame.is_multiple_of(26));

                // Tail curled gracefully behind (puffed up when CPU >= 95%)
                let tail_r = if is_panic { 3.6 } else { 2.6 };
                c.capsule(16.0, -4.5, 8.5, -10.5 + tail_sway, tail_r, outline);
                c.capsule(16.0, -4.5, 8.5, -10.5 + tail_sway, tail_r - 0.9, coat);
                if is_panic {
                    c.circle(7.6, -12.2 + tail_sway, 1.6, outline);
                    c.circle(7.6, -12.2 + tail_sway, 1.0, coat_hi);
                }
                c.circle(
                    8.4,
                    -10.6 + tail_sway,
                    if is_panic { 2.2 } else { 1.6 },
                    cream,
                );

                // Seated torso
                c.ellipse(22.0, -9.5, 9.2, 9.0, outline);
                c.ellipse(22.0, -9.5, 8.2, 8.0, coat);

                // Soft tuxedo cream bib
                c.ellipse(22.5, -8.8, 5.2, 6.2, cream);

                // Tucked front paws
                c.ellipse(18.6, -2.5, 2.8, 2.2, outline);
                c.ellipse(18.6, -2.5, 2.0, 1.4, cream);
                c.ellipse(25.4, -2.5, 2.8, 2.2, outline);
                c.ellipse(25.4, -2.5, 2.0, 1.4, cream);

                // Head
                let head_bob = if is_groom {
                    (phase * 1.4).sin() * 0.8
                } else {
                    0.0
                };
                let panic_jitter = if is_panic {
                    if (self.frame & 1) == 0 {
                        -0.6
                    } else {
                        0.6
                    }
                } else {
                    0.0
                };
                c.draw_head(
                    22.2 + panic_jitter,
                    -22.5 + head_bob,
                    if is_alert { eye_mint } else { eye_amber },
                    blinking,
                    is_alert,
                    0.0,
                );

                // Grooming raised paw near cheek
                if is_groom {
                    let lick = (phase * 1.8).sin() * 1.5;
                    c.capsule(26.5, -11.5, 27.5, -17.0 + lick, 2.3, outline);
                    c.capsule(26.5, -11.5, 27.5, -17.0 + lick, 1.4, cream);
                    c.circle(27.5, -17.3 + lick, 1.0, pink);
                }

                // Petted floating heart + blush
                if is_petted {
                    c.ellipse_alpha(15.5, -20.5, 2.0, 1.1, blush, 0.65);
                    c.ellipse_alpha(28.5, -20.5, 2.0, 1.1, blush, 0.65);
                    let t = (self.state_ticks as f32 / 13.0).clamp(0.0, 1.0);
                    let hy = -35.0 - t * 8.0;
                    c.draw_heart(22.2, hy, 4.2, blush, 1.0 - t * 0.65);
                }

                // Alert floating "!" badge (+ falling sweat drop at >= 95% CPU)
                if is_alert && (self.frame % 6) < 5 {
                    c.draw_bang(36.0, -34.0, (255, 195, 70), 1.0);
                }
                if is_panic {
                    let drop_t = (self.frame % 10) as f32 / 10.0;
                    let sy = -28.0 + drop_t * 6.0;
                    c.draw_sweat_drop(32.5, sy, (110, 200, 255), 1.0 - drop_t * 0.6);
                }
            }
        }
    }
}

struct CatCanvas<'a> {
    buf: &'a mut [u32],
    stride_px: i32,
    max_h: i32,
    origin_x: f32,
    ground_y: f32,
    s: f32,
    facing_right: bool,
    opacity: u8,
}

impl CatCanvas<'_> {
    #[inline]
    fn to_px_x(&self, lx: f32) -> f32 {
        let mapped = if self.facing_right {
            lx
        } else {
            CAT_BASE_W - lx
        };
        self.origin_x + mapped * self.s
    }

    #[inline]
    fn to_px_y(&self, ly: f32) -> f32 {
        self.ground_y + ly * self.s
    }

    fn blend_px(&mut self, x: i32, y: i32, rgb: (u8, u8, u8), cov: f32) {
        if x < 0 || x >= self.stride_px || y < 0 || y >= self.max_h {
            return;
        }
        let a = ((cov.clamp(0.0, 1.0) * self.opacity as f32).round() as u32).min(255);
        if a == 0 {
            return;
        }
        let idx = (y * self.stride_px + x) as usize;
        if idx >= self.buf.len() {
            return;
        }
        let dst = self.buf[idx];
        let da = (dst >> 24) & 0xFF;
        if da == 0 {
            self.buf[idx] = premultiply_bgra(rgb.0, rgb.1, rgb.2, a as u8);
            return;
        }
        let dr = (dst >> 16) & 0xFF;
        let dg = (dst >> 8) & 0xFF;
        let db = dst & 0xFF;

        let inv = 255 - a;
        let sr = ((rgb.0 as u32) * a + 127) / 255;
        let sg = ((rgb.1 as u32) * a + 127) / 255;
        let sb = ((rgb.2 as u32) * a + 127) / 255;

        let out_a = (a + ((da * inv + 127) / 255)).min(255);
        let out_r = (sr + ((dr * inv + 127) / 255)).min(out_a);
        let out_g = (sg + ((dg * inv + 127) / 255)).min(out_a);
        let out_b = (sb + ((db * inv + 127) / 255)).min(out_a);

        self.buf[idx] = (out_a << 24) | (out_r << 16) | (out_g << 8) | out_b;
    }

    fn circle(&mut self, lx: f32, ly: f32, lr: f32, rgb: (u8, u8, u8)) {
        self.ellipse_alpha(lx, ly, lr, lr, rgb, 1.0);
    }

    fn circle_alpha(&mut self, lx: f32, ly: f32, lr: f32, rgb: (u8, u8, u8), alpha: f32) {
        self.ellipse_alpha(lx, ly, lr, lr, rgb, alpha);
    }

    fn ellipse(&mut self, lx: f32, ly: f32, lrx: f32, lry: f32, rgb: (u8, u8, u8)) {
        self.ellipse_alpha(lx, ly, lrx, lry, rgb, 1.0);
    }

    fn ellipse_alpha(
        &mut self,
        lx: f32,
        ly: f32,
        lrx: f32,
        lry: f32,
        rgb: (u8, u8, u8),
        alpha: f32,
    ) {
        let cx = self.to_px_x(lx);
        let cy = self.to_px_y(ly);
        let rx = (lrx * self.s).max(0.5);
        let ry = (lry * self.s).max(0.5);
        let min_x = (cx - rx - 1.5).floor() as i32;
        let max_x = (cx + rx + 1.5).ceil() as i32;
        let min_y = (cy - ry - 1.5).floor() as i32;
        let max_y = (cy + ry + 1.5).ceil() as i32;
        let avg_r = 0.5 * (rx + ry);

        for y in min_y..=max_y {
            let dy = (y as f32 + 0.5 - cy) / ry;
            for x in min_x..=max_x {
                let dx = (x as f32 + 0.5 - cx) / rx;
                let norm = (dx * dx + dy * dy).sqrt();
                let dist_px = (norm - 1.0) * avg_r;
                if dist_px <= 0.75 {
                    let cov = (0.75 - dist_px).clamp(0.0, 1.0) * alpha;
                    self.blend_px(x, y, rgb, cov);
                }
            }
        }
    }

    fn capsule(&mut self, lx0: f32, ly0: f32, lx1: f32, ly1: f32, lr: f32, rgb: (u8, u8, u8)) {
        let x0 = self.to_px_x(lx0);
        let y0 = self.to_px_y(ly0);
        let x1 = self.to_px_x(lx1);
        let y1 = self.to_px_y(ly1);
        let r = (lr * self.s).max(0.5);

        let vx = x1 - x0;
        let vy = y1 - y0;
        let len_sq = vx * vx + vy * vy;

        let min_x = (x0.min(x1) - r - 1.5).floor() as i32;
        let max_x = (x0.max(x1) + r + 1.5).ceil() as i32;
        let min_y = (y0.min(y1) - r - 1.5).floor() as i32;
        let max_y = (y0.max(y1) + r + 1.5).ceil() as i32;

        for y in min_y..=max_y {
            let py = y as f32 + 0.5;
            for x in min_x..=max_x {
                let px = x as f32 + 0.5;
                let t = if len_sq > 1e-5 {
                    (((px - x0) * vx + (py - y0) * vy) / len_sq).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let cx = x0 + vx * t;
                let cy = y0 + vy * t;
                let dist = ((px - cx) * (px - cx) + (py - cy) * (py - cy)).sqrt() - r;
                if dist <= 0.75 {
                    let cov = (0.75 - dist).clamp(0.0, 1.0);
                    self.blend_px(x, y, rgb, cov);
                }
            }
        }
    }

    fn triangle(&mut self, p0: (f32, f32), p1: (f32, f32), p2: (f32, f32), rgb: (u8, u8, u8)) {
        let ax = self.to_px_x(p0.0);
        let ay = self.to_px_y(p0.1);
        let bx = self.to_px_x(p1.0);
        let by = self.to_px_y(p1.1);
        let cx = self.to_px_x(p2.0);
        let cy = self.to_px_y(p2.1);

        let min_x = ax.min(bx).min(cx).floor() as i32 - 1;
        let max_x = ax.max(bx).max(cx).ceil() as i32 + 1;
        let min_y = ay.min(by).min(cy).floor() as i32 - 1;
        let max_y = ay.max(by).max(cy).ceil() as i32 + 1;

        let area = (bx - ax) * (cy - ay) - (by - ay) * (cx - ax);
        if area.abs() < 1e-4 {
            return;
        }
        let sign = if area > 0.0 { 1.0 } else { -1.0 };

        let len_ab = ((bx - ax).powi(2) + (by - ay).powi(2)).sqrt().max(1.0);
        let len_bc = ((cx - bx).powi(2) + (cy - by).powi(2)).sqrt().max(1.0);
        let len_ca = ((ax - cx).powi(2) + (ay - cy).powi(2)).sqrt().max(1.0);

        for y in min_y..=max_y {
            let py = y as f32 + 0.5;
            for x in min_x..=max_x {
                let px = x as f32 + 0.5;
                let d0 = sign * ((bx - ax) * (py - ay) - (by - ay) * (px - ax)) / len_ab;
                let d1 = sign * ((cx - bx) * (py - by) - (cy - by) * (px - bx)) / len_bc;
                let d2 = sign * ((ax - cx) * (py - cy) - (ay - cy) * (px - cx)) / len_ca;
                let min_edge = d0.min(d1).min(d2);
                if min_edge >= -0.75 {
                    let cov = (min_edge + 0.75).clamp(0.0, 1.0);
                    self.blend_px(x, y, rgb, cov);
                }
            }
        }
    }

    fn draw_head(
        &mut self,
        cx: f32,
        cy: f32,
        eye_color: (u8, u8, u8),
        blinking: bool,
        wide_eyes: bool,
        gaze_x: f32,
    ) {
        let outline = (22, 25, 34);
        let coat = (54, 61, 78);
        let coat_hi = (72, 81, 102);
        let cream = (246, 247, 250);
        let pink = (255, 145, 170);

        // Left & right ears (outer + fill + pink inner)
        self.triangle(
            (cx - 10.2, cy - 3.5),
            (cx - 9.0, cy - 14.5),
            (cx - 2.0, cy - 7.8),
            outline,
        );
        self.triangle(
            (cx + 2.0, cy - 7.8),
            (cx + 9.0, cy - 14.5),
            (cx + 10.2, cy - 3.5),
            outline,
        );
        self.triangle(
            (cx - 9.2, cy - 4.0),
            (cx - 8.4, cy - 13.0),
            (cx - 2.6, cy - 7.6),
            coat,
        );
        self.triangle(
            (cx + 2.6, cy - 7.6),
            (cx + 8.4, cy - 13.0),
            (cx + 9.2, cy - 4.0),
            coat,
        );
        self.triangle(
            (cx - 8.1, cy - 5.2),
            (cx - 7.8, cy - 11.1),
            (cx - 4.2, cy - 7.4),
            pink,
        );
        self.triangle(
            (cx + 4.2, cy - 7.4),
            (cx + 7.8, cy - 11.1),
            (cx + 8.1, cy - 5.2),
            pink,
        );

        // Round plush head
        self.ellipse(cx, cy, 11.5, 9.6, outline);
        self.ellipse(cx, cy, 10.5, 8.6, coat);
        self.ellipse(cx - 0.5, cy - 3.5, 7.6, 3.8, coat_hi);

        // Tuxedo muzzle & cheeks
        self.ellipse(cx + gaze_x * 0.5, cy + 3.4, 6.2, 4.1, cream);

        // Eyes
        let eye_lx = cx - 4.4 + gaze_x;
        let eye_rx = cx + 4.4 + gaze_x;
        let eye_y = cy - 0.8;
        if blinking {
            self.capsule(
                eye_lx - 1.8,
                eye_y + 0.5,
                eye_lx,
                eye_y - 0.5,
                0.75,
                outline,
            );
            self.capsule(
                eye_lx,
                eye_y - 0.5,
                eye_lx + 1.8,
                eye_y + 0.5,
                0.75,
                outline,
            );
            self.capsule(
                eye_rx - 1.8,
                eye_y + 0.5,
                eye_rx,
                eye_y - 0.5,
                0.75,
                outline,
            );
            self.capsule(
                eye_rx,
                eye_y - 0.5,
                eye_rx + 1.8,
                eye_y + 0.5,
                0.75,
                outline,
            );
        } else {
            let er = if wide_eyes { 2.5 } else { 2.2 };
            self.circle(eye_lx, eye_y, er + 0.5, outline);
            self.circle(eye_rx, eye_y, er + 0.5, outline);
            self.circle(eye_lx, eye_y, er, eye_color);
            self.circle(eye_rx, eye_y, er, eye_color);
            self.circle(eye_lx + gaze_x * 0.35, eye_y, er * 0.52, outline);
            self.circle(eye_rx + gaze_x * 0.35, eye_y, er * 0.52, outline);
            // Crisp specular highlight
            self.circle(eye_lx - 0.7, eye_y - 0.7, 0.7, (255, 255, 255));
            self.circle(eye_rx - 0.7, eye_y - 0.7, 0.7, (255, 255, 255));
        }

        // Cute pink nose & w smile
        let nx = cx + gaze_x * 0.6;
        let ny = cy + 2.0;
        self.triangle(
            (nx - 1.4, ny - 0.5),
            (nx + 1.4, ny - 0.5),
            (nx, ny + 1.0),
            pink,
        );
        self.capsule(nx, ny + 1.0, nx - 1.5, ny + 2.0, 0.5, outline);
        self.capsule(nx, ny + 1.0, nx + 1.5, ny + 2.0, 0.5, outline);

        // Delicate whiskers
        let w_col = (210, 218, 230);
        self.capsule(cx - 7.5, cy + 1.5, cx - 12.2, cy + 0.8, 0.38, w_col);
        self.capsule(cx - 7.5, cy + 3.0, cx - 12.0, cy + 3.6, 0.38, w_col);
        self.capsule(cx + 7.5, cy + 1.5, cx + 12.2, cy + 0.8, 0.38, w_col);
        self.capsule(cx + 7.5, cy + 3.0, cx + 12.0, cy + 3.6, 0.38, w_col);
    }

    fn draw_heart(&mut self, cx: f32, cy: f32, size: f32, rgb: (u8, u8, u8), alpha: f32) {
        let r = size * 0.36;
        self.circle_alpha(cx - r * 0.85, cy - r * 0.3, r, rgb, alpha);
        self.circle_alpha(cx + r * 0.85, cy - r * 0.3, r, rgb, alpha);
        self.ellipse_alpha(cx, cy + r * 0.55, r * 1.45, r * 1.05, rgb, alpha);
    }

    fn draw_z(&mut self, x: f32, y: f32, sz: f32, rgb: (u8, u8, u8), alpha: f32) {
        let px = self.to_px_x(x);
        let py = self.to_px_y(y);
        let sc = sz * self.s;
        let thick = (0.55 * self.s).max(0.8);
        // Rasterize mini 'Z' in pixel space using 3 capsules with alpha
        self.blend_segment(px, py, px + sc, py, thick, rgb, alpha);
        self.blend_segment(px + sc, py, px, py + sc, thick, rgb, alpha);
        self.blend_segment(px, py + sc, px + sc, py + sc, thick, rgb, alpha);
    }

    fn rect(&mut self, lx0: f32, ly0: f32, lx1: f32, ly1: f32, rgb: (u8, u8, u8)) {
        let ax = self.to_px_x(lx0);
        let bx = self.to_px_x(lx1);
        let x0 = ax.min(bx);
        let x1 = ax.max(bx);
        let y0 = self.to_px_y(ly0);
        let y1 = self.to_px_y(ly1);

        let min_x = x0.floor() as i32;
        let max_x = x1.ceil() as i32;
        let min_y = y0.floor() as i32;
        let max_y = y1.ceil() as i32;

        for y in min_y..=max_y {
            let cy = (y as f32 + 1.0).min(y1) - (y as f32).max(y0);
            if cy <= 0.0 {
                continue;
            }
            for x in min_x..=max_x {
                let cx = (x as f32 + 1.0).min(x1) - (x as f32).max(x0);
                if cx > 0.0 {
                    self.blend_px(x, y, rgb, (cx * cy).clamp(0.0, 1.0));
                }
            }
        }
    }

    fn draw_sweat_drop(&mut self, x: f32, y: f32, rgb: (u8, u8, u8), alpha: f32) {
        self.circle_alpha(x, y + 1.0, 1.5, rgb, alpha);
        self.triangle((x - 1.3, y + 0.6), (x + 1.3, y + 0.6), (x, y - 2.0), rgb);
    }

    fn draw_bang(&mut self, x: f32, y: f32, rgb: (u8, u8, u8), alpha: f32) {
        self.circle_alpha(x, y, 4.2, (22, 25, 34), alpha);
        self.circle_alpha(x, y, 3.3, rgb, alpha);
        self.capsule(x, y - 1.6, x, y + 0.3, 0.7, (22, 25, 34));
        self.circle(x, y + 1.8, 0.7, (22, 25, 34));
    }

    #[allow(clippy::too_many_arguments)]
    fn blend_segment(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        r: f32,
        rgb: (u8, u8, u8),
        alpha: f32,
    ) {
        let vx = x1 - x0;
        let vy = y1 - y0;
        let len_sq = vx * vx + vy * vy;
        let min_x = (x0.min(x1) - r - 1.5).floor() as i32;
        let max_x = (x0.max(x1) + r + 1.5).ceil() as i32;
        let min_y = (y0.min(y1) - r - 1.5).floor() as i32;
        let max_y = (y0.max(y1) + r + 1.5).ceil() as i32;
        for y in min_y..=max_y {
            let py = y as f32 + 0.5;
            for x in min_x..=max_x {
                let px = x as f32 + 0.5;
                let t = if len_sq > 1e-5 {
                    (((px - x0) * vx + (py - y0) * vy) / len_sq).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let cx = x0 + vx * t;
                let cy = y0 + vy * t;
                let dist = ((px - cx).powi(2) + (py - cy).powi(2)).sqrt() - r;
                if dist <= 0.75 {
                    let cov = (0.75 - dist).clamp(0.0, 1.0) * alpha;
                    self.blend_px(x, y, rgb, cov);
                }
            }
        }
    }
}

#[inline]
pub fn premultiply_bgra(r: u8, g: u8, b: u8, a: u8) -> u32 {
    let alpha = a as u32;
    let pr = ((r as u32) * alpha + 127) / 255;
    let pg = ((g as u32) * alpha + 127) / 255;
    let pb = ((b as u32) * alpha + 127) / 255;
    (alpha << 24) | (pr << 16) | (pg << 8) | pb
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn high_traffic_triggers_zoomies_and_load_triggers_alert() {
        let mut cat = CatCompanion::new();
        let high_net = MetricsSnapshot {
            down_bps: 1_200_000.0,
            cpu_pct: 12.0,
            ram_pct: 40.0,
            ..Default::default()
        };
        cat.tick(&high_net);
        assert_eq!(cat.activity, CatActivity::Zoomies);

        let high_cpu = MetricsSnapshot {
            down_bps: 1_200_000.0,
            cpu_pct: 92.0,
            ram_pct: 40.0,
            ..Default::default()
        };
        cat.tick(&high_cpu);
        assert_eq!(cat.activity, CatActivity::Alert);
    }

    #[test]
    fn quiet_system_eventually_sleeps_and_pet_wakes_cat() {
        let mut cat = CatCompanion::new();
        let quiet = MetricsSnapshot {
            down_bps: 100.0,
            up_bps: 50.0,
            cpu_pct: 4.0,
            ram_pct: 30.0,
            ..Default::default()
        };
        for _ in 0..200 {
            cat.tick(&quiet);
        }
        assert!(matches!(
            cat.activity,
            CatActivity::Sleep | CatActivity::BoxSleep
        ));

        cat.pet();
        assert_eq!(cat.activity, CatActivity::Petted);
    }

    #[test]
    fn toggle_box_and_extreme_cpu_panic() {
        let mut cat = CatCompanion::new();
        cat.toggle_box();
        assert!(cat.in_box);
        assert_eq!(cat.activity, CatActivity::BoxSit);

        // Petting inside the box keeps the cat in the box
        cat.pet();
        assert!(cat.in_box);
        assert_eq!(cat.activity, CatActivity::Petted);

        // 100% CPU exits the box and activates extreme_load Alert
        let full_cpu = MetricsSnapshot {
            cpu_pct: 100.0,
            ram_pct: 50.0,
            ..Default::default()
        };
        for _ in 0..20 {
            cat.tick(&full_cpu);
        }
        assert!(!cat.in_box);
        assert!(cat.extreme_load);
        assert_eq!(cat.activity, CatActivity::Alert);
    }

    #[test]
    fn walk_stays_within_bar_bounds_and_renders_smooth_transparent_padding() {
        let mut cat = CatCompanion::new();
        cat.activity = CatActivity::Walk;
        let m = MetricsSnapshot {
            cpu_pct: 25.0,
            ram_pct: 40.0,
            ..Default::default()
        };
        for _ in 0..250 {
            cat.tick(&m);
            assert!(cat.x_base >= 4.0);
            assert!(cat.x_base <= BASE_WIDTH as f32 - CAT_BASE_W - 4.0);
        }

        let w = BASE_WIDTH;
        let h = CAT_STRIP_BASE_H;
        let mut buf = vec![0u32; (w * h) as usize];
        cat.draw_to_bgra(&mut buf, w, h, 96, 255);
        // Top-left corner outside cat stays transparent
        assert_eq!(buf[0], 0);
        // Cat renders non-zero premultiplied pixels
        assert!(buf.iter().any(|&p| (p >> 24) > 0));
        // Every pixel maintains valid premultiplied invariant (channel <= alpha)
        for &px in &buf {
            let a = (px >> 24) & 0xFF;
            let r = (px >> 16) & 0xFF;
            let g = (px >> 8) & 0xFF;
            let b = px & 0xFF;
            assert!(r <= a && g <= a && b <= a);
        }
    }
}
