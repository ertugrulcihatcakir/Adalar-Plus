//! Ortadaki ada: Başlat, sabitlenmiş ve açık uygulamalar.
use crate::gfx::*;
use crate::theme::*;
use crate::motion::*;
use crate::shell::{self, AppWindow, Pin};
use crate::views::Act;
use std::time::Instant;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;
use windows::Win32::Graphics::DirectWrite::IDWriteTextLayout;
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, IsIconic};

const PAD: f32 = 9.0;
/// Başlat ile uygulamalar arasındaki boşluk; ortasında ince çizgi durur.
const SPLIT: f32 = 11.0;
/// Etiket ve büyüyen simgeler için gövdenin üstündeki boşluk.
pub const HEADROOM: f32 = 76.0;
/// Büyüyen simgenin adanın üstüne taşan kısmı.
pub const LABEL_ROOM: f32 = 22.0;

pub struct Item {
    pub key: String, // Başlat düğmesinde boş
    pub name: String,
    pub link: Option<String>, // sabitlenmişse kısayolu
    pub windows: Vec<HWND>,
    pub icon: Option<ID2D1Bitmap>,
    presence: Spring, // 0: yok, 1: tam yerinde
    active: Spring,
    open: Spring,
    calling: bool, // dikkat istiyor (yeni mesaj gibi)
    hop: Hop,
    launched: Option<Instant>,
    slide: Spring, // yer değiştirirken eski yerinden süzülmesi
}

pub struct Dock {
    items: Vec<Item>,
    mouse: Spring,
    hover: Spring,
    label: Spring,
    label_text: String,
    label_layout: Option<(IDWriteTextLayout, f32)>,
    label_x: f32,
    front: Option<HWND>,
    icon: f32,
    cell: f32,
    grow: f32,
    pressed: Option<f32>,
    dragged: Option<String>, // sürüklenen simgenin anahtarı
    drag_x: f32,
    lift: Spring,
    over: Option<usize>,
    at_x: f32, // farenin son yeri
    plate: Spring, // üstüne gelinen simgenin altındaki kutu; simgeden simgeye kayar
    push: Spring,  // basılınca hafif çöker
}

impl Dock {
    pub fn new(g: &Gfx, pins: Vec<Pin>) -> Dock {
        let mut items = vec![Item::new(String::new(), "Başlat".into(), None, None, 1.0)];
        for p in pins {
            let icon = pin_icon(g, &p);
            items.push(Item::new(p.key, p.name, Some(p.link), icon, 1.0));
        }
        Dock {
            items,
            mouse: Spring::new(0.0, 1400.0, 0.0),
            hover: Spring::new(0.0, 390.0, 0.045),
            label: Spring::new(0.0, 420.0, 0.0),
            label_text: String::new(),
            label_layout: None,
            label_x: 0.0,
            front: None,
            icon: 34.0,
            cell: 47.0,
            grow: 1.0,
            pressed: None,
            dragged: None,
            drag_x: 0.0,
            lift: Spring::new(0.0, 500.0, 0.2),
            over: None,
            at_x: 0.0,
            plate: Spring::new(0.0, 900.0, 0.12),
            push: Spring::new(0.0, 1500.0, 0.25),
        }
    }

    pub fn set_look(&mut self, look: &shell::Look) {
        self.icon = (look.height - 12.0).min(40.0);
        self.cell = self.icon + 12.0;
        self.grow = look.grow;
    }

    fn warp(&self, x: f32) -> f32 {
        warp(x, self.mouse.x, self.hover.x.clamp(0.,1.) * self.grow * 0.70)
    }

    // ---- Sürükleyerek sıralama ----

    pub fn down(&mut self, x: f32) {
        self.pressed = Some(x);
        self.push.to = 1.0;
    }

