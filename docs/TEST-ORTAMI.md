# Silgi — Yalıtılmış Test Ortamı

Silgi gerçek uygulamaları kaldırabildiği için testler ana sistemde değil, tek kullanımlık bir
ortamda yapılmalıdır. Bu belge iki yolu ve tekrar edilebilir test adımlarını anlatır.

Uygulama artık Tauri/WebView2 değildir: arayüz Slint 1.9 ile derlenen native
`silgi-slint.exe`, komut satırı ise `silgi-cli.exe` hedefidir.

## 1. Windows Sandbox (önerilen)

Windows 11 Pro/Enterprise'da hazır gelir. Sandbox kapanınca içindeki her şey (dosyalar, kayıt
defteri, kurulan sahte uygulama) kalıcı olarak yok olur.

### Hazırlık (bir kez)

Yönetici PowerShell'de:

```powershell
Enable-WindowsOptionalFeature -Online -FeatureName Containers-DisposableClientVM -All
```

Yeniden başlatın. `Get-WindowsOptionalFeature -Online -FeatureName Containers-DisposableClientVM`
komutu `Enabled` döndürmelidir.

### Çalıştırma

1. Release exe'yi üretin:

   ```powershell
   cd src-tauri
   cargo build --release --bin silgi-slint --bin silgi-cli
   ```

2. Yönetici PowerShell'de sandbox'ı başlatın:

   ```powershell
   powershell -ExecutionPolicy Bypass -File test\sandbox.ps1
   ```

   Betik `src-tauri\target\release` klasörünü `C:\Silgi` olarak, `test` klasörünü `C:\SilgiTest`
   olarak sandbox'a bağlar ve oturum açılışında `test\sandbox-start.ps1` çalışır.

3. Sandbox içinde sahte uygulama kurulur ve Silgi açılır.

Notlar:

- Bağlanan klasörler salt okunurdur; Silgi verilerini `%LOCALAPPDATA%\Silgi` altında tutar.
- Taşınabilir modu denemek için `silgi-slint.exe`'yi sandbox içinde yazılabilir bir klasöre kopyalayın
  ve yanına boş bir `portable.flag` dosyası koyun. Veriler `data\` altında oluşur.
- CLI'yi denemek için `silgi-cli.exe`'yi de kopyalayın (bkz. README).

## 2. Hyper-V / VMware sanal makinesi

- Windows 11 x64 temiz bir VM oluşturun, test öncesi anlık görüntü (snapshot) alın.
- Repoyu VM'e kopyalayın veya paylaşılan klasör kullanın.
- VM'de `cargo build --release --bin silgi-slint --bin silgi-cli` çalıştırın (Rust gerekir) ya da
  host'ta üretilen `silgi-slint.exe` dosyasını paylaşılan klasörden çalıştırın.
- Test sonrası snapshot'a dönün.

VM, Sandbox'a göre daha yavaştır ama hizmet/Windows özelliği gibi yönetici gerektiren akışları
gerçek bir sistemde test etmeyi sağlar.

## 3. Sahte test uygulaması

`test/fake-app.ps1` gerçek hiçbir yazılıma dokunmadan şunları oluşturur:

| Tür | Konum |
| --- | --- |
| Kurulum klasörü | `%LOCALAPPDATA%\SilgiTestApp` |
| Kaldırma kaydı | `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\SilgiTestApp` |
| Kalıntı kayıt anahtarı | `HKCU\Software\SilgiTest` |
| Kalıntı klasörü | `%LOCALAPPDATA%\SilgiTestLeftover` |
| Başlangıç girdisi | `HKCU\...\CurrentVersion\Run\SilgiTestAgent` |

Kaldırıcı bilinçli olarak yalnızca kendi Add/Remove Programs kaydını siler; klasörleri ve diğer
kayıtları bırakır. Böylece kalıntı tarama ve karantina akışı test edilir.

```powershell
powershell -ExecutionPolicy Bypass -File test\fake-app.ps1
powershell -ExecutionPolicy Bypass -File test\fake-app.ps1 -Remove
```

## 4. CLI ile uçtan uca test

```powershell
cd src-tauri
cargo build --bin silgi-cli

