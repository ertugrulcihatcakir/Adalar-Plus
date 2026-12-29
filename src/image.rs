//! Resim dosyası ya da akışı (duvar kâğıdı, albüm kapağı) → küçük kare BGRA.
use windows::core::*;
use windows::Win32::Foundation::{E_FAIL, GENERIC_READ};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::SHCreateMemStream;

/// Önceden çarpılmış BGRA, genişlik, yükseklik.
pub type Pixels = (Vec<u8>, u32, u32);

fn factory() -> Result<IWICImagingFactory> {
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}

/// Kırpmadan, kareye sıkıştırarak: yalnız renklerine bakılacak resim için.
pub fn from_file(path: &str, size: u32) -> Option<Pixels> {
    unsafe {
        let f = factory().ok()?;
        let d = f.CreateDecoderFromFilename(&HSTRING::from(path), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand).ok()?;
        square(&f, &d, size, false).ok()
    }
}

pub fn from_stream(stream: &IStream, size: u32) -> Option<Pixels> {
    unsafe {
        let f = factory().ok()?;
        let d = f.CreateDecoderFromStream(stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand).ok()?;
        square(&f, &d, size, true).ok()
    }
}

/// `crop`: kısa kenara göre küçültüp ortadan kare keser; değilse kareye sıkıştırır.
unsafe fn square(f: &IWICImagingFactory, d: &IWICBitmapDecoder, size: u32, crop: bool) -> Result<Pixels> {
    let frame = d.GetFrame(0)?;
    let (mut w, mut h) = (0, 0);
    frame.GetSize(&mut w, &mut h)?;
    let k = size as f32 / w.min(h).max(1) as f32;
    let (sw, sh) = (((w as f32 * k).round() as u32).max(size), ((h as f32 * k).round() as u32).max(size));
    let (sw, sh) = if crop { (sw, sh) } else { (size, size) };
    let small = f.CreateBitmapScaler()?;
    small.Initialize(&frame, sw, sh, WICBitmapInterpolationModeFant)?;
    let out = f.CreateFormatConverter()?;
    let none = None::<&IWICPalette>;
    out.Initialize(&small, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, none, 0.0, WICBitmapPaletteTypeCustom)?;
    let part = WICRect { X: (sw - size) as i32 / 2, Y: (sh - size) as i32 / 2, Width: size as i32, Height: size as i32 };
    let mut pixels = vec![0u8; (size * size * 4) as usize];
    out.CopyPixels(&part, size * 4, &mut pixels)?;
    Ok((pixels, size, size))
}

/// Akıştaki resmin tamamı, kendi boyunda.
pub fn whole(stream: &IStream) -> Result<Pixels> {
    unsafe {
        let f = factory()?;
        let frame = f.CreateDecoderFromStream(stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h)?;
        let out = f.CreateFormatConverter()?;
        let none = None::<&IWICPalette>;
        out.Initialize(&frame, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, none, 0.0, WICBitmapPaletteTypeCustom)?;
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        out.CopyPixels(std::ptr::null(), w * 4, &mut pixels)?;
        Ok((pixels, w, h))
    }
}

/// Resmi bu alana sığacak boya tam indirir; ekranda bir daha ölçeklenmediği için net kalır.
fn fitted(d: &IWICBitmapDecoder, most: (u32, u32)) -> Result<Pixels> {
    unsafe {
        let f = factory()?;
        let frame = d.GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h)?;
        let k = (most.0 as f32 / w.max(1) as f32).min(most.1 as f32 / h.max(1) as f32).min(1.0);
        let (w, h) = (((w as f32 * k) as u32).max(1), ((h as f32 * k) as u32).max(1));
        let out = f.CreateFormatConverter()?;
        let none = None::<&IWICPalette>;
        out.Initialize(&frame, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, none, 0.0, WICBitmapPaletteTypeCustom)?;
        let small = f.CreateBitmapScaler()?;
        small.Initialize(&out, w, h, WICBitmapInterpolationModeFant)?;
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        small.CopyPixels(std::ptr::null(), w * 4, &mut pixels)?;
        Ok((pixels, w, h))
    }
}

pub fn fit_file(path: &str, most: (u32, u32)) -> Option<Pixels> {
    unsafe {
        let d = factory().ok()?.CreateDecoderFromFilename(&HSTRING::from(path), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand).ok()?;
        fitted(&d, most).ok()
    }
}

