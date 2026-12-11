# Silgi

**Silgi**, Windows için Rust ve Slint ile geliştirilmiş, hızlı, yerel ve güvenli bir uygulama kaldırıcı (uninstaller) ve sistem temizlik aracıdır.

---

## Özellikler

- **Uygulama Envanteri:** Kayıt defteri (64/32-bit, kullanıcı), MSI, Microsoft Store, Steam, Scoop, Chocolatey, Winget ve taşınabilir (portable) uygulamaları tek listede toplar.
- **Güvenli Kaldırma & Karantina:** Silinen dosya, klasör, kayıt defteri anahtarı, servis ve zamanlanmış görevler kalıcı olarak yok edilmeden önce karantinaya alınır; istenirse tek tıkla geri yüklenebilir.
- **Toplu Kaldırma:** Uygulamalar sekmesinde birden fazla satırı işaretleyip tek onayla sırayla kaldırın.
- **Kalıntı Tarayıcı (Leftovers):** Kaldırılan uygulamalara ait artık dosya, klasör, kısayol, kayıt defteri ve görev kalıntılarını güven skoru ile listeler. Ürün/üretici takma adları ve sürüm temizliği içeren gömülü bir kural veritabanı kullanır.
- **Başlangıç Yöneticisi:** Windows başlangıç öğelerini görüntüler, etkinleştirir/devre dışı bırakır ve konumlarını açar.
- **Windows Özellikleri & Güncellemeler:** İsteğe bağlı Windows özelliklerini ve yüklü KB güncellemelerini yönetir.
- **Tarayıcı Uzantıları & Paket Yöneticileri:** Chromium/Firefox tabanlı tarayıcı uzantılarını ve Winget/Scoop/Chocolatey paketlerini listeler ve kaldırır.
- **Gerçek Zamanlı İzleme:** Silgi açıkken kayıt defteri ve kurulum klasörlerini 5 saniyede bir karşılaştırır; yeni kurulan/kaldırılan uygulamaları İzleyici sekmesinde canlı gösterir.
- **Otomatik Güncelleme:** GitHub Releases üzerinden yeni sürümü denetler (açılışta isteğe bağlı), SHA-256 doğrulamasıyla indirir ve tek onayla kendini güncelleyip yeniden başlatır. x64 ve ARM64 paketlerini mimariye göre seçer.
- **Türkçe / İngilizce Arayüz:** Dil, ayarlardan anında değişir ve yeniden başlatmaya gerek kalmadan tüm arayüze uygulanır.
- **Açık / Koyu Tema:** Sistem temasını izleyin veya açık/koyu modu elle seçin; seçim anında uygulanır.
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

### ARM64 derlemesi

```bat
rustup target add aarch64-pc-windows-msvc
cargo build --manifest-path src-tauri\Cargo.toml --release --target aarch64-pc-windows-msvc
```

Yerel ARM64 derlemesi için Visual Studio'da "MSVC v143 - VS 2022 C++ ARM64/ARM64EC
build tools" bileşeni kurulu olmalıdır; GitHub Actions `windows-latest`
görüntüsünde hazırdır. `v*` etiketli sürümlerde `.github/workflows/release.yml`
hem `x86_64` hem de `aarch64` ikililerini derleyip GitHub Releases'e ekler.
Güncelleyici, çalışan ikilinin mimarisine uyan varlığı indirir ve CLI ikilisini
asla seçmez.

### Güncelleme uç noktası

Varsayılan olarak `https://api.github.com/repos/Memati8383/silgi/releases/latest`
kullanılır. Test veya kurumsal aynalar için `SILGI_UPDATE_API` ile farklı bir
GitHub Releases uyumlu uç nokta verilebilir; açılış denetimini kapatmak için
`SILGI_NO_UPDATE_CHECK=1` ayarlanır.

---

## Teknoloji Yığını

- **Dil:** Rust (Edition 2024)
- **Masaüstü Arayüzü:** Slint (1.19)
- **Sistem Entegrasyonu:** Win32 API (`windows`, `winreg`), PowerShell, WMI/DISM/Winget
- **Ağ:** `reqwest` (rustls) — GitHub Releases denetimi ve indirme

---

## Lisans

Bu proje [MIT](LICENSE) lisansı ile lisanslanmıştır.
