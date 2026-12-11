# Sürüm Notları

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
