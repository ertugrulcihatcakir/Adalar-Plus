//! Çizim: yazılımsal Direct2D ile bellekteki resme çizer, saydam pencereye basar.
use std::f32::consts::PI;
use crate::theme::{island_radius, pal, round};
use std::cell::Cell;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows_numerics::{Matrix3x2, Vector2};

#[derive(Clone, Copy)]
pub struct Color(pub f32, pub f32, pub f32, pub f32);

impl Color {
    pub fn alpha(self, a: f32) -> Color {
        Color(self.0, self.1, self.2, self.3 * a)
    }
    pub fn mix(self, o: Color, t: f32) -> Color {
        let f = |a: f32, b: f32| a + (b - a) * t.clamp(0.0, 1.0);
        Color(f(self.0, o.0), f(self.1, o.1), f(self.2, o.2), f(self.3, o.3))
    }
}

pub fn rect(x: f32, y: f32, w: f32, h: f32) -> D2D_RECT_F {
    D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h }
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

/// Pencerenin bellekteki resmi.
pub struct Surface {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
    pub w: i32,
    pub h: i32,
}

impl Surface {
    pub fn new(w: i32, h: i32) -> Result<Surface> {
        unsafe {
            let dc = CreateCompatibleDC(None);
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
            let old = SelectObject(dc, bitmap.into());
            Ok(Surface { dc, bitmap, old, bits: bits as *mut u8, w, h })
        }
    }

    /// Ekranın o anki resmi.
    pub fn of_screen(from: POINT, w: i32, h: i32) -> Option<Surface> {
        let s = Surface::new(w, h).ok()?;
        unsafe {
            let screen = GetDC(None);
            let ok = BitBlt(s.dc, 0, 0, w, h, Some(screen), from.x, from.y, SRCCOPY);
            ReleaseDC(None, screen);
            ok.ok()?;
            let _ = GdiFlush();
            // Saydamlık boş gelir; pencere görünsün diye doldur
            std::slice::from_raw_parts_mut(s.bits, (w * h * 4) as usize).chunks_exact_mut(4).for_each(|p| p[3] = 255);
        }
        Some(s)
    }