    /// Düğme basılıyken fare gezdi. Sürükleme sürüyorsa true.
    pub fn drag(&mut self, x: f32) -> bool {
        if self.dragged.is_none() {
            let Some(from) = self.pressed.filter(|p| (x - p).abs() > 7.0) else { return false };
            let Some(i) = self.at(from).filter(|i| *i > 0) else { return false }; // Başlat yerinde durur
            self.dragged = Some(self.items[i].key.clone());
            self.hover.to = 0.0;
            self.label.to = 0.0;
            self.lift.to = 1.0;
            self.push.to = 0.0;
        }
        self.drag_x = x;
        let Some(from) = self.items.iter().position(|i| Some(&i.key) == self.dragged.as_ref()) else { return true };
        let half = self.total() / 2.0;
        let to = (((x + half - self.split()) / self.cell) as usize).clamp(1, self.items.len() - 1);
        if to != from {
            let item = self.items.remove(from);
            self.items.insert(to, item);
            // Aradakiler bir göz kaydı; eski yerlerinden süzülsünler.
            let (range, by) = if to > from { (from..to, self.cell) } else { (to + 1..from + 1, -self.cell) };
            self.items[range].iter_mut().for_each(|i| i.slide.nudge(by));
        }
        true
    }

    /// Düğme bırakıldı. Sürükleme bittiyse true.
    pub fn drop(&mut self) -> bool {
        self.pressed = None;
        self.push.to = 0.0;
        let Some(key) = self.dragged.take() else { return false };
        let center = self.center_of(&key);
        if let Some(i) = self.items.iter_mut().find(|i| i.key == key) {
            i.slide.nudge(self.drag_x - center);
        }
        self.lift.to = 0.0;
        true
    }

    /// Yönetici onayı bekleyen pencere var mı?
    pub fn asking(&self) -> bool {
        self.items.iter().any(|i| i.key == shell::CONSENT && !i.windows.is_empty())
    }

    pub fn keys(&self) -> Vec<String> {
        self.items.iter().skip(1).map(|i| i.key.clone()).collect()
    }

    /// Diğer ekranın dock'undaki sırayı uygular.
    pub fn reorder(&mut self, keys: &[String]) {
        let before: Vec<(String, f32)> = self.items.iter().map(|i| (i.key.clone(), self.center_of(&i.key))).collect();
        self.items[1..].sort_by_key(|i| keys.iter().position(|k| *k == i.key).unwrap_or(usize::MAX));
        for (key, old) in before {
            let now = self.center_of(&key);
            if let Some(i) = self.items.iter_mut().find(|i| i.key == key) {
                i.slide.nudge(old - now);
            }
        }
    }

    /// Simgeleri açık pencerelerle eşitler. Bir şey değiştiyse true.
    pub fn sync(&mut self, g: &Gfx, open: &[AppWindow]) -> bool {
        let mut changed = false;
        for item in self.items.iter_mut().skip(1) {
            let now: Vec<HWND> = open.iter().filter(|w| w.key == item.key).map(|w| w.hwnd).collect();
            if now.len() != item.windows.len() {
                changed = true;
            }
            if !now.is_empty() || item.launched.is_some_and(|t| t.elapsed().as_secs() > 8) {
                item.launched = None;
                item.hop.again = false;
            }
            item.windows = now;
            item.open.to = item.windows.len().min(3) as f32;
            item.presence.to = if item.windows.is_empty() && item.link.is_none() { 0.0 } else { 1.0 };
        }
        for w in open {
            if !self.items.iter().any(|i| i.key == w.key) {
                let icon = load_icon(g, &w.key);
                let asks = w.key == shell::CONSENT;
                let name = if asks { "İzin isteniyor".into() } else { shell::title(w.hwnd) };
                let mut item = Item::new(w.key.clone(), name, None, icon, 0.0);
                if asks {
                    item.calling = true;
                    item.hop.start();
                }
                item.windows = open.iter().filter(|o| o.key == w.key).map(|o| o.hwnd).collect();
                item.open.to = item.windows.len().min(3) as f32;
                item.presence.to = 1.0;
                self.items.push(item);
                changed = true;
            }
        }
        self.focus() || changed
    }

    /// Öndeki pencerenin uygulamasını işaretler.
    pub fn active_name(&self)->&str{
        self.items.iter().find(|i|i.active.to>0.).map_or("Masaüstü",|i|i.name.as_str())
    }
    pub fn focus(&mut self) -> bool {
        let front = unsafe { GetForegroundWindow() };
        let mut changed = false;
        for i in &mut self.items {
            let to = i.windows.contains(&front) as i32 as f32;
            changed |= i.active.to != to;
            i.active.to = to;
            changed |= i.calling && to > 0.0;
            i.calling &= to == 0.0;
        }
        self.front = Some(front);
        changed
    }