# Uygulama görünüyor mu?
.\target\debug\silgi-cli.exe list "Silgi Test"

# Kaldır, kalıntıları tara ve karantinaya al
.\target\debug\silgi-cli.exe uninstall "Silgi Test" --yes --quiet --no-restore-point --clean

# Karantina oturumunu gör ve geri yükle
.\target\debug\silgi-cli.exe quarantine
.\target\debug\silgi-cli.exe restore <oturum-id>

# Geri yükleme sonrası kontrol
Test-Path "$env:LOCALAPPDATA\SilgiTestApp\app.txt"
Test-Path "$env:LOCALAPPDATA\SilgiTestLeftover\cache.bin"
reg query "HKCU\Software\SilgiTest" /v InstallPath
reg query "HKCU\Software\Microsoft\Windows\CurrentVersion\Run" /v SilgiTestAgent
```

Beklenen sonuç: kaldırma `success`, dört kalıntı karantinaya taşınır, `restore` sonrası tüm
dosya ve kayıtlar geri gelir.

## 5. Arayüzü çalıştırma

```powershell
cd src-tauri
cargo run --bin silgi-slint
```

Native pencere olduğu için tarayıcı/CDP otomasyonu yoktur. Akışlar iki şekilde
sürülür:

### Otomatik GUI testleri (önerilen)

`test/gui` altındaki pytest + pywinauto paketi gerçek pencereyi UI Automation
ile sürer: düğmelere gerçek fare tıklaması gönderir, arama kutusuna klavye
girişi yapar ve sonucu hem arayüzden hem `settings.json` / `history.json`
dosyalarından doğrular. Ayrıntılar için `test/gui/README.md`.

```powershell
python -m pip install -r test/gui/requirements.txt

cd src-tauri
cargo build --bin silgi-slint
cd ..

python -m pytest test/gui -v
```

Her test `SILGI_DATA_DIR` ile geçici bir veri klasörü kullanır; gerçek
`%LOCALAPPDATA%\Silgi` ayarlarına dokunmaz. Sahte uygulama test sonunda
`test/fake-app.ps1 -Remove` ile temizlenir.

### Elle görsel kontrol

Pencereyi 1220×800 ve minimum 900×600 boyutlarında ayrı ayrı deneyin. Kritik
akışlar: onay penceresi, ayar kaydı, 900 px'te filtre çipleri ve ayar satırları.

## 6. Test kontrol listesi

- [ ] Uygulama listesi açılıyor, arama ve kategori filtresi çalışıyor.
- [ ] Sahte uygulama listede görünüyor; kaldırma öncesi onay penceresi çıkıyor.
- [ ] Onay reddedilince hiçbir şey silinmiyor; onaylanınca kaldırma başlıyor.
- [ ] Kaldırma başarısız olduğunda satır listede kalıyor ve hata durum çubuğunda kırmızı görünüyor.
- [ ] "Kalıntıları karantinaya al" dört öğeyi taşıyor; Kalıntılar sekmesinde listeleniyor.
- [ ] Karantina görünümünde oturum listeleniyor; geri yükleme dosya ve kayıtları döndürüyor.
- [ ] Başlangıç görünümü Run girdisini gösteriyor; devre dışı bırakma/etkinleştirme çalışıyor.
- [ ] Hizmet devre dışı bırakılıp etkinleştirildiğinde önceki başlangıç modu geri geliyor.
- [ ] Ayarlar kaydediliyor ve uygulama yeniden açıldığında korunuyor.
- [ ] Yönetici olmayan oturumda yönetici uyarısı ve "Yönetici olarak yeniden başlat" çalışıyor.
- [ ] Geçmiş kaydı kaldırma sonrası oluşuyor ve karantina oturumuna bağlanıyor.
- [ ] 900 px genişlikte filtre çipleri, pano butonları ve ayar satırları taşmıyor.

## 7. Temizlik

Sandbox: pencereyi kapatın.

VM: snapshot'a dönün.

Ana sistemde yanlışlıkla test yaptıysanız:

```powershell
powershell -ExecutionPolicy Bypass -File test\fake-app.ps1 -Remove
Remove-Item "$env:LOCALAPPDATA\Silgi" -Recurse -Force   # ayar/karantina/geçmiş dahil
```
