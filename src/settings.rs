use super::*;

pub const TABS: [(&str, &str); 9] = [
    ("\u{E713}", "Genel"),
    ("\u{E790}", "Görünüm"),
    ("\u{E7F4}", "Masaüstü"),
    ("\u{E950}", "Donanım"),
    ("\u{E7FC}", "Oyun"),
    ("\u{E767}", "Ses ve ekran"),
    ("\u{E945}", "Ek özellikler"),
    ("\u{ECA5}", "Widget’lar"),
    ("\u{E70F}", "Araçlar"),
];

pub fn sidebar(g: &Gfx, page: usize, h: f32, hover: Option<(usize, usize)>) {
    let p = pal();
    g.fill(rect(150., 16., 1., h - 32.), 0., p.text.alpha(0.12));
    g.text("Adalar Ayarları", &g.clock, rect(6., 6., 140., 44.), p.text);
    for (i, (icon, name)) in TABS.iter().enumerate() {
        let y = 56. + i as f32 * 40.;
        let active = i == page % TABS.len();
        if active || hover == Some((usize::MAX, i)) {
            g.fill(
                rect(8., y + 2., 138., 36.),
                10.,
                if active {
                    p.accent.alpha(0.17)
                } else {
                    p.text.alpha(0.08)
                },
            );
        }
        g.text(
            icon,
            &g.icons,
            rect(14., y, 30., 40.),
            if active { p.accent } else { p.faint },
        );
        g.text(name, &g.body, rect(49., y, 96., 40.), p.text);
    }
    g.text(
        concat!("Adalar  ·  ", env!("CARGO_PKG_VERSION")),
        &g.middle,
        rect(6., h - 45., 140., 32.),
        p.faint,
    );
    g.text(
        TABS[page % TABS.len()].1,
        &g.clock,
        rect(158., 6., 378., 44.),
        p.text,
    );
}

// Alt sayfalarda aynı sekmeyi seçili tut.
fn paged(rows: &mut Vec<Row>, items: Vec<Row>, page: usize) {
    let count = items.len().div_ceil(6).max(1);
    let tab = page % TABS.len();
    let n = (page / TABS.len()).min(count - 1);
    rows.extend(items.into_iter().skip(n * 6).take(6));
    if count > 1 {
        let go = |k| Act::Settings(tab + k * TABS.len());
        rows.push(Row::Split(vec![
            ("Önceki".into(), false, go((n + count - 1) % count)),
            (format!("{} / {}", n + 1, count), true, go(n)),
            ("Sonraki".into(), false, go((n + 1) % count)),
        ]));
    }
}