    fn total(&self) -> f32 {
        self.items.iter().map(|i| i.presence.x.max(0.0) * self.cell).sum::<f32>() + self.split()
    }

    fn split(&self) -> f32 {
        if self.items.len() > 1 { SPLIT } else { 0.0 }
    }

    /// Büyümeler ve etiket dahil gereken en geniş alan.
    pub fn room(&self) -> f32 {
        self.items.len() as f32 * self.cell + SPLIT + 2.0 * (PAD + warp_room() * 1.3 + 130.0)
    }

    pub fn body(&self) -> (f32, f32) {
        let half = self.total() / 2.0 + PAD;
        (self.warp(-half), self.warp(half))
    }

    /// Sabitlenenler değişti.
    pub fn set_pins(&mut self, g: &Gfx, pins: &[Pin]) {
        for i in self.items.iter_mut().skip(1) {
            i.link = pins.iter().find(|p| p.key == i.key).map(|p| p.link.clone());
        }
        for p in pins {
            if !self.items.iter().any(|i| i.key == p.key) {
                let at = self.items.iter().rposition(|i| i.link.is_some()).map_or(1, |n| n + 1);
                let mut item = Item::new(p.key.clone(), p.name.clone(), Some(p.link.clone()), pin_icon(g, p), 0.0);
                item.presence.to = 1.0;
                self.items.insert(at, item);
            }
        }
    }

    /// Penceresi yanıp sönen uygulama: zıplar, noktası turuncu olur.
    pub fn call(&mut self, w: HWND) {
        if let Some(i) = self.items.iter_mut().find(|i| i.windows.contains(&w) && i.active.to == 0.0) {
            if !i.calling {
                i.hop.start();
            }
            i.calling = true;
        }
    }

    pub fn item(&self, x: f32) -> Option<&Item> {
        self.at(x).map(|i| &self.items[i])
    }

    pub fn by_key(&self, key: &str) -> Option<&Item> {
        self.items.iter().find(|i| i.key == key)
    }

    /// Simgenin adanın ortasına göre şu anki yeri.
    pub fn center_of(&self, key: &str) -> f32 {
        self.items.iter().position(|i| i.key == key).map_or(0.0, |i| self.center(i))
    }

    pub fn preview_center(&self, key: &str) -> f32 {
        let x = self.center_of(key);
        let half = self.cell / 2.0;
        (self.warp(x - half) + self.warp(x + half)) / 2.0
    }

    fn center(&self, n: usize) -> f32 {
        let wide = |i: &Item| i.presence.x.max(0.0) * self.cell;
        let split = if n > 0 { self.split() } else { 0.0 };
        self.items[..n].iter().map(wide).sum::<f32>() + split + wide(&self.items[n]) / 2.0 - self.total() / 2.0
    }

    /// Adanın durgun haldeki yarı genişliği.
    pub fn half(&self) -> f32 {
        self.total() / 2.0 + PAD
    }

    fn at(&self, x: f32) -> Option<usize> {
        let half = self.total() / 2.0;
        let (from, to) = self.body(); // büyümüş haliyle
        if x < from || x > to {
            return None;
        }
        let x = x.clamp(-half, half - 0.1); // kenar dolgusu en yakın simgeye sayılır
        let mut left = -half;
        self.items.iter().enumerate().position(|(n, i)| {
            // Aradaki boşluğun yarısı Başlat'ın, yarısı ilk uygulamanın
            left += i.presence.x.max(0.0) * self.cell + if n < 2 { self.split() / 2.0 } else { 0.0 };
            x < left
        })
    }