pub fn fit_bytes(b: &[u8], most: (u32, u32)) -> Option<Pixels> {
    unsafe {
        let stream = SHCreateMemStream(Some(b))?;
        let d = factory().ok()?.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand).ok()?;
        fitted(&d, most).ok()
    }
}

/// SVG'yi bu alana sığdırıp çizer.
pub fn svg(text: &str, most: (u32, u32)) -> Option<Pixels> {
    let root = &text[text.find("<svg")?..];
    let root = &root[..root.find('>')?];
    let value = |name: &str| {
        let after = root.split_once(&format!(" {name}=")).or_else(|| root.split_once(&format!("\n{name}=")))?.1;
        Some(after.get(1..)?.split(['"', '\'']).next()?.to_string())
    };
    let number = |name: &str| value(name)?.trim_end_matches("px").parse::<f32>().ok();
    let own = value("viewBox").map(|v| v.split([' ', ',']).filter_map(|n| n.parse().ok()).collect::<Vec<f32>>()).filter(|v| v.len() == 4);
    let view = own.clone().or_else(|| Some(vec![0.0, 0.0, number("width")?, number("height")?])).filter(|v| v[2] > 0.0 && v[3] > 0.0)?;
    let k = (most.0 as f32 / view[2]).min(most.1 as f32 / view[3]);
    let (w, h) = (((view[2] * k) as u32).max(1), ((view[3] * k) as u32).max(1));
    let draw = || unsafe {
        let page = factory()?.CreateBitmap(w, h, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnLoad)?;
        let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
        let props = D2D1_RENDER_TARGET_PROPERTIES { r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE, dpiX: 96.0, dpiY: 96.0, ..Default::default() };
        let rt = d2d.CreateWicBitmapRenderTarget(&page, &props)?;
        let dc: ID2D1DeviceContext5 = rt.cast()?;
        let stream = SHCreateMemStream(Some(text.as_bytes())).ok_or(E_FAIL)?;
        let doc = dc.CreateSvgDocument(&stream, D2D_SIZE_F { width: w as f32, height: h as f32 })?;
        let top = doc.GetRoot()?;
        for side in [w!("width"), w!("height")] {
            top.SetAttributeValue3(side, D2D1_SVG_ATTRIBUTE_STRING_TYPE_SVG, w!("100%"))?;
        }
        if own.is_none() {
            let all = HSTRING::from(format!("0 0 {} {}", view[2], view[3]));
            top.SetAttributeValue3(w!("viewBox"), D2D1_SVG_ATTRIBUTE_STRING_TYPE_SVG, &all)?;
        }
        dc.BeginDraw();
        dc.Clear(None);
        dc.DrawSvgDocument(&doc);
        dc.EndDraw(None, None)?;
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        page.CopyPixels(std::ptr::null(), w * 4, &mut pixels)?;
        Result::Ok((pixels, w, h))
    };
    draw().ok()
}

/// Telefonun yan çektiği fotoğraf dik dursun.
unsafe fn turned(f: &IWICImagingFactory, frame: &IWICBitmapFrameDecode) -> Result<IWICBitmapSource> {
    let plain: IWICBitmapSource = frame.cast()?;
    let Ok(info) = frame.GetMetadataQueryReader() else { return Ok(plain) };
    let mut value = Default::default();
    let found = [w!("/app1/ifd/{ushort=274}"), w!("/ifd/{ushort=274}")].into_iter().any(|n| info.GetMetadataByName(n, &mut value).is_ok());
    let how = match u16::try_from(&value).unwrap_or(1) {
        2 => WICBitmapTransformFlipHorizontal,
        3 => WICBitmapTransformRotate180,
        4 => WICBitmapTransformFlipVertical,
        5 => WICBitmapTransformOptions(WICBitmapTransformRotate90.0 | WICBitmapTransformFlipHorizontal.0),
        6 => WICBitmapTransformRotate90,
        7 => WICBitmapTransformOptions(WICBitmapTransformRotate270.0 | WICBitmapTransformFlipHorizontal.0),
        8 => WICBitmapTransformRotate270,
        _ => return Ok(plain),
    };
    if !found {
        return Ok(plain);
    }
    // Döndürücü satır satır okur; önce belleğe alınmazsa çok yavaş
    let all = f.CreateBitmapFromSource(&plain, WICBitmapCacheOnLoad)?;
    let turn = f.CreateBitmapFlipRotator()?;
    turn.Initialize(&all, how)?;
    turn.cast()
}

