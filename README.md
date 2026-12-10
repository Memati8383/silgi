# Silgi

Windows için modern, hızlı ve güvenli uygulama kaldırıcı ve sistem temizleyici.

## Özellikler

- **Anasayfa (Dashboard):** Kurulu uygulama sayısı, toplam disk kullanımı, uygulama kaynak dağılımı, başlangıç/uzantı özeti ve son işlemler.
- **Uygulamalar:** Masaüstü (64/32-bit, kullanıcı), Microsoft Store, Steam, Winget, Scoop, Chocolatey ve taşınabilir uygulamaları listeleme, filtreleme ve kaldırma.
- **Kalıntılar & İzleyici:** Kaldırma sonrası kalan dosya/kayıt defteri artıkları ve kurulum izleme oturumları.
- **Başlangıç Yönetimi:** Registry (`Run` / `RunOnce` + `StartupApproved`), Başlangıç klasörü, Hizmetler ve Zamanlanmış Görevler.
- **Windows Özellikleri & Güncellemeler:** İsteğe bağlı Windows bileşenlerini açıp kapatma ve KB güncellemelerini yönetme.
- **Tarayıcı Uzantıları:** Chrome, Edge, Brave ve Firefox uzantılarını açma, kapatma ve silme.
- **Paket Yöneticileri:** Winget, Scoop ve Chocolatey paketlerini görüntüleme ve kaldırma.
- **Karantina & Geçmiş:** Kaldırılan dosya ve kayıtların yedeğini tutma, gerektiğinde güvenli geri yükleme.

## Arayüz Seçenekleri

- **Saf Masaüstü (Slint — Tarayıcı Motoru Yok):** `silgi-slint`
- **Tauri + Vue:** `silgi`
- **Komut Satırı:** `silgi-cli`

## Kurulum ve Çalıştırma

### Saf Masaüstü (Slint)
```powershell
cargo run --manifest-path src-tauri/Cargo.toml --bin silgi-slint
```

### Tauri (WebView2 + Vue)
```powershell
.\start.bat
```
veya:
```powershell
npm install
npm run tauri dev
```

### Release Build
```powershell
cargo build --manifest-path src-tauri/Cargo.toml --release --bin silgi-slint
npm run tauri build
```

## Testler

```powershell
cargo test --manifest-path src-tauri/Cargo.toml
npm run build
npm run lint
```

## Lisans

[LICENSE](LICENSE)
