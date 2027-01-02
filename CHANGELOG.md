# Değişiklik günlüğü

## 0.9.1 · İmzalı güncellemeler

- GitHub sürümlerinde ECDSA P-256 ve SHA-256 doğrulaması, sürüm ve ürün denetimi eklendi.
- Dinamik Ada, taşınabilir barlar, tema paylaşımı ve üç masaüstü düzeni eklendi.
- Yeni kartlar hava durumu, notlar, yapılacaklar ve otomatik molalı Pomodoro sunuyor.
- Petler imlece, saate ve hava durumuna tepki veriyor. Boşta animasyon hızı düşüyor.
- Telefon aktarımı oturuma özel HTTPS sertifikası kullanıyor.

## 0.9.0 · Adalar

- TAMGA yeniden Adalar adını aldı. Windows uygulaması artık `adalar.exe`. Kayıtlı ayarlar korunuyor.
- Windows uygulama simgesi yenilendi. Başlat düğmesinde dört kareli simge korundu.
- Masaüstüne serbest yerleşim, kart boyutları ve düzenleme araç çubuğu eklendi.
- Dock büyütmesi, hızlı panel ve bilgi şeridi güncellendi.

## 0.8.0 · Kar yağışı ve temalı masaüstü dostları

- **TAMGA Ayarları → Masaüstü → Kar yağışı · Kare hızı** bölümünden 30, 60, 120 FPS veya Otomatik seçilebilir. Varsayılan 60 FPS’dir. Otomatik, ana monitörün yenileme hızını hedefler.
- Kar tanelerinin konumları toplu güncellenir. Aynı pikselde kalan taneler için işlem yapılmaz. Masaüstü tamamen kapandığında efektler durur.
- Performans modu açıkken masaüstü dostu daha seyrek çizilir. Karın kare hızı ayrı ayarlanır.
- Sekiz masaüstü dostunun renkleri ve aksesuarları 11 temaya uyum sağlar. Seçilen dostun büyük önizlemesi Masaüstü ayarlarında görünür.

## 0.7.0 · TAMGA

- Çepni, TAMGA adını ve turkuaz cam damga simgesini aldı. Windows dosyası `tamga.exe` oldu.
- **Telefondan al** ekranında **Değiştir** ile kayıt klasörü seçilebilir. Seçim **TAMGA Ayarları → Genel** bölümünden de değiştirilebilir.
- Klasör seçimi yeni aktarımlara uygulanır. Eski dosyalar taşınmaz, aynı adlı dosyaların üzerine yazılmaz.

## 0.6.0 · Çepni

- Adalar Plus artık Çepni adıyla yayımlanıyor. Windows dosyası ve Görev Yöneticisi işlem adı `cepni.exe` oldu.
- Ayarlar, bildirimler, kurtarma komutu ve Türkçe belgeler yeni adla güncellendi.
- Önceki sürümün ayarları, BatteryHub yapılandırması ve tek örnek denetimi korunuyor.

## 0.5.0 · Adalar Ayarları, donanım ve oyun modu

- Başlat menüsündeki dişli, yedi sekmeli Adalar Ayarları panelini açar.
- Sol adaya ağ hızı ve varsayılan mikrofonu sessize alma düğmesi eklendi.
- Ek özellikler sekmesinden %15 pil uyarısı, Dynamic Island ve performans modu yönetilebilir.
- Sağdaki simgelere sağ tıklamak desteklenen uygulamaların kendi menüsünü açar. TeamSpeak 3 simgesi bağlantı durumu değiştiğinde de tanınır.

- Sol adaya seçilebilir ölçümler, mini grafikler ve donanım paneli eklendi.
- Öndeki oyuna göre otomatik gizlenme, uygulama istisnaları ve masaüstü efektlerini duraklatma eklendi.

## 0.4.0 · Liquid Glass ve sekiz masaüstü arkadaşı

- Liquid Glass teması, yansımalar ve duvar kâğıdından üretilen bulanık bir katman ekler. Açık uygulamalar canlı olarak bulanıklaştırılmaz.
- Tavşan, tilki, panda, penguen, civciv ve kurbağa eklendi. İlk açılışta köpek ve kar seçilidir.
- Kar ve hayvanlar, masaüstünün görünür bölümlerinde çalışır. Tam ekran çizim tamponu kaldırıldı. Pencereler ana ekranı tamamen kapladığında efektlerin çizimi durur.
- Kar seçiminin yeniden başlatmada okunması düzeltildi.
- Windows uygulama simgesi sekiz boyutta EXE içine eklendi.

## 0.3.0 · Masaüstü arkadaşları

- Kedi ve köpek animasyonları ile ayrı açılıp kapatılabilen kar yağışı eklendi.
- Eski görünüm ayarları okunmaya devam ediyor.
- Tek dosyalık Windows x64 sürümü hazırlandı. Lisans metinleri EXE içine eklendi.

## 0.2.0 · Adalar Plus’ın ilk genel sürümü

Temel sürüm [mestretero/ADALAR@7ebd707](https://github.com/mestretero/ADALAR/commit/7ebd7076319cec10ef15e4d0424a172ee9ee9c83).

### Eklendi

- Windows 11’de görünür bildirim alanını izleyen dinamik sağ şerit ve EarTrumpet düğmesi.
- EA app ve Steam ana pencerelerini çift tıklamayla açma.
- İsteğe bağlı BatteryHub dosya bağlantısı, düşük pil, şarj, uyku ve bağlantı durumları.
- Bağımsız sabitleme ve pencere üstüne yerleşme seçenekleri.
- Aurora, Keten, Piksel, Bakır, Yılbaşı ve Pixel 8-bit temaları.
- Türkçe kullanıcı, entegrasyon ve geliştirici rehberleri. Windows görev çubuğunu geri çağıran yardımcı komut dosyası.

### Değişti

- Dock vurgusu gövde sınırlarında kalır. Önizleme konumu ölçeği ve simge genişliğini hesaba katar.
- Sabit modda çalışma alanı tercihe göre ayarlanır. Hoparlöre basıldığında EarTrumpet’in kendi animasyonu için alan hazırlanır.
- Pil dosyası eski veya geçersiz olduğunda güncel olmayan yüzde gizlenir.

### Bilinen sınırlar

Windows 11 tepsi keşfi Explorer’ın erişilebilirlik ağacına bağlıdır. İsim eşleştirmesi, yerelleştirme ve sürücü farkları sonuçları değiştirebilir. Özgün Windows 10 tepsi menüsü ayrı çalışır. Özgün ADALAR ile aynı kullanıcı ayarları paylaşılır. Windows x64 paketi dijital olarak imzalanmamıştır.
