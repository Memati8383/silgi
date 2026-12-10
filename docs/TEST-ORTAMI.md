# Silgi — Yalıtılmış Test Ortamı

Silgi gerçek uygulamaları kaldırabildiği için testler ana sistemde değil, tek kullanımlık bir
ortamda yapılmalıdır. Bu belge iki yolu ve tekrar edilebilir test adımlarını anlatır.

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
   npm run tauri build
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
- Taşınabilir modu denemek için `silgi.exe`'yi sandbox içinde yazılabilir bir klasöre kopyalayın ve
  yanına boş bir `portable.flag` dosyası koyun. Veriler `data\` altında oluşur.
- CLI'yi denemek için `silgi-cli.exe`'yi de kopyalayın (bkz. README).

## 2. Hyper-V / VMware sanal makinesi

- Windows 11 x64 temiz bir VM oluşturun, test öncesi anlık görüntü (snapshot) alın.
- Repoyu VM'e kopyalayın veya paylaşılan klasör kullanın.
- `npm install` + `npm run tauri build` (VM'de Rust/Node gerekir) ya da host'ta üretilen
  `silgi.exe`'yi paylaşılan klasörden çalıştırın.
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

## 5. Otomatik UI testi (geliştirici)

Gerçek Tauri penceresi WebView2 uzaktan hata ayıklama ile sürülebilir:

```powershell
# 1) Vite
npm run dev

# 2) Ayrı terminalde pencereyi hata ayıklama portuyla açın
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = '--remote-debugging-port=9222'
.\src-tauri\target\debug\silgi.exe

# 3) Akışı çalıştırın (sahte uygulamayı kurar, kaldırır, karantinayı açar)
node test\ui-flow.mjs
```

Ekran görüntüleri `test\shots\` altına yazılır. Tek adım için:

```powershell
node test\cdp.mjs "document.title"
node test\cdp.mjs "document.body.innerText" ekran.png
```

## 6. Test kontrol listesi

- [ ] Uygulama listesi açılıyor, arama/filtre/sıralama çalışıyor.
- [ ] Sahte uygulama için plan önizlemesi doğru komutu ve kalıntıları gösteriyor.
- [ ] Kaldırma ilerleme çubuğu ve sonuç ekranı görünüyor.
- [ ] "Kalıntıları karantinaya taşı" dört öğeyi taşıyor, yeşil onay şeridi çıkıyor.
- [ ] Karantina görünümünde oturum listeleniyor; geri yükleme dosya ve kayıtları döndürüyor.
- [ ] Başlangıç görünümü Run girdisini gösteriyor; devre dışı bırakma/etkinleştirme çalışıyor.
- [ ] Ayarlar kaydediliyor; dil (TR/EN) ve tema anında uygulanıyor.
- [ ] Yönetici olmayan oturumda yönetici uyarısı ve "Yönetici olarak yeniden başlat" çalışıyor.
- [ ] Geçmiş kaydı kaldırma sonrası oluşuyor ve karantina oturumuna bağlanıyor.

## 7. Temizlik

Sandbox: pencereyi kapatın.

VM: snapshot'a dönün.

Ana sistemde yanlışlıkla test yaptıysanız:

```powershell
powershell -ExecutionPolicy Bypass -File test\fake-app.ps1 -Remove
Remove-Item "$env:LOCALAPPDATA\Silgi" -Recurse -Force   # ayar/karantina/geçmiş dahil
```
