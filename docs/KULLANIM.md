# Kullanım ve sorun giderme

[Başlangıç](../README.md) · [Entegrasyonlar](ENTEGRASYONLAR.md) · [Geliştirme](GELISTIRME.md)

## İlk beş dakika

1. Başlat simgesini sağ tıklayın. Temaya göre bu simge dört kare, çam ağacı veya piksel figürü şeklinde olabilir.
2. **Boyut, renk ve stil** bölümünden tema seçin. Boyut tüm arayüzü, kalınlık ada yüksekliğini, büyüme imleç tepkisini, doluluk ise saydamlığı etkiler.
3. Simgeyi sağ tıklayarak bir uygulamayı dock’a sabitleyin. Sürükleyerek sırasını değiştirin. Programın açık pencerelerini görmek için imleci simgenin üzerinde bekletin.
4. Büyütülmüş pencerenin altında ayrı alan istiyorsanız **Adaları sabit tut** açıkken **Pencerelerin üzerinde göster** seçimini kaldırın. Alttaki bir web düğmesi adanın arkasında kalıyorsa da bu ayarı kullanın.
5. Hoparlör, ok ve saat düğmelerini deneyin. Sağ şeritte istediğiniz bir uygulama görünmüyorsa Windows’un kendi bildirim alanında görünür olduğundan emin olun.

## Dosya, medya ve bildirimler

**Arama.** `Alt + Boşluk` ile uygulama veya dosya adı yazın. Hesap için `125 * 4`, kur dönüşümü için `10 USD` deneyin. İlk tarama tamamlanmadan bazı dosyalar bulunamayabilir. Kur verisi güncel değilse son indirilen tarihi kontrol edin.

**Dosya rafı.** Dosya ya da klasörü adaya sürükleyin. Raf kaynak yolunu saklar. Kaynağı taşımanız veya silmeniz durumunda yol geçersiz olabilir. Raftan başka bir konuma sürükleme kopyalama amaçlıdır. Dönüştürme işlemleri için önce bir kopyayla deneyin.

**Önizleme.** Gezgin’de dosyayı seçip Boşluk tuşuna basın. Dosya türüne göre resim, PDF, metin, Office belgesi, medya veya desteklenen 3B biçimler önizlenebilir. Şifrelenmiş belgeler, sistemde bulunmayan kodekler ve büyük dosyalar sonucu etkiler.

**Medya.** Windows medya oturumu sağlayan uygulamalar parça ve oynatma bilgisi paylaşabilir. Yeterli yatay alan yoksa müzik adası gösterilmeyebilir. Dock simgesinin üzerinde tekerleği çevirmek ilgili oturumun sesini etkiler.

**Bildirimler.** Başlat simgesinin sağ tık menüsündeki **Bildirimler bizden** seçeneği özel kartları denetler. Okunabilen Windows bildirimleri kendi kartlarında gösterilir. Sorun yaşarsanız bu seçeneği kapatıp Windows bildirimlerini kullanın.

**Telefon.** Bilgisayar ve telefonu aynı güvenilir özel ağa bağlayın. Başlat menüsünden **Telefondan al** seçeneğini açıp karekodu telefonla okutun. Gönderim için raftan paylaşılacak dosyaları seçin. İşiniz bittiğinde paneli kapatın. Paylaşım adresini veya karekodu herkese açık bir hata raporuna eklemeyin.

## Veriler ve izinler

