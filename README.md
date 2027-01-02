<img src="gorseller/adalar.png" width="96" alt="Adalar">

# Adalar

**Windows 11 için Türkçe, yüzen görev çubuğu** · Rust · Windows x64 · [MIT](LICENSE)

Adalar çalışırken Windows görev çubuğunu gizler. Soldan çevre birimlerinin piline ve ekran kartı sıcaklığına bakabilir, ortadan uygulama değiştirebilir, sağdan ses mikserini ve takvimi açabilirsiniz. Programdan çıktığınızda Windows görev çubuğu geri gelir.

**[Windows sürümleri](https://github.com/ertugrulcihatcakir/Adalar-Plus/releases) · [Kurulum](#kurulum) · [Entegrasyonlar](docs/ENTEGRASYONLAR.md) · [Sorun giderme](docs/KULLANIM.md) · [Kaynak koddan derleme](docs/GELISTIRME.md)**

> **Projenin kökeni**
>
> Bu depo, [mestretero/ADALAR](https://github.com/mestretero/ADALAR) projesinin [7ebd707](https://github.com/mestretero/ADALAR/tree/7ebd7076319cec10ef15e4d0424a172ee9ee9c83) sürümünden çatallanmıştır. Yüzen adalar fikri, temel Rust kodu ve ilk dört tema mestretero’ya aittir. Adalar, [ertugrulcihatcakir](https://github.com/ertugrulcihatcakir) tarafından sürdürülen bağımsız bir türevdir. Özgün Git geçmişi ve telif bildirimi korunmuştur.

**[Windows 11 x64 için indir](https://github.com/ertugrulcihatcakir/Adalar-Plus/releases/latest)** · [Sürüm notları](CHANGELOG.md) · [Ayarları keşfedin](docs/KULLANIM.md#adalar-ayarları)

## v0.9.1 · İmzalı güncelleme paketleri

Windows 11 x64 için [adalar.exe dosyasını indir](https://github.com/ertugrulcihatcakir/Adalar-Plus/releases/download/v0.9.1/adalar.exe). Önceki sürümden geçiş için eski uygulamayı kapatın. Bu sürümden itibaren **Ayarlar → Araçlar → Sistem** bölümünden yeni sürümleri denetleyebilir ve kurabilirsiniz. [İmza ve kurulum bilgileri](docs/KULLANIM.md#github-sürümleri) · [Özellik listesi](docs/KONTROL-LISTESI.md)

## Uygulama içinden görüntüler

Görselleri tam boy açmak için üzerlerine tıklayın. Önizlemeler TAMGA v0.7.0’ın kendi arayüz koduyla oluşturuldu. Klasör ve donanım değerleri örnektir.

| Görünüm · Liquid Glass | Genel · Telefon aktarım klasörü |
| :---: | :---: |
| [![Tema, şekil, renk ve boyut ayarları](gorseller/tamga-gorunum.png)](gorseller/tamga-gorunum.png) | [![Başlangıç, bildirim ve kayıt klasörü seçenekleri](gorseller/tamga-genel.png)](gorseller/tamga-genel.png) |
| **Masaüstü · Yılbaşı teması** | **Ek özellikler · Performans modu** |
| [![Panda ve masaüstünde kar seçimi](gorseller/tamga-masaustu.png)](gorseller/tamga-masaustu.png) | [![Ağ hızı, mikrofon, düşük pil uyarısı ve performans ayarları](gorseller/tamga-ek-ozellikler.png)](gorseller/tamga-ek-ozellikler.png) |
| **Donanım · Sensör seçimi** | **Donanım paneli · Ölçüm grafikleri** |
| [![Sol adada ve panelde gösterilecek sensörler](gorseller/tamga-sensorler.png)](gorseller/tamga-sensorler.png) | <a href="gorseller/tamga-donanim.png"><img src="gorseller/tamga-donanim.png" width="320" alt="GPU, CPU, RAM, SSD ve fan ölçümleri"></a> |

## Adalar v0.8.0 ile gelenler

- **Adalar Ayarları → Masaüstü → Kar yağışı · Kare hızı** bölümünden 30, 60, 120 FPS veya Otomatik seçilebilir. Varsayılan 60 FPS’dir. Otomatik, ana monitörün yenileme hızını hedefler.
- Kar tanelerinin konumları toplu güncellenir. Aynı pikselde kalan taneler için işlem yapılmaz. Masaüstü tamamen kapandığında efektler durur.
- Performans modu açıkken masaüstü dostu daha seyrek çizilir. Karın kare hızı ayrı ayarlanır.
- Sekiz masaüstü dostunun renkleri ve aksesuarları 11 temaya uyum sağlar. Seçilen dostun büyük önizlemesi Masaüstü ayarlarında görünür.

**Hangi ayarı seçmeliyim?** İşlemci yükünü azaltmak için 30 FPS, günlük kullanım için 60 FPS seçin. Yüksek yenileme hızlı bir ekranda 120 FPS veya Otomatik seçeneğini deneyebilirsiniz. Gerçek kare hızı sistem yüküne ve ekranınıza bağlıdır.

## Adalar adıyla devam ediyoruz

v0.9.0 ile uygulamanın adı **Adalar**, çalıştırılabilir dosyası **adalar.exe** oldu. Mevcut tema, sensör, oyun ve masaüstü ayarları korunur. GitHub adresi ve kullanıcı verilerinin konumu değişmedi.

**Eski sürümden geçiş** · Önceki sürümü kapatın, yeni dosyayı kalıcı bir klasöre kaydedin ve kısayollarınızı güncelleyin. Windows ile otomatik başlatmayı kullanıyorsanız Adalar Ayarları → Genel bölümünden bu seçeneği kapatıp yeniden açın.

**Telefondan al** ekranındaki **Değiştir** düğmesiyle dosyaların kaydedileceği klasörü seçin. Aynı ayara **Adalar Ayarları → Genel** bölümünden de ulaşabilirsiniz. Seçim sonraki aktarımlar için saklanır. Önceki dosyalar taşınmaz.

## Ayarlar ve ek özellikler

Başlat menüsündeki dişli **Adalar Ayarları**’nı açar. Genel, Görünüm, Masaüstü, Donanım, Oyun, Ses ve ekran, Ek özellikler sekmelerinden tercihlerinizi değiştirebilirsiniz. Windows ayarlarına **Genel** sekmesinden ulaşabilirsiniz.

| Özellik | Nasıl kullanılır? |
| --- | --- |
| Ağ hızı | Sol adadaki ↓ ve ↑ değerleri fiziksel ağ kartlarının toplam indirme ve yükleme hızını gösterir. Yerel ağ trafiği de dahildir. |
| Mikrofon | Sol adadaki mikrofona tıklayarak Windows’un varsayılan kayıt aygıtını sessize alın veya yeniden açın. |
| Pil uyarısı | Şarjda olmayan desteklenen cihazlarda pil %15 veya altına indiğinde uyarı alın. |
| Dynamic Island | Şarkı değiştiğinde veya BatteryHub’daki fare ya da klavye yeniden bağlandığında kısa bir bildirim görün. |
| Performans modu | Ağ ve sensör ölçüm aralığını 3 saniyeden 6 saniyeye çıkarın. Masaüstü dostu daha seyrek çizilir. Karın kare hızını ayrıca seçebilirsiniz. |

Bu beş seçeneği **[Ek özellikler](docs/KULLANIM.md#ek-özellikler)** bölümünden ayrı ayrı açıp kapatabilirsiniz. Sağdaki uygulama simgelerine sağ tıklayarak desteklenen uygulamaların kendi menülerini açabilirsiniz. Hoparlöre sağ tıklamak EarTrumpet menüsünü çağırır.

## Donanım paneli ve oyun modu

Sol adada pil simgelerinin yanındaki donanım göstergesinin üzerinde bekleyin veya sol adaya sağ tıklayın. **Donanım** panelinde bir satır seçerek o değeri çubuğa taşıyın. **Düzenle** ile kullanmadığınız satırları gizleyin. Sensör yoksa **Veri yok** görünür.

**Başlat simgesine sağ tık → Otomatik oyun modu** varsayılan olarak açıktır. Öndeki oyun tanındığında o ekrandaki adalar gizlenir. Alt+Tab ile normal bir pencereye döndüğünüzde önceki görünüm geri gelir. Tanınmayan pencereli bir oyun için dock simgesine sağ tıklayıp **Oyun olarak tanı** seçeneğini açabilirsiniz.

[Hangi ölçümler kullanılabilir ve oyunlar nasıl algılanır?](docs/KULLANIM.md#donanım-paneli)

## Masaüstü arkadaşları ve kar

Petlerin renkleri ve aksesuarları seçili temaya uyum sağlar. Ayarlar → Masaüstü bölümünde seçim yaparken simgeleri ve seçili petin büyük önizlemesini görebilirsiniz.

![On bir temada sekiz masaüstü dostu](gorseller/pet-temalari.png)

**Başlat simgesine sağ tık → Boyut, renk ve stil** yolunu izleyin. Kedi, köpek, tavşan, tilki, panda, penguen, civciv veya kurbağa seçin. **Petsiz** hayvanı gizler. **Masaüstünde kar** seçeneği bağımsızdır. İlk açılışta köpek ve kar etkindir. Seçimler mevcut görünüm ayarlarıyla birlikte kaydedilir.

![Üst sırada kedi, köpek, tavşan ve tilki. Alt sırada panda, penguen, civciv ve kurbağa.](gorseller/petler.png)

Seçtiğiniz hayvan adaların üstünde yürür veya zıplar, kenarda döner ve göz kırpar. Kar taneleri farklı hızlarda süzülür. Efekt katmanı fare tıklamalarını geçirir. Ana monitörde uygulama pencerelerinin arkasında çalışır. Pencereler ekranı tamamen kapladığında çizim durur ve efektler için ayrılan yüzeyler serbest bırakılır. Masaüstü yeniden görünür olduğunda hareket geçen süreye göre devam eder.

## Adalar hangi özellikleri sunuyor?

| Alan | Nasıl çalışır? |
| --- | --- |
| Kablosuz cihazlar | BatteryHub verisi varsa fare ve klavyenin yüzdesi, şarjı, uyku ve bağlantı durumu gösterilir. Pil verisi olmadan da uygulama çalışır. |
| Sağ panel | Windows 11 bildirim alanında görünen uygulamalar yaklaşık 1,5 saniyede bir kontrol edilir. Liste değişince panel genişliği güncellenir. |
| Ses | Hoparlör EarTrumpet’i çağırır. Windows düğmeyi sunmazsa yerleşik panel açılır. Ok her zaman yerleşik menüyü açar. |
| EA ve Steam | Görünür tepsi simgesine çift tıklamak EA uygulamasının veya Steam’in ana penceresini çağırır. |
| Pencere düzeni | Panelleri sabitleyebilir, onlara ayrı alan ayırabilir veya büyütülmüş pencerelerin üzerinde tutabilirsiniz. |
| Dock | Üzerine gelinen simgenin vurgu alanı dock içinde kalır. Önizleme konumu simgenin büyümesini ve ekran ölçeğini izler. |
| Görünüm | Dört özgün temaya yedi tasarım eklendi. Saat, pil göstergeleri, çerçeveler ve bazı Başlat simgeleri temaya göre değişir. |

## Kurulum

1. **[Windows 11 x64 sürümlerini aç](https://github.com/ertugrulcihatcakir/Adalar-Plus/releases/latest)** veya [Sürümler](https://github.com/ertugrulcihatcakir/Adalar-Plus/releases) sayfasından Windows x64 paketini seçin. GitHub’ın otomatik oluşturduğu **Source code** arşivleri kaynak kod içerir. Derlemek için [geliştirme rehberini](docs/GELISTIRME.md) izleyin.
2. Windows yayıncı sertifikası bulunmayan EXE dosyasını kalıcı bir klasöre kaydedin. Kurulum gerekmez. Lisansları görmek için aynı klasörde PowerShell üzerinden `.\adalar.exe --lisans` çalıştırın. Önceki sürüm açıksa önce kendi menüsünden kapatın. Sürümler aynı ayarları ve tek örnek denetimini paylaşır.
3. `adalar.exe` dosyasını normal kullanıcı hesabınızla açın. Görev çubuğu gizlenir. İlk dosya dizini oluşturulurken disk etkinliği artabilir.
4. Başlat menüsündeki dişliye tıklayın. **Görünüm** bölümünden tema seçin. Otomatik başlangıç için **Genel → Windows açıldığında başlat** seçeneğini etkinleştirin.

**Kapatma ve kurtarma** — Başlat simgesine sağ tıklayıp **Adalar’ı kapat** seçeneğini kullanın. Uygulama kapandığı halde çubuk görünmezse depodaki `Gorev-Cubugunu-Geri-Getir.cmd` dosyasını veya aynı klasörde PowerShell’den `.\adalar.exe --geri` komutunu çalıştırın. [Diğer kurtarma adımları](docs/KULLANIM.md#kurtarma-ve-kaldırma).

## Masaüstünü ayarlama

| Adaları sabit tut | Pencerelerin üzerinde göster | Sonuç |
| --- | --- | --- |
| Açık | Açık | Büyütülmüş Chrome gibi pencereler ekranın altına kadar iner. Adalar içeriğin üstünde kalır ve alttaki düğmeleri örtebilir. |
| Açık | Kapalı | Büyütülmüş pencerelerin altında adalar için boşluk bırakılır. |
| Kapalı | Her iki değer | Pencere adalarla kesiştiğinde otomatik gizleme devreye girer. Fareyi ekranın alt kenarına götürün. |

Tam ekran algılanan oyun ve videolarda adalar geri çekilir. Yeni profilde ilk iki seçenek açıktır. Mevcut profillerde kayıtlı seçimler kullanılır.

## Temalar

![Altı yeni tema için pil göstergeleri, saat ve Başlat düğmesi](gorseller/temalar-plus.png)

*Önizleme uygulamanın kendi çizim koduyla ve örnek değerlerle üretildi. Soldan sağa göstergeler, saat ve Başlat simgesi görülüyor. Tam masaüstü düzeninde Başlat düğmesi ortadaki dock’ta bulunur.*

Başlat simgesine sağ tıklayın ve **Boyut, renk ve stil** menüsünü açın. İkinci ve üçüncü satırdaki tasarımlar köşe, vurgu ve doluluk ayarlarını da seçer. Sonrasında bunları değiştirebilirsiniz.

| Satır | Seçenekler |
| --- | --- |
| 1 | **Koyu**, **Açık**, yarı saydam **Cam**, duvar kâğıdından renk alan **Duvar** |
| 2 | **Aurora** · turkuaz halkalar, **Keten** · krem zemin, **Piksel** · bölümlü çubuklar, **Bakır** · kadranlar |
| 3 | **Yılbaşı** · ışık dizisi ve çam ağacı, **Pixel 8-bit** · piksel saat, özel cihaz simgeleri ve retro Başlat düğmesi, **Liquid Glass** · cam kapsüller ve parlak kenarlar |

**Liquid Glass** duvar kâğıdının 96 × 96 piksellik bulanık bir kopyasını saydam zeminle birleştirir. Pencere içeriğini kaydetmez veya canlı bulanıklaştırmaz. Başlangıç doluluğu %52, menülerin minimum doluluğu %82 olarak ayarlanmıştır.

![Liquid Glass önizlemesi](gorseller/liquid-glass.png)

## Birlikte çalışan uygulamalar

Aşağıdaki yazılımlar isteğe bağlıdır. Ayrı kurulur ve kendi lisanslarına tabidir. Adalar bunların çalıştırılabilir dosyalarını içermez.

| Yazılım | Kullanım |
| --- | --- |
| [BatteryHub](docs/ENTEGRASYONLAR.md#batteryhub) | Uyumlu sürümün ürettiği yerel JSON üzerinden fare ve klavye pili |
| [EarTrumpet](https://github.com/File-New-Project/EarTrumpet) | Çıkış aygıtları ve uygulama bazında ses denetimi |
| [Steam](https://store.steampowered.com/about/) ve [EA app](https://www.ea.com/ea-app) | Bildirim alanından ana pencereye geçiş |
| [FFmpeg](https://ffmpeg.org/download.html) ve Microsoft Office | Desteklenen medya dönüşümleri ve Office belgelerini PDF olarak dışa aktarma |

[BatteryHub yolunu tanımlama, örnek JSON, EarTrumpet ayarları ve uyumluluk tablosu →](docs/ENTEGRASYONLAR.md)

## Özgün ADALAR’dan gelen özellikler

- Uygulama sabitleme, sürükleyerek sıralama, pencere önizlemeleri ve çoklu ekran desteği.
- Başlat, takvim, medya denetimleri, bildirim kartları ve ses aygıtı seçimi.
- Uygulama ve dosya araması, hesap makinesi, TCMB kurları, pano geçmişi ve renk seçici.
- Dosya rafı, İndirilenler, dosya önizlemeleri, dönüştürme ve yerel ağ üzerinden telefonla dosya aktarımı.
- Uyumlu monitörlerde DDC/CI ile kaynak değiştirme ve konsol modu.

## Kısayollar

| Tuş veya hareket | İşlev |
| --- | --- |
| `Win` veya `Ctrl + Esc` | Başlat menüsü |
| `Alt + Boşluk` | Arama, hesap, döviz ve pano |
| `Win + Shift + C` | Ekrandan renk seçme |
| Gezgin’de `Boşluk` | Seçili dosyayı önizleme |
| `Esc` | Açık paneli kapatma |
| Ada üzerinde `Ctrl + tekerlek` | Boyutu değiştirme |
| Dock simgesinde tekerlek veya orta tık | Uygulamanın sesini değiştirme veya susturma |

## Gizlilik ve sınırlar

Adalar kısayolları, pano değişikliklerini, açık pencereleri ve bildirim alanını izler. Arama için yerel dosya adlarını dizine ekler. Telefon aktarımı açıkken özel ağda geçici bir HTTPS sunucusu çalışır. Telefonda sertifikanın SHA-256 parmak izini bilgisayardakiyle karşılaştırın. Ortak ağlarda bu özelliği kullanmayın. [Veri konumları ve çalışma biçimi](docs/KULLANIM.md#veriler-ve-izinler).

Windows 11 x64 üzerinde denendi. Windows sürümü, sistem dili, DPI, donanım ve sürücüler sonucu etkileyebilir. Özellikle görünür tepsi simgeleri Explorer’ın sunduğu düğmelere bağlıdır. Tüm uygulamalarda sağ tık menüsü veya çift tıklama desteği yoktur.

## Katkı ve lisans

[Katkı rehberi](CONTRIBUTING.md) · [Değişiklikler](CHANGELOG.md) · [Teknik yapı](docs/GELISTIRME.md) · [Lisans ve teşekkürler](NOTICE.md)

[MIT lisansı](LICENSE) kapsamında dağıtılır. Özgün ADALAR için **mestretero**’ya teşekkürler. Bu fork, adı geçen uygulamaların veya özgün proje sahibinin resmî sürümü değildir.
