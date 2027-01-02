use super::*;
const W: f32 = 394.;
const H: f32 = 76.;
pub struct Live {
    pub visible: bool,
    pub media: bool,
    scale: f32,
    open: Spring,
    notice: Option<(String, Instant, Option<f32>)>,
    pub detail: Option<[String;3]>,
    last: Option<(
        i32,
        i32,
        i32,
        u8,
        u8,
        String,
        Option<Instant>,
        Option<u8>,
        bool,
    )>,
}
impl Default for Live {
    fn default() -> Self {
        Self {
            visible: false,
            media: false,
            scale: 1.,
            open: Spring::new(0., 460., 0.04),
            notice: None,
            detail: None,
            last: None,
        }
    }
}
fn bounds(t: f32) -> (f32, f32) {
    let t = t.clamp(0., 1.);
    (146. + 244. * t, 34. + 38. * t)
}
impl Live {
    pub fn notify(&mut self, text: String, ms: u64, value: Option<f32>) {
        self.detail=None;
        self.notice = Some((text, Instant::now() + Duration::from_millis(ms), value));
        self.last = None;
    }
    pub fn notification(&mut self,app:&str,title:&str,body:&str){
        let line=|s:&str|s.split_whitespace().collect::<Vec<_>>().join(" ");
        self.notify(String::new(),6500,None);
        self.detail=Some([line(app),line(title),line(body)]);
    }
    pub fn command(&self, x: i32) -> Option<media::Ask> {
        if self.open.x < 0.9 {
            return None;
        }
        match x as f32 / self.scale {
            274.0..306.0 => Some(media::Ask::Previous),
            306.0..346.0 => Some(media::Ask::Toggle),
            346.0..386.0 => Some(media::Ask::Next),
            _ => None,
        }
    }
    pub fn frame(
        &mut self,
        panel: &mut Panel,
        g: &mut Gfx,
        m: &shell::Monitor,
        look: &Look,
        time: &str,
        music: Option<&Music>,
        dt: f32,
    ) -> bool {
        if !self.visible {
            return false;
        }
        let a = m.area;
        let scale = (m.scale * look.size).min((a.right - a.left - 12).max(1) as f32 / W);
        let w = (W * scale).ceil() as i32;
        let h = (H * scale).ceil() as i32;
        let x = (a.left + a.right - w) / 2;
        let y = a.top + 6;
        let pt = cursor();
        let dx = (pt.x - x) as f32 / scale - W / 2.;
        let dy = (pt.y - y) as f32 / scale;
        let (bw, bh) = bounds(self.open.x);
        let hover = dx.abs() < bw / 2. && (2.0..bh + 2.).contains(&dy);
        if self.notice.as_ref().is_some_and(|n| Instant::now() >= n.1) {
            self.notice = None;
            self.detail=None;
            self.last = None;
        }
        let progress = phone::progress();
        self.media = music.is_some()
            && self.notice.as_ref().is_none_or(|n| n.0.starts_with('♫'))
            && progress.is_none();
        self.open.to = if hover || self.notice.is_some() || progress.is_some() {
            1.
        } else {
            0.
        };
        let moving = self.open.moving();
        self.open.step(dt);
        let playing = music.is_some_and(|m| m.playing);
        let cache = (
            x,
            y,
            w,
            look.theme,
            look.accent,
            time.to_owned(),
            music.map(|m| m.since),
            progress,
            playing,
        );
        if !moving
            && self.last.as_ref() == Some(&cache)
            && unsafe { IsWindowVisible(panel.hwnd).as_bool() }
        {
            return false;
        }
        self.last = Some(cache);
        self.scale = scale;
        panel.fit(w, h);
        let Some(surface) = panel.surface.as_ref() else {
            return false;
        };
        let old = g.scale;
        g.scale = scale;
        g.glass.locate(x, y, &a);
        let (bw, bh) = bounds(self.open.x);
        let left = (W - bw) / 2.;
        let p = pal();
        g.draw(surface, |g| {
            g.island(rect(left, 2., bw, bh), if hover { 0.8 } else { 0. });
            if p.style == theme::LIQUID {
                g.glass.glint(
                    g,
                    rect(left + 1., 3., bw - 2., bh - 2.),
                    (theme::island_radius(bh) - 1.).max(0.),
                    self.open.x - 0.5,
                    0.85,
                );
            }
            let compact = self.open.x < 0.72;
            let sz = 24. + 20. * self.open.x.clamp(0., 1.);
            let cy = 2. + bh / 2.;
            let icon = rect(left + 8., cy - sz / 2., sz, sz);
            let track = music.filter(|_| {
                progress.is_none() && self.notice.as_ref().is_none_or(|n| n.0.starts_with('♫'))
            });
            if let Some(art) = track.and_then(|m| m.art.as_ref()) {
                g.image_round(art, icon, sz * 0.27);
            } else {
                g.fill(icon, sz / 2., p.accent.alpha(0.19));
                g.text(
                    if progress.is_some() {
                        "\u{E896}"
                    } else if self.notice.as_ref().is_some_and(|n| n.2.is_some()) {
                        "\u{E995}"
                    } else {
                        "\u{E823}"
                    },
                    &g.icons,
                    icon,
                    p.accent,
                );
            }
            if compact {
                g.text(
                    time,
                    &g.clock,
                    rect(W / 2. - 40., cy - 13., 80., 26.),
                    p.text,
                );
                for (j, height) in [6., 14., 10., 17., 7.].into_iter().enumerate() {
                    let h = if playing { height } else { 4. };
                    g.fill(
                        rect(W - left - 38. + j as f32 * 5., cy - h / 2., 3., h),
                        1.5,
                        if playing { p.accent } else { p.faint },
                    );
                }
                return;
            }
            g.clip(rect(left + 56., 4., bw - 66., bh - 4.), || {
                let start = left + 62.;
                if let Some(lines)=self.detail.as_ref().filter(|_|progress.is_none()){
                    let width=bw-80.;
                    for (i,line) in lines.iter().enumerate(){
                        let r=rect(start,cy-28.+i as f32*18.,width,19.);
                        g.clip(r,||g.text(line,if i==1{&g.middle}else{&g.tiny},r,match i{0=>p.accent,1=>p.text,_=>p.faint}));
                    }
                }else if let Some(t) = track {
                    let width = (bw - 190.).max(60.);
                    g.clip(rect(start, 6., width, bh - 6.), || {
                        g.text(
                            &t.title,
                            &g.middle,
                            rect(start, cy - 21., width, 22.),
                            p.text,
                        );
                        g.text(
                            &t.artist,
                            &g.tiny,
                            rect(start, cy + 1., width, 19.),
                            p.faint,
                        );
                    });
                    for (i, symbol) in [
                        "\u{E892}",
                        if t.playing { "\u{E769}" } else { "\u{E768}" },
                        "\u{E893}",
                    ]
                    .iter()
                    .enumerate()
                    {
                        let r = rect(W - left - 114. + i as f32 * 37., cy - 16., 32., 32.);
                        if i == 1 {
                            g.fill(r, 16., p.accent.alpha(0.22));
                        }
                        g.text(symbol, &g.icons, r, p.text);
                    }
                } else {
                    let (text, level) = if let Some(v) = progress {
                        (format!("Telefon aktarımı   %{v}"), Some(v as f32 / 100.))
                    } else if let Some((s, _, v)) = &self.notice {
                        (s.clone(), *v)
                    } else {
                        (format!("{}   ·   Hızlı panel", time), None)
                    };
                    let width = bw - 84.;
                    g.text(
                        &text,
                        &g.middle,
                        rect(
                            start,
                            cy - if level.is_some() { 21. } else { 13. },
                            width,
                            26.,
                        ),
                        p.text,
                    );
                    if let Some(v) = level {
                        g.fill(rect(start, cy + 11., width, 4.), 2., p.faint.alpha(0.23));
                        if v > 0. {
                            g.fill(rect(start, cy + 11., width * v.min(1.), 4.), 2., p.accent);
                        }
                    }
                }
            });
        });
        g.scale = old;
        g.push(panel.hwnd, surface, POINT { x, y }, 1.);
        panel.put_on_top();
        moving
    }
}
#[test]
fn live_bounds() {
    assert_eq!(bounds(-0.2), (146., 34.));
    assert_eq!(bounds(1.2), (390., 72.));
    let mut live = Live::default();
    live.notification("Test","Başlık","İki\nsatır");
    assert_eq!(live.detail.as_ref().unwrap()[2],"İki satır");
    live.notify("Ses".into(),200,None);
    assert!(live.detail.is_none());
    assert!(live.command(320).is_none());
    live.open.jump(1.);
    assert!(matches!(live.command(326), Some(media::Ask::Toggle)));
}
