use super::*;
const WIDTH: f32 = 724.;
const HEIGHT: f32 = 68.;
#[derive(PartialEq)]
struct Data {
    time: String,
    app: String,
    mode: u8,
    metric: [i32; 3],
    network: u32,
    music: Option<Instant>,
    theme: (u8, u8),
    pos: (i32, i32, i32, i32),
}
mod live;
pub struct Rail {
    pub live: live::Live,
    pub panel: Panel,
    last: Option<Data>,
    scale: f32,
}
impl Drop for Rail {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.panel.hwnd);
        }
    }
}
impl Rail {
    pub fn new() -> Result<Self> {
        Ok(Self {
            panel: Panel::new(0.)?,
            live: Default::default(),
            last: None,
            scale: 1.,
        })
    }
    pub fn hide(&mut self) {
        if self.last.take().is_some() || self.live.visible {
            self.live.visible=false;
            self.panel.hide();
        }
    }
    pub fn show(
        &mut self,
        g: &mut Gfx,
        m: &shell::Monitor,
        look: &Look,
        mode: u8,
        time: &str,
        app: &str,
        music: Option<&Music>,
    ) {
        if mode==3 {
            self.last=None;
            self.live.visible=true;
            return;
        }
        self.live.visible=false;
        let a = m.area;
        self.scale = (m.scale * look.size).min((a.right - a.left - 20).max(1) as f32 / WIDTH);
        let w = (self.scale * WIDTH).ceil() as i32;
        let h = (self.scale * HEIGHT).ceil() as i32;
        let x = (a.right + a.left - w) / 2;
        let y = if mode == 2 {
            a.top + 8
        } else {
            a.bottom - h - ((look.height + MARGIN + 10.) * self.scale).ceil() as i32
        };
        let first = sensors::HEADSET.load(Relaxed);
        let data = Data {
            time: time.into(),
            app: app.into(),
            mode,
            metric: [hardware::latest(1), hardware::latest(2), {
                let n = if first >= 0 {
                    first
                } else {
                    sensors::KEYBOARD.load(Relaxed)
                };
                if n < 0 {
                    -1
                } else {
                    n & 255
                }
            }],
            network: extras::LINK.load(Relaxed),
            music: music.map(|m| m.since),
            theme: (look.theme, look.accent),
            pos: (x, y, w, h),
        };
        if self.last.as_ref() == Some(&data)
            && unsafe {
                IsWindowVisible(self.panel.hwnd).as_bool() && !IsIconic(self.panel.hwnd).as_bool()
            }
        {
            return;
        }
        self.panel.fit(w, h);
        let Some(s) = self.panel.surface.as_ref() else {
            return;
        };
        let old = g.scale;
        g.scale = self.scale;
        g.draw(s, |g| paint(g, &data, music));
        g.scale = old;
        g.push(self.panel.hwnd, s, POINT { x, y }, 1.);
        self.panel.put_on_top();
        self.last = Some(data);
    }
}
fn paint(g: &Gfx, data: &Data, music: Option<&Music>) {
    let p = pal();
    let Color(a, b, c, _) = p.panel;
    let outer = rect(1., 1., WIDTH - 2., HEIGHT - 2.);
    g.fill(outer, 21., Color(a, b, c, 0.96));
    g.outline(outer, 21., 1., p.text.alpha(0.22));
    for (x, w) in [(48., 152.), (206., 252.), (464., 64.), (534., 182.)] {
        let r = rect(x, 7., w, 54.);
        g.fill(r, 15., p.text.alpha(0.07));
        g.outline(r, 15., 1., p.text.alpha(0.08));
    }
    for i in 0..9 {
        g.fill(
            rect(16. + (i % 3) as f32 * 7., 14. + (i / 3) as f32 * 7., 4., 4.),
            2.,
            p.text,
        );
    }
    g.fill(rect(13., 36., 24., 24.), 12., p.text.alpha(0.12));
    g.text("+", &g.clock, rect(13., 34., 24., 25.), p.text);
    if data.mode == 1 {
        g.scaled_at(62., 18., 1.45, || pixel_time(g, &data.time, 43., 11.));
    } else {
        g.clip(rect(55., 9., 138., 50.), || {
            g.text(&data.app, &g.middle, rect(55., 12., 138., 20.), p.text)
        });
        let link = match data.network {
            71 => "Wi-Fi",
            6 => "LAN",
            _ => "Ağ",
        };
        g.text(
            &format!("{}   ·   {}", data.time, link),
            &g.middle,
            rect(51., 33., 146., 20.),
            p.accent,
        );
    }
    g.shift(206., 7.);
    if music.is_some() {
        paint_music(g, music, None, 54., 1)
    } else {
        g.text("\u{E8D6}", &g.icons, rect(9., 6., 42., 42.), p.accent);
        g.text(
            "Medya bekleniyor",
            &g.middle,
            rect(51., 6., 185., 42.),
            p.faint,
        );
    }
    g.shift(0., 0.);
    let batt = data.metric[2];
    g.ring(496., 34., 20., batt as f32 / 100., p.good);
    g.text(
        &if batt >= 0 {
            format!("{batt}")
        } else {
            "—".into()
        },
        &g.clock,
        rect(474., 21., 44., 25.),
        p.text,
    );
    for (j, t) in ["CPU", "RAM"].iter().enumerate() {
        let v = data.metric[j];
        let x = 547. + j as f32 * 86.;
        let ink = if j == 0 {
            Color(0.16, 0.68, 0.91, 1.)
        } else {
            Color(0.61, 0.49, 1., 1.)
        };
        g.text(t, &g.tiny, rect(x, 9., 70., 16.), ink);
        g.text(
            &if v >= 0 {
                format!("%{v}")
            } else {
                "—".into()
            },
            &g.value,
            rect(x, 23., 70., 22.),
            p.text,
        );
        for k in 0..10 {
            g.fill(
                rect(x + 7. * k as f32, 47., 5., 5.),
                1.,
                if v > k * 10 { ink } else { p.text.alpha(0.14) },
            );
        }
    }
}
impl App {
    pub(super) fn rail_click(&mut self, i: usize, x: i32, y: i32) {
        let s = &self.screens[i];
        if s.rail.live.visible {
            if s.rail.live.detail.is_some() && phone::progress().is_none(){
                return self.toggle(Kind::Calendar,i,None)
            }
            if self.music.is_some() && s.rail.live.media {
                match s.rail.live.command(x) {
                    Some(cmd)=>{let _=self.player.send(cmd);},
                    None=>self.show_player(),
                }
            }else{self.toggle(Kind::Quick,i,None);}
            return;
        }
        let scale = s.rail.scale;
        let x = x as f32 / scale;
        let y = y as f32 / scale;
        let mid = (s.m.area.left + s.m.area.right) / 2;
        match x {
            x if x < 48. && y >= 34. => self.act(Act::Widget(winter::Widget::Edit)),
            x if x < 48. => self.toggle(Kind::Quick, i, None),
            x if x < 206. => self.toggle(Kind::Calendar, i, Some(mid)),
            x if x < 458. => {
                if self.music.is_none() {
                    self.toggle(Kind::Quick, i, None);
                    return;
                }
                let cmd = match music_button(x - 206.) {
                    Some(0) => media::Ask::Previous,
                    Some(1) => media::Ask::Toggle,
                    Some(_) => media::Ask::Next,
                    None => return self.show_player(),
                };
                let _ = self.player.send(cmd);
            }
            x if x < 534. => self.toggle(Kind::Control, i, Some(mid)),
            _ => self.toggle(Kind::Hardware, i, Some(mid)),
        }
    }
}