| Yer veya özellik | İçerik ve davranış |
| --- | --- |
| `%LOCALAPPDATA%\Adalar` | Disk başına dosya adı dizinleri, varsa `hata.txt` ve isteğe bağlı `BatteryHub.txt` |
| `HKCU\Software\Adalar` | Görünüm, sabitler, gruplar, raf yolları, kullanım bilgileri, pencere modu ve kur önbelleği |
| Windows oturum açma ayarı | Otomatik başlangıç seçilirse kullanıcı hesabının başlangıç kaydı güncellenir. Uygulamayı taşımadan önce kapatın. |
| `%LOCALAPPDATA%\WirelessBattery\status.json` | BatteryHub’ın yönettiği durum dosyası okunur. Bu dizin Adalar Plus’a ait değildir. |
| Klavye ve pano | Küresel kısayol kancası ve metin panosu dinleyicisi kullanılır. Uygulama kendi pano geçmişini bellekte tutar. Hariç tutma işaretleri ve bazı şifre yöneticileri denetlenir. Her hassas metnin filtreleneceği varsayılmamalıdır. |
| Windows kabuğu | Görev çubuğu görünürlüğü, çalışma alanı, uygulama pencereleri, ses oturumları ve bildirim alanıyla etkileşim kurulur. Eski tepsi kodu Explorer araç çubuğu kayıtlarını işlem belleğinden okuyabilir. |
| Ağ | Kur modülü [TCMB XML dosyasını](https://www.tcmb.gov.tr/kurlar/today.xml) HTTPS üzerinden ister. Telefon paylaşımı açıkken özel IPv4 adresinde geçici HTTP dinleyicisi çalışır. Aktarım şifrelenmez. |
| Haricî araçlar | Office dönüşümleri PowerShell ve kurulu Office’i, bazı medya işlemleri PATH üzerinde bulunan FFmpeg’i kullanır. Ayrı programların kendi ağ ve gizlilik davranışları vardır. |

Görev Yöneticisi’nin **Ayrıntılar** sekmesinde `adalar.exe` adını arayın. Ana programın yanında `--bekci` görev çubuğunu geri getirmek için bekler. Tarama, telefon, dönüştürme, PDF, medya veya 3B işlemleri sırasında ek süreçler görülebilir. Bellek kullanımı ekran sayısı, simgeler ve önizlemelerle değişir.

## Sorun giderme

| Belirti | Önce kontrol edin |
| --- | --- |
| Uygulama açılmıyor | Aynı kullanıcı hesabında başka bir ADALAR örneği olabilir. Görev Yöneticisi’ni ve varsa `hata.txt` dosyasını kontrol edin. |
| Simgeler kayboluyor | Sabit görünümü açın. Tam ekran algılanan pencereler yine gizlenmeye neden olabilir. |
| Fare yerine kulaklık var | BatteryHub verisi algılanmamış olabilir. [Dosya kontrolünü](ENTEGRASYONLAR.md#batteryhub) uygulayın. |
| EA veya Steam tepki vermiyor | Uygulamanın kendi tepsi düğmesini kontrol edin. Erişilebilir ad yerelleştirmeyle değişebilir. Çift tık için varsayılan kimlik veya protokol gerekir. |
| Hoparlör başka bir panel açıyor | EarTrumpet çalışmıyorsa veya düğmesi gizliyse yerleşik panel açılır. |
| Eksik simge veya yanlış görsel | Windows tepsi önbelleği ve erişilebilir adlar uyuşmayabilir. Uygulamayı tepsiden kapatıp açmayı deneyin. |
| Bildirim veya kısayol çakışıyor | İlgili ayarı kapatın. Aynı kısayolu kullanan diğer başlatıcıları kontrol edin. |
| Telefon bağlanamıyor | Özel ağ, aynı alt ağ ve istemci yalıtımı ayarlarını kontrol edin. Güvenlik duvarını tümüyle kapatmayın. |

## Kurtarma ve kaldırma

1. Otomatik başlangıç açıksa **PC açılınca adalar gelsin** seçimini kaldırın.
2. Başlat simgesine sağ tıklayın ve **Adaları kapat** seçeneğini kullanın. Yalnızca ana süreç kapanmışsa bekçi normalde Windows çubuğunu geri yükler.
3. Çubuk dönmezse `adalar.exe` ile aynı dizindeki kurtarma dosyasını çalıştırın veya o klasörde `.\adalar.exe --geri` komutunu verin. Çalışan ana süreç çubuğu tekrar gizleyebileceği için önce çıkış yapın.
4. Gerekirse `Ctrl + Shift + Esc` ile Görev Yöneticisi’ni açın ve **Windows Gezgini → Yeniden başlat** seçeneğini kullanın.
5. Taşınabilir program klasörünü kaldırabilirsiniz. Ayarları da temizlemek isterseniz önce yukarıdaki Adalar klasörünü ve kayıt anahtarını yedekleyin. Özgün ADALAR aynı alanları kullandığı için iki sürümün ayarları da etkilenir. BatteryHub ve EarTrumpet ayrıca yönetilir.
