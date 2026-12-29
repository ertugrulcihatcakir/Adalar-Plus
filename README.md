# Adalar

**Windows'un görev çubuğunu kaldırıp yerine küçük, yüzen adalar koyan program.** Rust ile yazıldı.

![Adalar](gorseller/baslik.jpg)

Solda göstergeler, ortada uygulamalar, sağda saat. Araları boş, masaüstün görünüyor. Başlat menüsü, takvim, bildirimler, arama ve dosya işleri de adaların içinde.

> Buradaki görseller tanıtım videosundan alınmış çizimlerdir, ekran görüntüsü değildir. Programdaki hâli ufak tefek farklı olabilir.

**İçindekiler:**
[Adalar neler?](#adalar-neler) ·
[Kurulum](#kurulum) ·
[Kullanım](#kullanım) ·
[Kısayollar](#kısayollar) ·
[Yapay zekâ promptları](#yapay-zekâ-promptları) ·
[Kendine göre değiştir](#kendine-göre-değiştir) ·
[Gizlilik](#gizlilik) ·
[Sorun olursa](#sorun-olursa)

---

## Adalar neler?

![Üç ada](gorseller/uc-ada.jpg)

| Ada | Yeri | Ne gösterir | Tıklayınca |
|---|---|---|---|
| **Göstergeler** | Sol | Kulaklık pili, klavye pili, ekran kartı sıcaklığı | Ses çıkışı, ses seviyesi, monitör girişi, konsol modu |
| **Dock** | Orta | Başlat, sabitlediğin ve açık olan uygulamalar | Uygulamayı açar ya da öne getirir |
| **Ok** | Sağ | Gizli simgeler (bildirim alanı) | Simgeleri panelde açar |
| **Saat** | En sağ | Saat ve tarih | Takvim ve bildirimler |
| **Müzik** | Bir şey çalınca gelir | Kapak, şarkı adı, önceki / duraklat / sonraki | Çalan uygulamayı öne getirir |
| **Raf** | Dosya sürükleyince gelir | Beklettiğin dosyalar | Rafı açar |

### Dock

Fareyle üstünden geçtikçe simgeler büyür. Açık bir uygulamanın üstünde durunca pencerelerinin canlı küçük görüntüsü çıkar.

![Dock](gorseller/dock.gif)

### Başlat, takvim ve kontrol paneli

Windows tuşu artık Adalar'ın Başlat menüsünü açar.

![Başlat](gorseller/baslat.jpg)

### Müzik ve bildirimler

| Müzik adası | Bildirimler |
|---|---|
| ![Müzik](gorseller/muzik.jpg) | ![Bildirim](gorseller/bildirim.jpg) |

### Arama: `Alt + Boşluk`

Dosya, uygulama, hesap makinesi, döviz ve kopyaladığın son 40 yazı tek kutuda.

![Arama](gorseller/arama.jpg)

| Hesap ve döviz | Pano geçmişi |
|---|---|
| ![Hesap](gorseller/hesap.jpg) | ![Pano](gorseller/pano.jpg) |

Yazabileceklerin: `3x5`, `200+%10`, `100 dolar`, `3x5 euro tl`

### Dosya rafı ve İndirilenler

Dosyayı adaların üstüne bırak, rafta beklesin. Sonra hepsini birden başka klasöre ya da programa sürükle. Dosyanın aslı yerinden oynamaz.

| Raf | İndirilenler |
|---|---|
| ![Raf](gorseller/raf.jpg) | ![İndirilenler](gorseller/indirilenler.jpg) |

Raftaki dosyaları dönüştürebilirsin de: JPG, PNG, PDF, zip. Bilgisayarında ffmpeg varsa WebP, MP3, WAV, GIF ve video küçültme de gelir.

### Açmadan bak: `Boşluk`

Bir dosya seçiliyken Boşluk'a bas, içini gör: resim, PDF, video, Word, Excel, PowerPoint, zip. 3D baskı dosyalarını (3MF, STL) fareyle çevirebilirsin.

![3D önizleme](gorseller/model.gif)

### Telefonla dosya alışverişi

Karekodu okut, fotoğrafı seç, bilgisayarının İndirilenler klasörüne düşsün. Tersi de olur. Kablo ve uygulama gerekmez, ikisi aynı Wi-Fi'da olsun yeter.

![Telefon](gorseller/telefon.jpg)

### Konsol modu

Monitörüne hem bilgisayar hem oyun konsolu bağlıysa tek tıkla ekranı konsola verir ve pencereleri öbür ekrana taşır. Kapatınca hepsi eski yerine döner.

![Konsol modu](gorseller/konsol.jpg)

### İki ekran ve dört görünüm

| Her ekranda aynı adalar | Koyu, açık, cam, duvar kâğıdından |
|---|---|
| ![İki ekran](gorseller/iki-ekran.jpg) | ![Görünümler](gorseller/renkler.jpg) |

---

## Kurulum

### Gerekenler

- **Windows 10 (64 bit).** Program burada yazıldı ve burada kullanılıyor. **Windows 11'de denenmedi**; özellikle gizli simgeler paneli orada çalışmayabilir.
- **Git:** <https://git-scm.com/download/win>
- **Rust:** <https://rustup.rs>
- **Visual Studio Build Tools:** Rust kurulurken sorarsa kabul et. "C++ ile masaüstü geliştirme" seçeneği gerekir.
- İsteğe bağlı: video ve ses dönüştürme için **ffmpeg** (PATH'te olmalı).

### Adımlar

PowerShell'i aç, sırayla çalıştır:

```powershell
git clone https://github.com/mestretero/ADALAR.git
```

```powershell
cd ADALAR
```

```powershell
cargo build --release
```

```powershell
.\target\release\adalar.exe
```

Görev çubuğu kaybolur, adalar gelir. İlk derleme bilgisayarına göre birkaç dakika sürebilir.

**Her açılışta gelsin istersen:** dock'taki Windows simgesine sağ tıkla → **PC açılınca adalar gelsin**. Bunu açtıktan sonra klasörün yerini değiştirme.

### Kapatmak ve kaldırmak

1. Dock'taki Windows simgesine sağ tıkla → **Adaları kapat**. Eski görev çubuğun geri gelir.
2. Tamamen kaldıracaksan önce **PC açılınca adalar gelsin** seçeneğini kapat, sonra klasörü sil.
3. Ayarlardan da iz kalmasın dersen `%LOCALAPPDATA%\Adalar` klasörünü ve kayıt defterindeki `HKEY_CURRENT_USER\Software\Adalar` anahtarını sil.

---

## Kullanım

| Ne yapmak istiyorsun? | Nasıl? |
|---|---|
| Uygulamayı dock'a sabitle | Simgesine sağ tıkla → **Dock'a sabitle** |
| Simgelerin sırasını değiştir | Sürükle |
| Pencereyi öbür ekrana at | Simgeye sağ tıkla → **Diğer ekrana taşı** |
| Tek uygulamanın sesini aç / kıs | Dock'taki simgesinin üstünde tekerleği çevir |
| Tek uygulamayı sustur | Simgesine orta tuşla tıkla |
| Genel sesi değiştir | Adaların başka bir yerinde tekerleği çevir |
| Adaları büyüt / küçült | Adanın üstünde `Ctrl` + tekerlek |
| Renk, köşe, saydamlık | Windows simgesine sağ tıkla → **Boyut, renk ve stil** |
| Pencere üstüne gelince gizlensin | Windows simgesine sağ tıkla → **Akıllı gizlenme** |
| Telefondan dosya al | Windows simgesine sağ tıkla → **Telefondan al** |

## Kısayollar

| Tuş | Ne yapar |
|---|---|
| `Win` ya da `Ctrl + Esc` | Başlat menüsü |
| `Alt + Boşluk` | Arama, hesap, döviz, pano |
| `Win + Shift + C` | Ekrandan renk seç, kodunu kopyala |
| `Boşluk` (Dosya Gezgini'nde) | Seçili dosyanın içini göster |
| `Esc` | Açık paneli kapat |

---

## Yapay zekâ promptları

Bu proje yapay zekâ ile konuşa konuşa yapıldı. Kod bilmen gerekmiyor: klasörü Claude Code, Codex, Cursor gibi dosyalarını okuyup komut çalıştırabilen bir araçla aç, aşağıdakilerden birini yapıştır.

### 1. Benim yerime kur

```text
Bu klasörde Adalar adında, Rust ile yazılmış bir Windows programı var. README.md'yi oku.
Bilgisayarımda Git, Rust (MSVC) ve Visual Studio Build Tools var mı kontrol et. Eksik varsa
ne kuracağını söyle, onayımı aldıktan sonra kur. Sonra "cargo test" ve "cargo build --release"
çalıştır. Hata çıkarsa sebebini basit Türkçeyle anlat ve düzelt. Derleme bitince programı
nasıl açacağımı ve eski görev çubuğumu nasıl geri getireceğimi söyle.
```

### 2. Önce güvenli mi, bana anlat

```text
Bu projeyi çalıştırmadan önce kaynak kodunu incele. Şunları dosya ve satır göstererek anlat:
internete nereye bağlanıyor, klavyede hangi tuşları dinliyor, panoyu nasıl kullanıyor,
diske ve kayıt defterine ne yazıyor, hangi dosyaları silebiliyor. Hiçbir şeyi değiştirme,
sadece raporla. Emin olmadığın yerde emin olmadığını söyle.
```

### 3. Ses çıkışlarım listede görünmüyor

```text
Adalar'ın ses çıkışı listesi yalnızca SteelSeries ve Realtek cihazlarını gösteriyor.
src/audio.rs içindeki bu süzgeci bul ve bilgisayarımdaki bütün etkin ses çıkışlarını
gösterecek şekilde değiştir. İsimler panele sığsın, uzunsa kısalt. Sonra cargo test ve
cargo build --release ile doğrula.
```

### 4. Kendi kulaklığımın / klavyemin pilini göster

```text
Adalar kulaklık ve klavye pilini src/sensors.rs içinde USB alıcısına sorarak okuyor, ama
yalnızca yazan kişinin cihazlarını tanıyor. Benim cihazım: [MARKA VE MODEL YAZ].
Bilgisayarımdaki HID cihazlarını listeleyip VID/PID değerini bul. Bu modelin pil sorgusunu
HeadsetControl gibi açık kaynak projelerde araştır. Cihaza yalnızca kaynağını
gösterebildiğin pil okuma komutunu gönder; rastgele bayt deneme, ayar ya da yazılım
yazma komutu gönderme. Kaynak bulamazsan dur ve bana söyle. Bulursan ekle ve test et.
```

### 5. Yeni bir ada ekle

```text
Adalar'a yeni bir ada eklemek istiyorum: [NE GÖSTERSİN? örnek: işlemci ve bellek kullanımı].
Yeri: [örnek: göstergelerin sağı]. Tıklayınca: [NE OLSUN?].
Önce src/main.rs, src/views.rs, src/theme.rs ve src/motion.rs'i oku; mevcut adalar nasıl
yazılmışsa öyle yaz, renkleri theme.rs'ten al. Gösterecek bir şey değişmiyorsa çizim yapmasın,
boştayken işlemci kullanmasın. Çoklu ekranda ve farklı ölçeklerde (%100, %150) çalışsın.
Yeni kütüphane ekleme. Bitince cargo test ve cargo build --release ile doğrula.
```

### 6. Görünümünü değiştir

```text
Adalar'ın görünümünü şöyle istiyorum: [TARİF ET. örnek: lacivert, daha ince, köşeleri az
yuvarlak]. Önce hazır ayarlarla olur mu bak (Boyut, renk ve stil menüsü). Olmuyorsa
src/theme.rs içine yeni bir tema ekle, var olan dört temayı bozma. Yazılar açık ve koyu
duvar kâğıdında okunabilsin.
```

### 7. Windows 11'e uyarla

```text
Bu program Windows 10'da yazıldı, bende Windows 11 var. Önce koddaki Windows 10'a bağlı
yerleri çıkar: src/bar.rs (görev çubuğunu gizleme), src/tray.rs (bildirim alanı simgeleri),
src/toasts.rs (bildirimler), src/shell.rs. Her biri için Windows 11'de ne değişmiş, neye
dayanarak söylediğini yaz. Sonra en küçük değişiklikle, Windows 10'u bozmadan düzelt.
Tek tek ilerle, her adımda bana denettir.
```

### 8. Bir sorun var, düzelt

```text
Adalar'da şu sorun var: [NE OLUYOR?]. Olması gereken: [NE OLMALI?].
Şöyle tekrarlanıyor: [ADIMLAR]. Windows sürümüm: [10 / 11], ekran sayım ve ölçeğim: [YAZ].
Çöktüyse %LOCALAPPDATA%\Adalar\hata.txt dosyasına bak. Tahminle kod değiştirme: önce
sebebi koddan kanıtla, bana anlat, sonra en küçük düzeltmeyi yap ve test et.
```

### 9. Kendi adalarını sıfırdan yap

```text
Windows için kendi görev çubuğumu yapmak istiyorum. Tek parça bar olmasın: altta birbirinden
ayrı, yüzen küçük adalar olsun. Solda [NE OLSUN], ortada uygulamalarım, sağda saat.
Rust ve windows crate'i ile yaz; boştayken işlemci kullanmasın, az bellek yesin.
En önemlisi güvenlik: program kapanırsa ya da çökerse Windows'un kendi görev çubuğu mutlaka
geri gelsin. Bunun için ayrı küçük bir bekçi süreç yap ve ilk iş bunu test et.
Küçük adımlarla ilerle: önce yalnız saat adası, sonra dock, sonra gerisi. Her adımda
çalıştırıp bana göster.
```

**Küçük tavsiyeler:** Tek seferde tek şey iste. Olmayan yerin ekran görüntüsünü at. "Çalıştırıp doğrula" demeyi unutma.

---

## Kendine göre değiştir

Bu programı kendi masam için yazdım. Bazı yerler benim cihazlarıma göre:

| Ne | Durum | Dosya |
|---|---|---|
| Kulaklık pili | SteelSeries Arctis Nova 3X için yazıldı | `src/sensors.rs` |
| Klavye pili | Aula'nın kablosuz alıcısı için yazıldı | `src/sensors.rs` |
| Ses çıkışı listesi | Yalnız SteelSeries ve Realtek | `src/audio.rs` |
| Monitör girişi, konsol modu | Monitörün DDC/CI desteklemeli; konsol modu için hem DisplayPort hem HDMI girişi olmalı | `src/monitor.rs` |
| Döviz | Merkez Bankası (TCMB) kurları | `src/rates.rs` |
| Dil | Yalnız Türkçe | menülerin çoğu `src/main.rs` |

Cihazın farklıysa program yine çalışır, sadece o gösterge boş kalır. Yukarıdaki 3 ve 4 numaralı promptlar bunun için.

<details>
<summary><b>Kodda ne nerede?</b></summary>

| Dosya | İş |
|---|---|
| `main.rs` | Adalar, menüler, bütün olaylar |
| `dock.rs`, `cards.rs`, `start.rs` | Dock, pencere kartları, Başlat |
| `bar.rs` | Görev çubuğunu gizler, geri getirir; bekçi süreç |
| `gfx.rs`, `motion.rs`, `theme.rs`, `views.rs` | Çizim, hareket, renkler, ortak paneller |
| `find.rs`, `index.rs`, `calc.rs`, `rates.rs`, `clip.rs` | Arama, dosya dizini, hesap, kurlar, pano |
| `files.rs`, `shelf.rs`, `places.rs`, `convert.rs`, `trash.rs` | İndirilenler, raf, hızlı erişim, dönüştürme, geri dönüşüm |
| `peek.rs`, `office.rs`, `model.rs`, `view3d.rs`, `player.rs` | Önizleme: belge, 3D, video |
| `phone.rs`, `qr.rs`, `telefon.html` | Telefonla dosya alışverişi |
| `media.rs`, `audio.rs`, `toasts.rs`, `notes.rs`, `tray.rs` | Müzik, ses, bildirimler, takvim, gizli simgeler |
| `sensors.rs`, `monitor.rs`, `keys.rs`, `picker.rs` | Piller ve sıcaklık, monitör girişi, kısayollar, renk seçici |

</details>

---

## Gizlilik

- **İnternete tek yerde çıkar:** TCMB'nin herkese açık kur dosyasını indirir. Senden bir bilgi göndermez.
- **Tuşların kaydedilmez.** Yalnız yukarıdaki kısayollara bakar.
- **Pano geçmişi diske yazılmaz.** Program kapanınca silinir. Bilinen şifre yöneticilerinden kopyaladıkların geçmişe alınmaz.
- **Dosya araması bilgisayarında kalır.** Dosya adlarının listesi `%LOCALAPPDATA%\Adalar` içinde durur.
- **Telefon bağlantısı** yalnız pencere açıkken ve yalnız ev ağında çalışır; adresi her seferinde değişir. Bağlantı şifreli değildir (HTTP), o yüzden kafe gibi ortak Wi-Fi'larda kullanma.
- **Kalıcı silme yok.** Sildiğin dosya Geri Dönüşüm Kutusu'na gider.

## Sorun olursa

| Sorun | Çözüm |
|---|---|
| Görev çubuğum geri gelmedi | Program klasöründe `.\target\release\adalar.exe --geri` çalıştır. Olmazsa `Ctrl + Shift + Esc` → **Windows Gezgini** → **Yeniden başlat** |
| Program çöküyor | Arkadaki bekçi yeniden açar; üst üste çökerse bırakır ve Windows çubuğunu geri getirir. Sebebi `%LOCALAPPDATA%\Adalar\hata.txt` içinde |
| `link.exe not found` | Visual Studio Build Tools'ta "C++ ile masaüstü geliştirme" kurulu değil |
| Derlerken "erişim engellendi" | Adalar açık kalmış. Önce kapat, sonra derle |
| Telefon bağlanmıyor | İkisi aynı Wi-Fi'da mı bak. Güvenlik duvarı sorarsa yalnız **özel ağ** için izin ver |

Takıldığın yer olursa [Issues](https://github.com/mestretero/ADALAR/issues) kısmına yaz. Ekran görüntüsü atarken kişisel bilgilerini kapatmayı unutma.

## Teşekkür

Pil protokollerini çözen [HeadsetControl](https://github.com/Sapd/HeadsetControl) ve [AulaBattery](https://github.com/sherrys8/AulaBattery) projelerine teşekkürler. Görsellerdeki uygulama simgeleri kendi sahiplerinin markalarıdır.

## Lisans

[MIT](LICENSE). Kullan, değiştir, paylaş; lisans yazısını ve adı koruman yeterli.