    /// `x`: adanın ortasına göre. Büyütme farenin altını sabit tuttuğu için ters çevirmek gerekmez.
    /// Büyüme simgenin ortasına yapışır; fare boşlukta kaymaz, simgeden simgeye oturur.
    pub fn moved(&mut self, g: &Gfx, x: f32) {
        self.at_x = x;
        self.aim();
        if self.hover.x < 0.02 {
            self.mouse.jump(self.mouse.to);
            self.plate.jump(self.plate.to);
        }
        self.hover.to = 1.0;
        self.label.to = 0.0;
        if let Some(i) = self.at(x) {
            let item = &self.items[i];
            let text = item.name.clone();
            if text != self.label_text {
                self.label_layout = g.layout(&text, &g.label, 26.0);
                self.label_text = text;
            }
            // Açık uygulamada ad yerine pencere kartı çıkar.
            self.label.to = item.windows.is_empty() as i32 as f32;
        }
    }

    fn aim(&mut self) {
        self.over = self.at(self.at_x);
        let Some(center) = self.over.map(|i| self.center(i)) else { return };
        self.mouse.to = center + (self.at_x - center) * 0.22;
        self.plate.to = center;
    }

    pub fn left(&mut self) {
        self.push.to = 0.0;
        self.hover.to = 0.0;
        self.label.to = 0.0;
    }

    pub fn click(&mut self, x: f32) -> Option<Act> {
        let n = self.at(x)?;
        let front = self.front;
        let item = &mut self.items[n];
        item.hop.start();
        if n == 0 {
            return Some(Act::Start);
        }
        // Küçültülen pencere, yerine geçen olmazsa hâlâ "öndeki" sayılır; ona tıklamak açmak demektir.
        let in_front = item.windows.iter().any(|w| Some(*w) == front && !unsafe { IsIconic(*w) }.as_bool());
        if item.key.ends_with(crate::shell::EXPLORER) {
            return Some(Act::Places);
        }
        match (item.windows.as_slice(), in_front) {
            ([], _) if item.link.as_deref() == Some(crate::files::LINK) => return Some(Act::Files),
            ([], _) => {
                if let Some(link) = &item.link {
                    shell::launch(link);
                    item.launched = Some(Instant::now());
                    item.hop.again = true;
                }
            }
            ([only], true) => shell::minimize(*only),
            ([.., last], true) => shell::activate(*last), // en arkadakine geç: tıkladıkça sırayla döner
            ([first, ..], false) => shell::activate(*first),
        }
        None
    }

    pub fn step(&mut self, dt: f32) -> bool {
        self.mouse.step(dt);
        self.hover.step(dt);
        self.label.step(dt);
        self.lift.step(dt);
        self.plate.step(dt);
        self.push.step(dt);
        let mut moving = self.lift.moving() || self.plate.moving() || self.push.moving() || self.mouse.moving() || self.hover.moving() || self.label.moving();
        for i in &mut self.items {
            i.presence.step(dt);
            i.active.step(dt);
            i.open.step(dt);
            i.hop.step(dt);
            i.slide.step(dt);
            moving |= i.slide.moving();
            moving |= i.presence.moving() || i.active.moving() || i.open.moving() || i.hop.moving();
        }
        self.items.retain(|i| i.presence.to > 0.0 || i.presence.x > 0.01);
        if self.hover.to > 0.0 {
            self.aim(); // simge eklenip çıkınca kutu yerinde kalsın
        }
        moving
    }

    pub fn expansion(&self) -> f32 {
        (self.icon * self.grow * EXTRA * 0.70).min(18.)
    }

