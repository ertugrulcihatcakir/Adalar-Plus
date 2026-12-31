# Birlikte çalışan uygulamalar

[Adalar Plus’a dön](../README.md) · [Sorun giderme](KULLANIM.md)

Adalar Plus haricî DLL yükleyen bir eklenti yöneticisi kullanmaz. Her bağlantı ayrı bir mekanizmaya dayanır. Pil göstergeleri yerel bir dosya okur, ses düğmesi Windows erişilebilirlik arayüzünü kullanır, dönüştürme araçları ilgili dosya işlemi sırasında çağrılır.

## BatteryHub

**Amaç** — Sol adada fare ve klavye pilini göstermek. Adalar Plus ölçümü kendisi üretmez. BatteryHub’ın aygıtı tanıması gerekir.

Aynı adı kullanan farklı Windows uygulamaları vardır. Bu projede sınanan kurulum BatteryHub 1.1.5, AJAZZ AJ159 APEX ve AULA kablosuz klavyeydi. Donanım desteği her modelde aynı değildir. [BatteryHub’da kullanılan durum JSON’una bir örnek](https://github.com/ekmope/BatteryHub/blob/main/src/status_json.cpp) ve [ilgili sürümler](https://github.com/ekmope/BatteryHub/releases) mevcuttur. Bu bağlantıdaki her sürümün aynı konuma veri yazdığı doğrulanmadı. Uyum ölçütü aşağıdaki dosya ve alanlardır.

### 1. Durum dosyasını kontrol edin

BatteryHub’ı çalıştırıp cihazlarınızın orada göründüğünü doğrulayın. PowerShell’de aşağıdaki komut yalnızca gerekli alanları gösterir.

```powershell
$status = Join-Path $env:LOCALAPPDATA 'WirelessBattery\status.json'
Get-Item -LiteralPath $status | Select-Object LastWriteTime, Length
(Get-Content -LiteralPath $status -Raw -Encoding UTF8 | ConvertFrom-Json).devices |
    Select-Object kind, percent, live, connected, charging, asleep, low
```

Dosya yoksa uygulamanın adı tek başına uyumluluk sağlamaz. BatteryHub’ın durum dışa aktarımını ve sürümünü kontrol edin. Dosya güncelse Adalar Plus otomatik algılar. Kaynak dosyayı elle değiştirmeniz gerekmez.

### 2. İsteğe bağlı otomatik başlatma

Adalar Plus açılırken güncel veri yoksa BatteryHub’ı da başlatabilir. Bunun için aşağıdaki betikte **kendi kurulum yolunuzu** yazın. Sadece güvendiğiniz yerel BatteryHub kurulumunu seçin. Dosyaya yazılan program mevcut kullanıcı hesabınızla çalıştırılır.

```powershell
$exe = 'C:\Program Files\BatteryHub\BatteryHub.exe'
if (!(Test-Path -LiteralPath $exe -PathType Leaf)) { throw 'BatteryHub.exe yolunu kontrol edin.' }
$dir = Join-Path $env:LOCALAPPDATA 'Adalar'
New-Item -ItemType Directory -Force -Path $dir | Out-Null
[IO.File]::WriteAllText((Join-Path $dir 'BatteryHub.txt'), $exe, [Text.UTF8Encoding]::new($false))
```

Ardından Adalar Plus’ı kapatıp açın. `BatteryHub.txt` tek satırlık UTF-8 metindir. Tam yolu tırnaksız, ek komut satırı parametresi olmadan içerir. Güncel, okunabilir durum dosyası varsa ikinci bir başlatma denenmez. Bu seçenek bir gözetim servisi kurmaz. BatteryHub sonradan kapanırsa elle açabilirsiniz.

Otomatik başlatmayı kaldırmak için yalnızca `%LOCALAPPDATA%\Adalar\BatteryHub.txt` dosyasını yeniden adlandırın ve Adalar Plus’ı yeniden başlatın. BatteryHub kendi kendine çalışıyorsa pil okuma devam eder.

### 3. Dosya biçimi ve gösterge anlamları

Aşağıdaki veriler örnektir. Gerçek cihaz kimlikleri gerekli değildir.

```json
{
  "devices": [
    {"kind":"mouse","percent":48,"live":true,"connected":true,"charging":false,"asleep":false,"low":false},
    {"kind":"keyboard","percent":100,"live":true,"connected":true,"charging":true,"asleep":false,"low":false}
  ]
}
```

| Gösterge | Açıklama |
| --- | --- |
| Yüzde | İlk `mouse` ve ilk `keyboard` kaydındaki 0–100 arası tam sayı, `live` doğru olmalı |
| Şimşek | `charging` doğru |
| Düşük pil rengi | `low` doğru veya yüzde 15 ve altında |
| Zz | `asleep` doğru |
| × | Bağlantı kesilmiş ya da ilgili cihaz kaydı yok |
| – | Okuma geçersiz, güncel değil veya veri henüz yok |

[Okuyucu](../src/sensors.rs) normalde yaklaşık 3 saniyede bir, performans modunda 6 saniyede bir çalışır. Oyun sırasında denetim seyrekleşir. Bir MiB üzerindeki, 180 saniyeden eski veya bozuk dosyaları kullanmaz. BatteryHub moduna geçildiğinde aynı oturumda kulaklık ve klavye için doğrudan USB sorgusu kesilir. Uygulama başlatılırken yapılandırma ve durum dosyası yoksa özgün ADALAR’ın desteklediği alıcılar kullanılır. Bu durumda ilk simge kulaklık olabilir. GPU sıcaklığı bağımsızdır.

## EarTrumpet

1. [EarTrumpet projesinden](https://github.com/File-New-Project/EarTrumpet) veya [projenin sitesinden](https://eartrumpet.app/) kurup çalıştırın.
2. Windows görev çubuğu ayarlarında EarTrumpet simgesini görünür bildirim alanına alın. Gerekirse önce Adalar Plus’ı kapatın.
3. Adalar Plus’ı açın. Sağ adadaki **hoparlör** EarTrumpet’i, **ok** yerleşik ses panelini çağırır. Saat takvimi açar.

Windows UI Automation içinde `NotifyItemIcon` düğmesi ve EarTrumpet ile başlayan erişilebilir ad aranır. Çağrı başarısız olursa yerleşik panel açılır. Windows başarılı çağrı bildirdiği halde EarTrumpet pencere göstermiyorsa oku kullanın. Ayrı bir EarTrumpet simgesinin eksik görünmesi normaldir. Hoparlör aynı işlevi üstlenir.

Pencerelerin üzerine yerleşme modunda ses mikseri açılmadan hemen önce çalışma alanı kısa süreli ayarlanır. Böylece panelin kendi animasyonu ile sonradan yapılan konum değişikliğinin çakışması azaltılır. DPI, birden fazla ekran veya farklı EarTrumpet sürümleri konumu etkileyebilir.

## Windows 11 bildirim alanı

[Sağ panel kodu](../src/pinned.rs) Explorer’ın sunduğu görünür tepsi düğmelerini yaklaşık 1,5 saniyede bir okur. Kapalı uygulamaları kayıt defterinden tek başına listelemez. Simgeleri `HKCU\Control Panel\NotifyIconSettings` içindeki önbellekle eşleştirir. Ad veya simge eşleşmesi bulunamadığında ilk harf gösterilebilir. Aynı adı kullanan birden fazla uygulama yanlış eşleşebilir.

- **Tek tık** Windows’un ilgili düğmesine erişilebilirlik çağrısı gönderir.
- **EA app** çift tıklamada `shell:AppsFolder\ElectronicArts.EADesktop` üzerinden açılır.
- **Steam** çift tıklamada `steam://open/main` bağlantısını çağırır. Steam’in kurulu olması ve protokolü kaydetmiş olması gerekir.
- Discord, NVIDIA, Windows Güvenliği ve diğer görünür düğmelerin davranışı ilgili uygulamaya bağlıdır. Adalar, görünür simgeye sağ tıklandığında Windows UI Automation üzerinden uygulamanın kendi menüsünü ister. Uygulama veya Explorer bu işlemi desteklemiyorsa menü açılmayabilir.
- Windows 10’dan devralınan ok menüsü farklı bir yöntem kullanır. Windows 11’de boş veya eksik olabilir. Ana şeritteki simgelerden bağımsızdır.

## Dönüştürme ve donanım

| Bileşen | Ne zaman gerekir? | Kontrol |
| --- | --- | --- |
| [FFmpeg](https://ffmpeg.org/download.html) | Desteklenen ses ve video dönüşümleri | PowerShell’de `Get-Command ffmpeg.exe` bir yol döndürmeli. PATH değiştiyse uygulamayı yeniden açın. |
| Microsoft Office masaüstü | Word, Excel ve PowerPoint belgelerini PDF’ye dönüştürme | İlgili Office uygulamasının kurulu ve çalışıyor olması gerekir. Önizleme ve PDF dönüşümü ayrı işlemlerdir. |
| DDC/CI destekli monitör | Monitör girişini değiştirme ve konsol modu | Monitör menüsünden DDC/CI ve bağlantı desteğini kontrol edin. |
| GPU sürücüsü | Sıcaklık ölçümü | Sürücü sensör değeri döndürmezse çizgi görünür. |

Bu bileşenlerden hiçbiri temel dock, saat veya tema seçimi için zorunlu değildir.
