# Silgi

**Silgi**, Windows için Rust ve Slint ile geliştirilmiş, hızlı, yerel ve güvenli bir uygulama kaldırıcı (uninstaller) ve sistem temizlik aracıdır.

---

## Özellikler

- **Uygulama Envanteri:** Kayıt defteri (64/32-bit, kullanıcı), MSI, Microsoft Store, Steam, Scoop, Chocolatey, Winget ve taşınabilir (portable) uygulamaları tek listede toplar.
- **Güvenli Kaldırma & Karantina:** Silinen dosya, klasör, kayıt defteri anahtarı, servis ve zamanlanmış görevler kalıcı olarak yok edilmeden önce karantinaya alınır; istenirse tek tıkla geri yüklenebilir.
- **Kalıntı Tarayıcı (Leftovers):** Kaldırılan uygulamalara ait artık dosya, klasör, kısayol, kayıt defteri ve görev kalıntılarını güven skoru ile listeler.
- **Başlangıç Yöneticisi:** Windows başlangıç öğelerini görüntüler, etkinleştirir/devre dışı bırakır ve konumlarını açar.
- **Windows Özellikleri & Güncellemeler:** İsteğe bağlı Windows özelliklerini ve yüklü KB güncellemelerini yönetir.
- **Tarayıcı Uzantıları & Paket Yöneticileri:** Chromium/Firefox tabanlı tarayıcı uzantılarını ve Winget/Scoop/Chocolatey paketlerini listeler ve kaldırır.
- **Kurulum İzleyici (Monitor):** Sistem anlık görüntülerini karşılaştırarak yeni eklenen uygulama ve kalıntıları tespit eder.
- **Geçmiş & Ayarlar:** Tüm kaldırma işlemlerini kayıt altına alır; karantina saklama süresi, sessiz kaldırma ve sistem geri yükleme noktası ayarlarını sunar.

---

## Gereksinimler

- **Windows 10 / 11**
- **Rust** (`rustup` / `cargo`) — [rustup.rs](https://rustup.rs)

---

## Kurulum ve Çalıştırma

Depoyu klonlayın ve `start.bat` veya `cargo` ile başlatın:

```bat
git clone https://github.com/Memati8383/silgi.git
cd silgi
start.bat
```

### Komutlar

| Komut | Açıklama |
| --- | --- |
| `start.bat` | Slint masaüstü arayüzünü başlatır |
| `start.bat cli` | Komut satırı aracını (`silgi-cli`) çalıştırır |
| `start.bat build` | Release derlemesi oluşturur |
| `cargo test --manifest-path src-tauri\Cargo.toml` | Birim testlerini çalıştırır |

---

## Teknoloji Yığını

- **Dil:** Rust (Edition 2024)
- **Masaüstü Arayüzü:** Slint (`1.9`)
- **Sistem Entegrasyonu:** Win32 API (`windows`, `winreg`), PowerShell, WMI/DISM/Winget

---

## Lisans

Bu proje [MIT](LICENSE) lisansı ile lisanslanmıştır.