    /// Orijin: gövdenin orta-altı.
    pub fn paint(&mut self, g: &Gfx, height: f32) {
        let pad = (height - self.icon) / 2.0;
        let height = height + self.expansion() * self.hover.x.clamp(0.,1.);
        let (a, b) = self.body();
        g.island(rect(a, -height, b - a, height), 0.0);
        // Gözle görülmez ama tıklanır: fare ekranın en altındayken de simgeye basılsın.
        g.fill(rect(a, 0.0, b - a, 8.0), 0.0, pal().text.alpha(0.012));

        if self.items.len() > 1 {
            let x = self.warp(-self.total() / 2.0 + self.cell + SPLIT / 2.0);
            let tall = height * 0.5;
            g.fill(rect(x - 0.75, -(height + tall) / 2.0, 1.5, tall), 0.75, pal().text.alpha(0.22));
        }

        let h = self.hover.x;
        let hovered = self.over.filter(|i| *i < self.items.len());
        let on = h.clamp(0.0, 1.0);
        if on > 0.01 {
            // Yay uçlarda hedefi aşsa da vurgu gövdenin içinde kalır.
            let half = self.cell / 2.0;
            let x0 = self.warp(self.plate.x - half);
            let x1 = self.warp(self.plate.x + half);
            let width = (x1 - x0 - 5.0).min(b - a - 8.0).max(1.0);
            let left = ((x0 + x1 - width) / 2.0).clamp(a + 4.0, (b - width - 4.0).max(a + 4.0));
            let r = rect(left, -height + 3.0, width, height - 6.0);
            let radius = (island_radius(height) - 3.0).max(0.0).min(width / 2.0);
            let liquid=pal().style==LIQUID;
            g.fill(r, radius, pal().raised.alpha(if liquid{0.40*on}else{0.96*on}));
            if liquid {
                let t=((self.mouse.x-self.plate.x)/self.cell).clamp(-0.5,0.5);
                g.glass.glint(g,r,radius,t,on);
            }
            let press = self.push.x.clamp(0., 1.);
            g.fill(r, radius, pal().accent.alpha(on * (0.10 + 0.18 * press)));
            g.outline(r, radius, 1.0, pal().edge.alpha(on));
        }
        let mut left = -self.total() / 2.0;
        let mut label_x = self.label_x;
        let (mut weight, mut focus, mut peak) = (0.0f32, 0.0f32, 0.0f32);
        let mut order: Vec<(usize, f32)> = vec![];
        for (n, item) in self.items.iter().enumerate() {
            order.push((n, left));
            left += item.presence.x.max(0.0) * self.cell + if n == 0 { self.split() } else { 0.0 };
        }
        let held = |n: usize| self.dragged.is_some() && Some(&self.items[n].key) == self.dragged.as_ref();
        order.sort_by_key(|(n, _)| held(*n)); // sürüklenen en üstte
        for (n, left) in order {
            let item = &self.items[n];
            let p = item.presence.x.max(0.0);
            let (x0, x1) = (self.warp(left), self.warp(left + p * self.cell));
            let mut center = (x0 + x1) / 2.0 + item.slide.x;
            let mut up = 0.0;
            if held(n) {
                center = self.drag_x;
                up = self.lift.x;
            }
            if hovered == Some(n) {
                label_x = center;
            }
            let size = self.icon * (x1 - x0) / self.cell * (1.0 + 0.12 * up) * if hovered == Some(n) { 1.0 - 0.10 * self.push.x } else { 1.0 };
            let size = if held(n) { size } else { size.min(height - 10.0) };
            let distance = (center - self.warp(self.plate.x)).abs() / (1.65 * self.cell);
            let wave = (1.0 - distance * distance).max(0.).powi(2) * on * self.grow.clamp(0.,1.);
            let rise = (2.4 * wave * (1.0 - self.push.x)).clamp(0., ((height-size)*0.5-3.).max(0.));
            let bottom = -pad - 1.0 - item.hop.y - 6.0 * up - rise;
            let r = rect(center - size / 2.0, bottom - size, size, size);
            match &item.icon {
                _ if n == 0 => start_logo(g, center, bottom - size / 2.0, size),
                Some(icon) => g.image(icon, r, p.min(1.0)),
                None => g.fill(r, size * 0.25, pal().text.alpha(0.25 * p.min(1.0))),
            }
            if item.open.x > 0.02 {
                let w = item.active.x.clamp(0.,1.) * p.min(1.) * item.open.x.min(1.);
                weight += w;
                focus += center * w;
                peak = peak.max(w);
                self.dots(g, item, center, p.min(1.0), -pad / 2.0 - 2.2);
            }
        }

        // Odağı değişen iki uygulama arasında tek çizgi kayar.
        if weight > 0.01 {
            let w = 5. + 11. * weight.min(1.) + 15. * (weight - peak).min(0.5);
            let x = (focus / weight).clamp(a + w/2. + 5., (b - w/2. - 5.).max(a + w/2. + 5.));
            let y = -pad/2. - 2.2;
            g.fill(rect(x-w/2.-2.,y-1.5,w+4.,6.5),3.25,pal().accent.alpha(0.16*weight.min(1.)));
            g.fill(rect(x-w/2.,y,w,3.5),1.75,pal().accent.alpha(weight.min(1.)));
        }
        self.label_x = label_x;
        if self.label.x > 0.01 {
            if let Some((layout, w)) = &self.label_layout {
                let a = self.label.x.clamp(0.0, 1.0);
                let y = -height - 26.0 - 6.0 - 21.0 * h.clamp(0.0, 1.0) + (1.0 - a) * 6.0;
                let r = rect(self.label_x - w / 2.0 - 11.0, y - 4.0, w + 22.0, 26.0);
                g.fill(r, 13.0, pal().raised.alpha(0.98 * a));
                g.draw_layout(layout, self.label_x - w / 2.0, y - 4.0, pal().text.alpha(a));
            }
        }
    }