impl App {
    pub(super) fn settings_rows(&self, page: usize) -> Vec<Row> {
        use Row::{Caption, Switch};
        match page % TABS.len() {
            8=>desk::rows(),
            0 => vec![
                Caption("Başlangıç ve bildirimler".into()),
                Switch(
                    "Windows açıldığında başlat",
                    shell::autostart(),
                    Act::Autostart,
                ),
                Switch(
                    "Bildirimleri Adalar ile göster",
                    self.look.toasts,
                    Act::OwnToasts,
                ),
                Caption("Pencere davranışı".into()),
                Switch("Adaları sabit tut", !self.look.smart, Act::SmartHide),
                Switch(
                    "Pencerelerin üzerinde göster",
                    self.overlay_windows,
                    Act::OverlayWindows,
                ),
                Caption("Telefondan al · Kayıt klasörü".into()),
                item("\u{E8B7}",phone::folder_label(),Act::PhoneFolder),
                item("\u{E777}","İndirilenler klasörüne dön",Act::PhoneReset),
                Caption("Sistem".into()),
                item(
                    "\u{E713}",
                    "Windows ayarları",
                    Act::Launch("ms-settings:".into()),
                ),
                item(
                    "\u{E9D9}",
                    "Görev Yöneticisi",
                    Act::Launch("taskmgr.exe".into()),
                ),
            ],
            1 | 2 => {
                let mut style = Vec::new();
                let mut desktop = vec![Caption("Masaüstü dostu".into())];
                for row in self.rows_for(&Kind::Look) {
                    match row {
                        Row::Split(ref choices)
                            if matches!(choices.first(), Some((_, _, Act::Pet(_)))) =>
                        {
                            desktop.push(row)
                        }
                        Row::Item { act: Act::Snow, .. } => {
                            desktop.push(Switch("Masaüstünde kar", self.look.snow, Act::Snow))
                        }
                        Row::Item {
                            act: Act::LookReset,
                            ..
                        } => style.push(item("\u{E777}", "Görünümü sıfırla", Act::LookReset)),
                        _ => style.push(row),
                    }
                }
                style.push(Row::Split(pick(&["1’e kaydet","Tema 1","2’ye kaydet","Tema 2"],255,Act::Design)));
                desktop.push(Row::Split(pick(&["Minik","Normal","Büyük"],self.look.pet_size,Act::PetSize)));
                desktop.push(Row::Split(pick(&["Yavaş","Orta","Hızlı"],self.look.pet_speed,Act::PetSpeed)));
                desktop.push(Caption("Kar yağışı · Kare hızı".into()));
                desktop.push(Row::Split(pick(&winter::SPEEDS,winter::setting(),Act::SnowSpeed)));
                if (1..=8).contains(&self.look.pet) {
                    desktop.push(Row::PetPreview(self.look.pet,self.look.pet_size));
                }
                desktop.push(Caption(
                    "Kar ve dostun yalnızca masaüstünde görünür.".into(),
                ));
                if page == 1 {
                    style
                } else {
                    desktop
                }
            }
            3 => {
                let panel = &self.views.hardware;
                let mut rows = vec![Caption("Sol adada göster".into())];
                let labels = [
                    "GPU °C", "CPU %", "RAM %", "CPU °C", "RAM °C", "SSD °C", "Fan RPM",
                ];
                for start in [0, 4] {
                    rows.push(Row::Split(
                        (start..(start + 4).min(labels.len()))
                            .map(|i| (labels[i].into(), panel.selected == i, Act::Metric(i, false)))
                            .collect(),
                    ));
                }
                rows.push(Caption(
                    "Donanım panelinde göster · En az biri açık kalır".into(),
                ));
                for (i, label) in hardware::LABELS.iter().enumerate() {
                    rows.push(Switch(label, panel.visible(i), Act::Metric(i, true)));
                }
                rows
            }
            4 => {
                let mut rows = vec![
                    Switch("Otomatik oyun modu", self.game.enabled, Act::GameMode),
                    Caption("Oyun ön plandayken adaları gizler.".into()),
                    Caption("Uygulama kuralları · Otomatiğe dönmek için tıkla".into()),
                ];
                if self.game.rules.is_empty() {
                    rows.push(Caption(
                        "Kural eklemek için uygulama simgesine sağ tıkla.".into(),
                    ));
                }
                paged(
                    &mut rows,
                    self.game
                        .rules
                        .iter()
                        .map(|(key, on)| Row::Item {
                            glyph: "\u{E7FC}",
                            text: key.clone(),
                            note: if *on { "Oyun" } else { "Oyun değil" }.into(),
                            on: false,
                            act: Act::GameRule(key.clone()),
                        })
                        .collect(),
                    page,
                );
                rows
            }
            7 => {
                let mut rows=self.widgets.rows();
                rows.push(Row::Caption("Dock ve barlar · Görünüm".into()));
                rows.push(Row::Split(pick(&["Kompakt","Dengeli","Geniş"],255,Act::DockStyle)));
                rows
            },
            6 => {
                use extras::*;
                vec![
                    Caption("Sol ada".into()),
                    Switch("Alt müzik çubuğu", enabled(MUSIC_BAR), Act::Extra(MUSIC_BAR)),
                    Switch(
                        "Ağ hızı · indirme ve yükleme",
                        enabled(NET),
                        Act::Extra(NET),
                    ),
                    Switch("Mikrofon düğmesi", enabled(MIC), Act::Extra(MIC)),
                    item(
                        "\u{E720}",
                        match self.muted {
                            Some(true) => "Mikrofon kapalı · Aç",
                            Some(false) => "Mikrofon açık · Kapat",
                            None => "Mikrofon kullanılamıyor",
                        },
                        Act::Microphone,
                    ),
                    Caption("Bildirimler".into()),
                    Switch("Düşük pil uyarısı · %15", enabled(ALERT), Act::Extra(ALERT)),
                    Switch("Dynamic Island", enabled(DYNAMIC), Act::Extra(DYNAMIC)),
                    Caption("Şarkı ve cihaz bağlantılarını kısa süre gösterir.".into()),
                    Caption(hardware::usage_label()),
                    Switch("Performans modu", enabled(ECO), Act::Extra(ECO)),
                    Caption("Sensörleri ve peti yavaşlatır. Kar hızı ayrı ayarlanır.".into()),
                ]
            }
            _ => {
                let mut rows = vec![
                    Row::Volume,
                    item("\u{E9E9}", "Uygulama sesleri", Act::Mixer),
                    item(
                        "\u{E7F4}",
                        "Ekran girişleri ve hızlı kontroller",
                        Act::Controls,
                    ),
                    Caption("Ses çıkışı".into()),
                ];
                let items = self
                    .rows_for(&Kind::Control)
                    .into_iter()
                    .filter(|r| {
                        matches!(
                            r,
                            Row::Item {
                                act: Act::Output(_),
                                ..
                            }
                        )
                    })
                    .collect();
                paged(&mut rows, items, page);
                rows
            }
        }
    }
}

#[test]
fn navigation() {
    let mut list = List::new(544., vec![Row::Switch("Kar", true, Act::Snow)], 0.);
    list.settings = Some(0);
    assert_eq!(list.size(), (544., 440.));
    for n in 0..TABS.len() {
        let y = 70. + 40. * n as f32;
        assert!(list.down(30., y).is_none());
        assert!(matches!(list.click(30.,y),Some(Act::Settings(k)) if k==n));
    }
    assert!(matches!(list.click(450., 64.), Some(Act::Snow)));
    assert!(list.click(30., 425.).is_none());
}
