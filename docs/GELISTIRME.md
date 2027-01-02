# Geliştirme ve doğrulama

[Adalar](../README.md) · [Katkı rehberi](../CONTRIBUTING.md)

## Kaynak koddan çalıştırma

Windows x64, Git ve [Rust stable](https://rustup.rs/) gerekir. Windows’un varsayılan MSVC araç zincirini kullanıyorsanız [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) içinde C++ ile masaüstü geliştirme iş yükünü, x64 araçlarını ve Windows SDK’yı seçin. Kurulumdan sonra Visual Studio Developer PowerShell açın. Simgeyi derlemek için Windows SDK içindeki `rc.exe` PATH üzerinde olmalıdır. GNU hedefinde varsayılan araç `x86_64-w64-mingw32-windres` olup farklı bir yolu `WINDRES` ile belirtebilirsiniz.

```powershell
git clone https://github.com/ertugrulcihatcakir/Adalar-Plus.git
Set-Location Adalar-Plus
rustc -Vv
cargo --version
cargo build --release --locked
cargo test --release --locked
.\target\release\adalar.exe
```

İlk derleme bağımlılıkları indirir. `--locked` depodaki sürümleri korur. Derleme çıktısı `target\release` içindedir. Çalışan uygulamayı güncellemeden önce **Adalar’ı kapat** seçeneğini kullanın. Kurtarma için `.\target\release\adalar.exe --geri` komutu mevcuttur.

### Sürümün oluşturulduğu ortam

0.2.0 paketinde Rust 1.101.0, `x86_64-pc-windows-gnu` ve LLVM-MinGW kullanıldı. Bu yol için GNU Rust araç zinciri, x64 LLVM-MinGW araçları ve Rust’ın kendi bağlayıcısı gerekir. Aşağıdaki komutlar yalnızca mevcut PowerShell oturumunu etkiler. Önce LLVM-MinGW’nin `bin` klasörünü PATH’e ekleyin.

```powershell
$target = 'x86_64-pc-windows-gnu'
rustup toolchain install stable-x86_64-pc-windows-gnu --profile minimal
$env:RUSTUP_TOOLCHAIN = 'stable-x86_64-pc-windows-gnu'
$sysroot = rustc --print sysroot
$env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER = Join-Path $sysroot "lib\rustlib\$target\bin\self-contained\x86_64-w64-mingw32-gcc.exe"
$env:CARGO_ENCODED_RUSTFLAGS = @('-C','link-self-contained=yes',"--remap-path-prefix=$env:USERPROFILE=BUILD","--remap-path-prefix=$PWD=ADALAR") -join [char]31
Get-Command dlltool.exe
cargo build --release --locked
cargo test --release --locked
```

`dlltool.exe` bulunamıyorsa araç klasörünü, `link.exe` bulunamıyorsa seçili Rust hedefini ve MSVC kurulumunu kontrol edin. MSVC ve GNU adımları ayrı seçeneklerdir. Bu sürümde doğrulanan yol GNU’dur.

## Testler

```powershell
cargo test --release --locked
cargo test --release --locked -- --include-ignored
```

İlk komut 29 standart testi çalıştırır. İkinci komut makineye bağlı iki kontrolü de içerir. İlk yayın ortamında 31 testin tamamı geçti. Bu sayılar her donanımın uyumlu olduğunu göstermez.

| Test | Gereksinim |
| --- | --- |
| `sensors::hub_tests::local_snapshot` | Son üç dakika içinde yazılmış, uyumlu BatteryHub durum dosyası |
| `pinned::local_icons` | Etkileşimli Windows oturumu, Explorer ve görünür simgeler için eşleşen görsel önbelleği |
| `design_preview` | Direct2D çizim desteği. `ADALAR_PREVIEW` verilirse belirtilen dosyaya 1136 × 856, RGB24 ham veri yazar. |

Yayın öncesinde farklı ölçeklerde önizleme hizasını, tam ekran ve büyütülmüş pencere ayrımını, tepsi listesindeki değişiklikleri, EarTrumpet yokken geri dönüşü ve normal kapatma sonrasında görev çubuğunun geri geldiğini elle kontrol edin.

## Kod haritası

| Dosyalar | Sorumluluk |
| --- | --- |
| [main.rs](../src/main.rs), [bar.rs](../src/bar.rs), [shell.rs](../src/shell.rs) | Olay döngüsü, ekranlar, pencere yerleşimi, kalıcı ayarlar, bekçi ve kurtarma |
| [theme.rs](../src/theme.rs), [gfx.rs](../src/gfx.rs), [motion.rs](../src/motion.rs) | Paletler, Direct2D ve DirectWrite çizimi, hareket hesapları |
| [dock.rs](../src/dock.rs), [cards.rs](../src/cards.rs), [start.rs](../src/start.rs) | Uygulama sırası, canlı DWM önizlemeleri ve Başlat |
| [pinned.rs](../src/pinned.rs), [tray.rs](../src/tray.rs) | Windows 11 görünür simge şeridi ve ayrı eski tepsi menüsü |
| [sensors.rs](../src/sensors.rs), [audio.rs](../src/audio.rs), [monitor.rs](../src/monitor.rs) | BatteryHub, HID, GPU, ses ve DDC/CI |
| [keys.rs](../src/keys.rs), [find.rs](../src/find.rs), [index.rs](../src/index.rs), [clip.rs](../src/clip.rs) | Kısayol, arama, dizin ve pano |
| [files.rs](../src/files.rs), [shelf.rs](../src/shelf.rs), [convert.rs](../src/convert.rs), [phone.rs](../src/phone.rs) | Dosya paneli, raf, dönüşüm, yerel paylaşım |

Tema numaraları profil içinde saklanır. Yeni tema eklerken eskilerin sırasını değiştirmeyin. `THEMES`, `choose`, `apply`, menü satırları ve önizleme testini birlikte güncelleyin. Sağ şeritte simge çizimi ve tıklama hesabı aynı sıra ve hücre genişliğini kullanmalıdır.

## Özgün projeden güncelleme alma

```powershell
git remote add upstream https://github.com/mestretero/ADALAR.git
git fetch upstream
git log --oneline HEAD..upstream/main
```

`upstream` zaten tanımlıysa ilk satırı atlayın. Farkları bir çalışma dalında inceleyin. Özellikle görev çubuğu davranışı ve ortak ayar anahtarları için geriye dönük test yapın.

## Sürüm imzası

Paketin SHA-256 değeri Windows CNG ile ECDSA P-256 kullanılarak imzalanır. adalar.exe.sig, Base64 kodlu 64 baytlık P1363 imzasıdır. src/release.pub yalnızca açık anahtarı içerir. Özel anahtar depoda yer almaz. Sign-Release.ps1 yalnızca yayıncının anahtarına erişimi olan kullanıcı hesabında çalışır. Bu anahtar kaybolursa mevcut sürümlerin güveneceği yeni bir güncelleme oluşturulamaz. Yeni anahtara geçiş, eski anahtarla imzalanmış bir geçiş sürümü veya bağımsız elle kurulum gerektirir.

Sürüm etiketi vX.Y.Z olmalıdır. GitHub sürümüne adalar.exe ve adalar.exe.sig dosyalarını birlikte ekleyin. Kendi çatallarınızda yayın adreslerini ve doğrulama anahtarını değiştirin.