    /// Kırmızı, yeşil, mavi; dışarıdaysa yok.
    pub fn pixel(&self, x: i32, y: i32) -> Option<[u8; 3]> {
        if x < 0 || y < 0 || x >= self.w || y >= self.h {
            return None;
        }
        let p = unsafe { std::slice::from_raw_parts(self.bits.add(((y * self.w + x) * 4) as usize), 3) };
        Some([p[2], p[1], p[0]])
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

pub struct Gfx {
    factory: ID2D1Factory,
    rt: ID2D1DCRenderTarget,
    write: IDWriteFactory,
    brush: ID2D1SolidColorBrush,
    round: ID2D1StrokeStyle,
    pub icons: IDWriteTextFormat,
    pub bolt: IDWriteTextFormat,
    pub value: IDWriteTextFormat,
    pub clock: IDWriteTextFormat,
    pub small: IDWriteTextFormat,
    pub label: IDWriteTextFormat,
    pub body: IDWriteTextFormat,
    pub note: IDWriteTextFormat,
    pub middle: IDWriteTextFormat,
    pub search: IDWriteTextFormat,
    pub big: IDWriteTextFormat,
    pub name: IDWriteTextFormat, // en çok iki satır
    pub para: IDWriteTextFormat, // sola dayalı, satır atlayan
    pub tiny: IDWriteTextFormat,
    at: Cell<(f32, f32)>,
    pub scale: f32,
    pub glass: crate::liquid::Glass,
}

impl Gfx {
    pub fn new(scale: f32) -> Result<Gfx> {
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                // Ekran kartı sürücüsünü belleğe yüklememek için yazılımsal; alanlar küçük, yetiyor.
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            };
            let rt = factory.CreateDCRenderTarget(&props)?;
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let brush = rt.CreateSolidColorBrush(&D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }, None)?;
            let round = factory.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    dashCap: D2D1_CAP_STYLE_ROUND,
                    lineJoin: D2D1_LINE_JOIN_ROUND,
                    miterLimit: 1.0,
                    dashStyle: D2D1_DASH_STYLE_SOLID,
                    dashOffset: 0.0,
                },
                None,
            )?;
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let format = |family: PCWSTR, size: f32, weight, align| -> Result<IDWriteTextFormat> {
                let f = write.CreateTextFormat(
                    family,
                    None,
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    w!("tr-TR"),
                )?;
                f.SetTextAlignment(align)?;
                f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                // Sığmayan yazı üç noktayla biter
                let cut = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() };
                f.SetTrimming(&cut, &write.CreateEllipsisTrimmingSign(&f)?)?;
                Ok(f)
            };
            let (ui, mdl) = (w!("Segoe UI"), w!("Segoe MDL2 Assets"));
            let (normal, semi) = (DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD);
            let (center, left) = (DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING);
            let name = format(ui, 11.0, normal, center)?;
            name.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP)?;
            name.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR)?;
            let para = format(ui, 12.0, normal, left)?;
            para.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP)?;
            para.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR)?;
            Ok(Gfx {
                para,
                tiny: format(ui, 11.0, normal, left)?,
                at: Cell::new((0.0, 0.0)),
                name,
                icons: format(mdl, 14.0, normal, center)?,
                bolt: format(mdl, 10.0, normal, center)?,
                value: format(ui, 13.0, semi, left)?,
                clock: format(ui, 17.0, semi, center)?,
                small: format(ui, 11.0, normal, center)?,
                label: format(ui, 12.0, normal, left)?,
                body: format(ui, 13.0, normal, left)?,
                note: format(ui, 12.0, normal, DWRITE_TEXT_ALIGNMENT_TRAILING)?,
                middle: format(ui, 12.5, normal, center)?,
                search: format(ui, 15.0, normal, left)?,
                big: format(w!("Segoe UI Light"), 38.0, normal, left)?,
                factory,
                rt,
                write,
                brush,
                round,
                glass: Default::default(),
                scale,
            })
        }
    }

    /// Resmi baştan çizer.
    pub fn draw(&self, s: &Surface, paint: impl FnOnce(&Gfx)) {
        unsafe {
            let area = RECT { left: 0, top: 0, right: s.w, bottom: s.h };
            if self.rt.BindDC(s.dc, &area).is_err() {
                return;
            }
            self.rt.BeginDraw();
            self.rt.Clear(None);
            self.shift(0.0, 0.0);
            paint(self);
            let _ = self.rt.EndDraw(None, None);
        }
    }

    /// Hazır resmi pencereye basar; yalnızca yer ve saydamlık değiştiyse yeniden çizmeye gerek yok.
    pub fn push(&self, hwnd: HWND, s: &Surface, at: POINT, alpha: f32) {
        unsafe {
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: (alpha.clamp(0.0, 1.0) * 255.0) as u8,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let size = SIZE { cx: s.w, cy: s.h };
            let from = POINT::default();
            let (at, size, from, blend) = (Some(&at as *const _), Some(&size as *const _), Some(&from as *const _), Some(&blend as *const _));
            let _ = UpdateLayeredWindow(hwnd, None, at, size, Some(s.dc), from, COLORREF(0), blend, ULW_ALPHA);
        }
    }

    /// Sonraki çizimleri (ekran ölçeğine göre) kaydırır.
    pub fn scaled_at(&self, x:f32, y:f32, factor:f32, paint:impl FnOnce()) {
        let (ox,oy)=self.at.get();
        let s=self.scale;
        let m=Matrix3x2 { M11:s*factor, M12:0., M21:0., M22:s*factor, M31:(ox+x)*s, M32:(oy+y)*s };
        unsafe { self.rt.SetTransform(&m) }
        paint();
        self.shift(ox,oy);
    }

    pub fn shift(&self, x: f32, y: f32) {
        self.at.set((x, y));
        let s = self.scale;
        let m = Matrix3x2 { M11: s, M12: 0.0, M21: 0.0, M22: s, M31: x * s, M32: y * s };
        unsafe { self.rt.SetTransform(&m) }
    }

    /// `paint` içindekiler bu kadar ötede çizilir.
    pub fn moved_by(&self, x: f32, y: f32, paint: impl FnOnce()) {
        let (x0, y0) = self.at.get();
        self.shift(x0 + x, y0 + y);
        paint();
        self.shift(x0, y0);
    }

    fn ink(&self, c: Color) -> &ID2D1SolidColorBrush {
        unsafe { self.brush.SetColor(&D2D1_COLOR_F { r: c.0, g: c.1, b: c.2, a: c.3 }) };
        &self.brush
    }

    pub fn fill(&self, r: D2D_RECT_F, radius: f32, c: Color) {
        let shape = D2D1_ROUNDED_RECT { rect: r, radiusX: radius, radiusY: radius };
        unsafe { self.rt.FillRoundedRectangle(&shape, self.ink(c)) }
    }

    pub fn outline(&self, r: D2D_RECT_F, radius: f32, width: f32, c: Color) {
        let shape = D2D1_ROUNDED_RECT { rect: r, radiusX: radius, radiusY: radius };
        unsafe { self.rt.DrawRoundedRectangle(&shape, self.ink(c), width, None) }
    }

    /// Üstte açılan panel: arkadaki yazı belli olmasın diye daha dolu.
    pub fn panel(&self, r: D2D_RECT_F, radius: f32) {
        self.body(r, round(radius, r.bottom - r.top), pal().panel);
    }

    /// Adanın gövdesi: hafif gölge, koyu zemin, ince parlak kenar.
    pub fn island(&self, r: D2D_RECT_F, glow: f32) {
        let p = pal();
        let raised = Color(p.raised.0, p.raised.1, p.raised.2, p.surface.3);
        let radius = island_radius(r.bottom - r.top);
        if p.style == crate::theme::LINEN {
            self.fill(rect(r.left, r.top + 2., r.right-r.left, r.bottom-r.top), radius, Color(0.47,0.32,0.21,0.7));
        }
        self.body(r, radius, p.surface.mix(raised, glow * 0.6));
        let width = r.right - r.left;
        if width < 32. {return}
        match p.style {
            crate::theme::HOLIDAY => {
                let count = ((width - 2.*radius)/18.).floor().max(2.) as usize;
                let mut prev = (r.left+radius,r.top+1.);
                for n in 0..=count {
                    let x = r.left+radius+(width-2.*radius)*n as f32/count as f32;
                    let y = r.top+1. + if n%2==0 {0.} else {2.};
                    self.line(prev,(x,y),0.8,p.edge);
                    let c = [p.bad,p.good,Color(0.39,1.,0.76,1.),p.text][n%4];
                    self.fill(rect(x-3.5,y-3.,7.,7.),3.5,c.alpha(0.17));
                    self.fill(rect(x-1.6,y-1.,3.2,3.8),1.6,c);
                    prev = (x,y);
                }
            }
            crate::theme::ARCADE => {
                let l = r.left;
                let t = r.top;
                let b = r.bottom;
                self.fill(rect(l+6.,b-3.,width-12.,2.),0.,Color(0.95,0.27,0.57,1.));
                self.fill(rect(l+6.,t+1.,width-12.,1.),0.,p.good);
                for x in [l+2.,r.right-5.] {
                    self.fill(rect(x,t+3.,3.,3.),0.,p.good);
                    self.fill(rect(x,b-6.,3.,3.),0.,p.bad);
                }
            }
            crate::theme::AURORA => {
                let span = width - 2. * radius;
                for i in 0..20 {
                    let t = i as f32 / 20.;
                    self.fill(rect(r.left+radius+span*t,r.top+0.6,span/20.+0.1,1.4),0.,
                        p.good.mix(Color(0.5,0.58,1.,1.),t).alpha(0.85));
                }
            }
            crate::theme::PIXEL => {
                for i in 0..3 {
                    self.fill(rect(r.left+radius+3.+i as f32*5.,r.top+1.,3.,2.),0.,p.accent);
                }
            }
            crate::theme::COPPER => {
                self.outline(rect(r.left+3.,r.top+3.,width-6.,r.bottom-r.top-6.),(radius-3.).max(0.),0.8,p.edge.alpha(0.55));
            }
            _ => {}
        }
    }

    pub fn offset(&self) -> (f32,f32) { self.at.get() }

    fn body(&self, r: D2D_RECT_F, radius: f32, color: Color) {
        for i in 1..=4 {
            let g = i as f32 - 0.5;
            let out = D2D_RECT_F { left: r.left - g, top: r.top - g, right: r.right + g, bottom: r.bottom + g };
            self.outline(out, radius + g, 1.0, Color(0.0, 0.0, 0.0, 0.20 - 0.045 * i as f32));
        }
        let liquid = pal().style == crate::theme::LIQUID;
        if liquid { self.glass.backdrop(self,r,radius); }
        self.fill(r, radius, color);
        if liquid { self.glass.light(self,r,radius); }
        let line = D2D_RECT_F { left: r.left + 0.5, top: r.top + 0.5, right: r.right - 0.5, bottom: r.bottom - 0.5 };
        self.outline(line, radius - 0.5, 1.0, pal().edge);
    }

    pub fn text(&self, s: &str, f: &IDWriteTextFormat, r: D2D_RECT_F, c: Color) {
        unsafe {
            self.rt.DrawText(&wide(s), f, &r, self.ink(c), D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL)
        }
    }

    pub fn layout(&self, s: &str, f: &IDWriteTextFormat, height: f32) -> Option<(IDWriteTextLayout, f32)> {
        unsafe {
            let l = self.write.CreateTextLayout(&wide(s), f, 1000.0, height).ok()?;
            let mut m = DWRITE_TEXT_METRICS::default();
            l.GetMetrics(&mut m).ok()?;
            Some((l, m.width))
        }
    }

    /// Sayfa yazısı: genişliğe göre satır atlar. Yüksekliğiyle döner.
    pub fn prose(&self, s: &str, size: f32, bold: bool, center: bool, width: f32) -> Option<(IDWriteTextLayout, f32)> {
        unsafe {
            let weight = if bold { DWRITE_FONT_WEIGHT_SEMI_BOLD } else { DWRITE_FONT_WEIGHT_NORMAL };
            let (style, stretch) = (DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL);
            let f = self.write.CreateTextFormat(w!("Segoe UI"), None, weight, style, stretch, size, w!("tr-TR")).ok()?;
            if center {
                f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER).ok()?;
            }
            let l = self.write.CreateTextLayout(&wide(s), &f, width, 10_000.0).ok()?;
            let mut m = DWRITE_TEXT_METRICS::default();
            l.GetMetrics(&mut m).ok()?;
            Some((l, m.height))
        }
    }

    pub fn draw_layout(&self, l: &IDWriteTextLayout, x: f32, y: f32, c: Color) {
        unsafe { self.rt.DrawTextLayout(Vector2 { X: x, Y: y }, l, self.ink(c), D2D1_DRAW_TEXT_OPTIONS_NONE) }
    }

    pub fn line(&self, a: (f32, f32), b: (f32, f32), width: f32, c: Color) {
        let point = |p: (f32, f32)| Vector2 { X: p.0, Y: p.1 };
        unsafe { self.rt.DrawLine(point(a), point(b), self.ink(c), width, &self.round) }
    }

    /// `paint` yalnızca `r` içine çizer.
    pub fn clip(&self, r: D2D_RECT_F, paint: impl FnOnce()) {
        unsafe {
            self.rt.PushAxisAlignedClip(&r, D2D1_ANTIALIAS_MODE_ALIASED);
            paint();
            self.rt.PopAxisAlignedClip();
        }
    }

    /// Tepeden başlayıp saat yönünde dolan halka.
    pub fn ring(&self, x: f32, y: f32, radius: f32, part: f32, c: Color) {
        let circle = D2D1_ELLIPSE { point: Vector2 { X: x, Y: y }, radiusX: radius, radiusY: radius };
        unsafe { self.rt.DrawEllipse(&circle, self.ink(pal().text.alpha(0.12)), 2.5, None) };
        let part = part.clamp(0.0, 1.0);
        if part < 0.005 {
            return;
        }
        if part > 0.995 {
            unsafe { self.rt.DrawEllipse(&circle, self.ink(c), 2.5, None) };
            return;
        }
        let _: Result<()> = (|| unsafe {
            let path = self.factory.CreatePathGeometry()?;
            let sink = path.Open()?;
            sink.BeginFigure(Vector2 { X: x, Y: y - radius }, D2D1_FIGURE_BEGIN_HOLLOW);
            let a = part * 2.0 * PI;
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: Vector2 { X: x + radius * a.sin(), Y: y - radius * a.cos() },
                size: D2D_SIZE_F { width: radius, height: radius },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: if part > 0.5 { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
            });
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            sink.Close()?;
            self.rt.DrawGeometry(&path, self.ink(c), 2.5, &self.round);
            Ok(())
        })();
    }

    pub fn bitmap(&self, pixels: &[u8], w: u32, h: u32) -> Option<ID2D1Bitmap> {
        let props = D2D1_BITMAP_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
        };
        unsafe {
            self.rt.CreateBitmap(D2D_SIZE_U { width: w, height: h }, Some(pixels.as_ptr() as _), w * 4, &props).ok()
        }
    }

    /// Köşeleri yuvarlatılmış resim.
    pub fn image_round(&self, b: &ID2D1Bitmap, r: D2D_RECT_F, radius: f32) {
        self.texture(b,r,r,radius,1.);
    }

    pub fn texture(&self,b:&ID2D1Bitmap,area:D2D_RECT_F,r:D2D_RECT_F,radius:f32,opacity:f32){
        unsafe {
            let size = b.GetSize();
            let Ok(brush) = self.rt.CreateBitmapBrush(b, None, None) else { return };
            brush.SetOpacity(opacity);
            brush.SetInterpolationMode(D2D1_BITMAP_INTERPOLATION_MODE_LINEAR);
            brush.SetTransform(&Matrix3x2 {
                M11: (area.right - area.left) / size.width,
                M12: 0.0,
                M21: 0.0,
                M22: (area.bottom - area.top) / size.height,
                M31: area.left,
                M32: area.top,
            });
            self.rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r, radiusX: radius, radiusY: radius }, &brush);
        }
    }

    pub fn image(&self, b: &ID2D1Bitmap, r: D2D_RECT_F, alpha: f32) {
        unsafe { self.rt.DrawBitmap(b, Some(&r), alpha, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None) }
    }
}