    /// Açık uygulamada nokta (en çok 3), öndekinde uzun çizgi; ikisi arasında yumuşak geçiş.
    fn dots(&self, g: &Gfx, item: &Item, center: f32, alpha: f32, y: f32) {
        let active = item.active.x.clamp(0.0, 1.0);
        let color = if item.calling { pal().warn } else { pal().text.mix(pal().accent, active) };
        let color = color.alpha(alpha * if item.calling { 1.0 } else { 0.45 + 0.5 * active } * item.open.x.clamp(0.0, 1.0));
        let count = item.open.x.max(1.0);
        let spread = (count - 1.0) * 7.0 * (1.0 - active);
        let width = 4.0;
        let color = color.alpha(1.0-active);
        for i in 0..count.ceil() as i32 {
            let t = if count > 1.0 { i as f32 / (count - 1.0) - 0.5 } else { 0.0 };
            g.fill(rect(center + t.min(0.5) * spread - width / 2.0, y, width, 3.5), 2.0, color);
            if active > 0.99 {
                break;
            }
        }
    }
}

impl Item {
    fn new(key: String, name: String, link: Option<String>, icon: Option<ID2D1Bitmap>, presence: f32) -> Item {
        Item {
            key,
            name,
            link,
            windows: vec![],
            icon,
            presence: Spring::new(presence, 260.0, 0.35),
            active: Spring::new(0.0, 380.0, 0.2),
            open: Spring::new(0.0, 300.0, 0.0),
            hop: Hop::default(),
            launched: None,
            slide: Spring::new(0.0, 420.0, 0.15),
            calling: false,
        }
    }
}

/// Pencere yardımcı programınsa simge asıl programdan alınır.
fn pin_icon(g: &Gfx, p: &Pin) -> Option<ID2D1Bitmap> {
    let main = p.link.ends_with(".exe") && p.link != p.key;
    main.then(|| load_icon(g, &p.link)).flatten().or_else(|| load_icon(g, &p.key))
}

fn load_icon(g: &Gfx, key: &str) -> Option<ID2D1Bitmap> {
    let (pixels, w, h) = shell::icon(key, (64.0 * g.scale) as i32)?;
    g.bitmap(&pixels, w, h)
}

pub(crate) fn start_logo(g: &Gfx, x: f32, y: f32, size: f32) {
    if pal().style==HOLIDAY {
        return sprite(g,x,y,size/13.,&[".....+.....","....+++....",".....g.....","....ggG....","...g*ggG...","....Ggg....","..gggg+GG..","...+ggGG...","..gGgg*GG..",".Ggg+ggggG.","....ooo...."]);
    }
    if pal().style==ARCADE {
        return sprite(g,x,y,size/12.,&["..+.....+..","...+...+...","..+++++++..",".+++++++++.","++..+++..++","+++++++++++","+.+.....+.+","...**.**..."]);
    }
    let (s, gap) = (size * 0.29, size * 0.045);
    for (dx, dy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        let (cx, cy) = (x + dx * (s / 2.0 + gap), y + dy * (s / 2.0 + gap));
        g.fill(rect(cx - s / 2.0, cy - s / 2.0, s, s), size * 0.07, pal().text);
    }
}
