# Sürüm Notları

## 0.3.0

İnceleme raporundaki güvenlik, veri kaybı ve tutarlılık bulguları giderildi.

### Düzeltmeler

- **Paylaşılan veri klasörleri:** `%LOCALAPPDATA%\Microsoft`, `%APPDATA%\Adobe`
  gibi yayıncıya/Windows'a ait klasörler artık kalıntı olarak önerilmez; yayıncı
  eşleşmesi başka kurulu ürünlerle paylaşılıyorsa hiç kullanılmaz.
- **Yayıncı adı ayrıştırma:** "Incredible" veya "Pinnacle" gibi adlar artık
  `Inc`/`Ltd` sonekleri temizlenirken bozulmaz.
- **Steam:** `steam://uninstall/...` bağlantısına izin verilir; diğer özel
  protokoller (`file:`, `javascript:`, `ms-settings:`) reddedilir.
- **MSI dönüşümü:** Yalnızca bağımsız `/i` anahtarı `/X` olur; kurulum yolu
  içindeki eğik çizgiler bozulmaz.
- **Windows özellikleri/güncellemeleri:** Çıkış kodları denetlenir; güncelleme
  kaldırma önce DISM/`Remove-WindowsPackage`, gerekirse `wusa.exe` ile yapılır.
- **Güvenlik duvarı kuralları:** Artık gerçekten silinir ve yedeği karantinaya
  yazılır; sessizce "kaldırıldı" sayılmaz.
- **Sessiz anahtar algılama:** `C:/Setup/...` gibi yollar `/s` anahtarı sanılmaz.
- **Kısayollar:** Ad eşleşmesine dayalı kısayollar orta güvenle gelir ve
  otomatik seçilmez.
- **Toplu kaldırma:** Tek uygulama üzerinden yürür, ilerleme gösterir ve
  uygulamalar arasında iptal edilebilir.
- **Güncelleme:** Mimari eşleşmeyen varlık seçilmez; Authenticode imzası bozuksa
  kurulmaz; eski ikili yedek olarak saklanır ve sonraki açılışta temizlenir.
- **Yönetici olarak yeniden başlatma:** UAC iptalinde uygulama kapanmaz, durum
  bildirir.
- **winget ayrıştırma:** Taşan adlar kimliği bozamaz; tekilleştirme ad, sürüm ve
  yayıncıya göre yapılır.
- **Windows Update listesi:** `Get-WindowsPackage` ile hizmet paketleri de
  listelenir.
- **Dışa aktarma:** ADS, aygıt adları, bağlantılar ve Silgi veri klasörü
  reddedilir.
- **Türkçe/İngilizce:** Kaldırma akışı, toplu kaldırma ve hata iletileri
  katalogdan çevrilir.
- **Korunan kalıntılar:** Windows veya Silgi tarafından korunan kayıt defteri
  öğeleri listede işaretlenir, seçilemez ve neden korunduğu görünür.
- **İç yapı:** Arayüzdeki boyut/tarih biçimlendirme, arama katlama ve kaynak
  filtreleri test edilebilir `core::present` modülüne taşındı.

## 0.2.0

Yedi yeni yetenek eklendi; arayüz tamamen yenilendi.

### Yeni

- **Otomatik güncelleme:** GitHub Releases üzerinden yeni sürüm denetimi
  (açılışta isteğe bağlı), SHA-256 özeti varsa doğrulama, mimariye uygun varlık
  seçimi ve tek onayla kendini değiştirip yeniden başlatma.
- **Toplu kaldırma:** Uygulamalar sekmesinde onay kutularıyla çoklu seçim,
  tek onayla sıralı kaldırma; korumalı uygulamalar seçilemez.
- **Gerçek zamanlı izleme:** Silgi açıkken kayıt defteri ve kurulum
  klasörlerini 5 saniyede bir karşılaştırır; yeni kurulan/kaldırılan
  uygulamaları İzleyici sekmesinde canlı gösterir, olaylar yeniden başlatmada
  korunur.
- **Türkçe / İngilizce arayüz:** Dil, ayarlardan anında değişir; statik Slint
  metinleri gömülü katalogdan, dinamik metinler Rust tarafından çevrilir.
- **Açık / koyu tema:** Sistem temasını izleme veya elle seçim; renkler tek bir
  `Theme` bileşeninde toplandı.
- **ARM64 derlemesi:** Sürüm iş akışı x64 ve ARM64 ikililerini üretip
  yayımlar; güncelleyici çalışan ikilinin mimarisini seçer.
- **Genişletilmiş kalıntı veritabanı:** Ürün/üretici takma adları, sürüm
  temizliği ve ek kurulum konumları ile kalıntı eşleştirme.

### İyileştirmeler

- Ayarlar artık eksik alanlarda varsayılana düşer; eski `settings.json`
  dosyaları bozulmadan yüklenir.
- Hakkında sayfası sürümü ve mimariyi (`x86_64` / `aarch64`) gösterir.
- Kaldırma sonrası kalıntı taraması daha fazla klasör ve kayıt konumunu kapsar.

### Test

- 16 gerçek arayüz uçtan uca testi: dil ve tema kalıcılığı (piksel doğrulamalı),
  toplu kaldırma, canlı izleme, yerel sahte uç noktaya karşı güncelleme
  denetimi ve mevcut duman/ayar/kaldırma senaryoları.