unsafe fn in_format(f: &IWICImagingFactory, from: &IWICBitmapSource, format: &GUID) -> Result<IWICFormatConverter> {
    let out = f.CreateFormatConverter()?;
    out.Initialize(from, format, WICBitmapDitherTypeNone, None::<&IWICPalette>, 0.0, WICBitmapPaletteTypeCustom)?;
    Ok(out)
}

/// PNG ya da JPEG olarak yazar; `most`: uzun kenar en çok bu kadar. JPEG'de saydam yer beyaz olur.
pub fn save(from: &str, to: &std::path::Path, png: bool, most: Option<u32>, quality: f32) -> Result<(u32, u32)> {
    unsafe {
        let f = factory()?;
        let frame = f.CreateDecoderFromFilename(&HSTRING::from(from), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
        let mut source = turned(&f, &frame)?;
        let (mut w, mut h) = (0, 0);
        source.GetSize(&mut w, &mut h)?;
        if let Some(k) = most.map(|m| m as f32 / w.max(h) as f32).filter(|k| *k < 1.0) {
            (w, h) = (((w as f32 * k).round() as u32).max(1), ((h as f32 * k).round() as u32).max(1));
            let small = f.CreateBitmapScaler()?;
            small.Initialize(&source, w, h, WICBitmapInterpolationModeFant)?;
            source = small.cast()?;
        }
        let stream = f.CreateStream()?;
        stream.InitializeFromFilename(&HSTRING::from(to), 0x4000_0000)?; // GENERIC_WRITE
        let encoder = f.CreateEncoder(if png { &GUID_ContainerFormatPng } else { &GUID_ContainerFormatJpeg }, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let (mut page, mut options) = (None, None);
        encoder.CreateNewFrame(&mut page, &mut options)?;
        let page = page.ok_or(E_FAIL)?;
        if let (false, Some(o)) = (png, &options) {
            let mut name: Vec<u16> = "ImageQuality\0".encode_utf16().collect();
            let bag = windows::Win32::System::Com::StructuredStorage::PROPBAG2 { pstrName: PWSTR(name.as_mut_ptr()), ..Default::default() };
            o.Write(1, &bag, &windows::Win32::System::Variant::VARIANT::from(quality))?;
        }
        page.Initialize(options.as_ref())?;
        page.SetSize(w, h)?;
        // Renk profili kalsın (iPhone fotoğrafı soluklaşmasın); baskı renkleri çevrildiği için onunki geçersiz
        if frame.GetPixelFormat().is_ok_and(|p| p != GUID_WICPixelFormat32bppCMYK) {
            let mut one = [Some(f.CreateColorContext()?)];
            let mut n = 0;
            if frame.GetColorContexts(&mut one, &mut n).is_ok() && n > 0 {
                let _ = page.SetColorContexts(&one);
            }
        }
        let mut format = if png { GUID_WICPixelFormat32bppBGRA } else { GUID_WICPixelFormat24bppBGR };
        page.SetPixelFormat(&mut format)?;
        if png {
            page.WriteSource(&in_format(&f, &source, &format)?, std::ptr::null())?;
        } else {
            let flat = in_format(&f, &source, &GUID_WICPixelFormat32bppPBGRA)?;
            let line = (w * 3).next_multiple_of(4);
            // Şerit şerit: büyük fotoğrafta bellek şişmesin
            for top in (0..h).step_by(64) {
                let rows = 64.min(h - top);
                let mut four = vec![0u8; (w * 4 * rows) as usize];
                flat.CopyPixels(&WICRect { X: 0, Y: top as i32, Width: w as i32, Height: rows as i32 }, w * 4, &mut four)?;
                let mut three = vec![0u8; (line * rows) as usize];
                for (to, from) in three.chunks_mut(line as usize).zip(four.chunks((w * 4) as usize)) {
                    for (t, p) in to.chunks_exact_mut(3).zip(from.chunks_exact(4)) {
                        (0..3).for_each(|c| t[c] = p[c].saturating_add(255 - p[3]));
                    }
                }
                page.WritePixels(rows, line, &three)?;
            }
        }
        page.Commit()?;
        encoder.Commit()?;
        Ok((w, h))
    }
}

/// Resimde saydam yer var mı?
pub fn has_holes(path: &str) -> bool {
    fit_file(path, (400, 400)).is_some_and(|(p, ..)| p.chunks_exact(4).any(|p| p[3] < 250))
}