pub fn sprite(g:&Gfx, x:f32, y:f32, step:f32, rows:&[&str]) {
    let p=pal();
    for (i,row) in rows.iter().enumerate() {
        for (j,b) in row.bytes().enumerate() {
            let c=match b {
                b'+' => p.good, b'#' => p.text, b'*' => p.bad, b'o' => p.warn,
                b'g' => Color(0.24,0.81,0.49,1.), b'G' => Color(0.09,0.61,0.38,1.), _=>continue
            };
            g.fill(rect(x+(j as f32-row.len() as f32/2.)*step,y+(i as f32-rows.len() as f32/2.)*step,step,step),0.,c);
        }
    }
}

pub fn pixel_time(g:&Gfx, time:&str, cx:f32, cy:f32) {
    let digits = [
        [7,5,5,5,7],[2,6,2,2,7],[7,1,7,4,7],[7,1,7,1,7],[5,5,7,1,1],
        [7,4,7,1,7],[7,4,7,5,7],[7,1,1,1,1],[7,5,7,5,7],[7,5,7,1,7]
    ];
    let step=2.6;
    let mut x=cx-8.5*step;
    for b in time.bytes() {
        if b==b':' {
            for y in [-1.,1.] {g.fill(rect(x,cy+(y-0.5)*step,step,step),0.,pal().bad);}
            x+=step*2.;
        } else if b.is_ascii_digit() {
            for (i,bits) in digits[(b-b'0') as usize].iter().enumerate() {
                for j in 0..3 {
                    if bits & (4>>j) != 0 {g.fill(rect(x+j as f32*step,cy+(i as f32-2.5)*step,step,step),0.,pal().good);}
                }
            }
            x+=step*4.;
        }
    }
}
