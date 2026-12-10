# Windows Uninstaller Ekosistemi — Detaylı Araştırma

> Tarih: 10 Aralık 2026
> Kapsam: GitHub'daki açık kaynak uninstaller / yazılım yönetimi projeleri, kapalı kaynak ticari ürünler, Windows'un ilgili API'leri ve bizim uygulamamız için önerilen mimari.
> Yöntem: GitHub API ile repo taraması (10+ arama sorgusu, 200+ sonuç), öne çıkan repo'ların kaynak kod ve README incelemesi, üretici dokümanları ve bağımsız/üretici benchmark'ları.

---

## 1. Özet (TL;DR)

Windows uninstaller pazarı iki katmana ayrılıyor:

1. **Kolay katman — "liste + vendor uninstaller'ı çalıştır":**
   Kayıt defterindeki `Uninstall` anahtarlarını okuyup `UninstallString`'i çalıştırmak. Geek Uninstaller, Wise, Windows Ayarlar ve çoğu küçük açık kaynak proje burada.

2. **Zor katman — "artıkları bul, güvenle sil, geri al":**
   Vendor uninstaller'ı bittikten sonra kalan dosya/registry/service/task'ları kanıta dayalı bulmak, risk skorlamak, karantinaya almak, geri yükleme sunmak ve gerektiğinde kurulumu canlı izlemek. Revo, IObit, HiBit, Uninstalr ve Total Uninstall burada fark yaratıyor.

**Açık kaynak liderleri:**

| Proje | Yıldız | Dil | Yaklaşım |
|---|---:|---|---|
| **Bulk Crap Uninstaller (BCU)** | 23.1k | C# / WinForms | Modüler "factory" mimarisi, çok kaynaklı envanter, toplu sessiz kaldırma, artık tarayıcı |
| **UniGetUI** | 27.6k | C# | Paket yöneticisi GUI'si (winget/scoop/choco/pip/npm...), kaldırma dahil |
| **RID Uninstaller** | 561 | Rust + Tauri 2 + Vue | ETW ile kurulum izleme, kanıtlı artık tarama, karantina, CLI |
| **BHUninstaller** | 71 | Rust + Tauri | Çöp kutusu tabanlı geri alınabilir silme, çapraz platform |
| **VisualStudioUninstaller** | 3.9k | C# | Tek ürüne özel derin temizlik (Microsoft'un referansı) |

**Bizim için en büyük fırsat:** BCU'nun mühendislik disiplinini (çok kaynaklı envanter, installer algılama), RID'in modern güvenlik modelini (kanıt + skor + karantina + ETW) ve Uninstalr'ın otomatik/toplu akışını birleştiren, **açık kaynak, şeffaf ve geri alınabilir** modern bir uygulama. Pazardaki en zayıf nokta "sildiğini geri getirememe" ve "yanlış dosyayı silme korkusu"; bunu çözen ürün kazanır.

---

## 2. GitHub'daki Projeler — Detaylı Envanter

### 2.1 Genel amaçlı uninstaller'lar

| Proje | Yıldız | Dil / Lisans | Durum | Bizim için değeri |
|---|---:|---|---|---|
| [BCUninstaller/Bulk-Crap-Uninstaller](https://github.com/BCUninstaller/Bulk-Crap-Uninstaller) | 23.1k | C# / Apache-2.0 | Aktif (v6.3, Eyl 2026) | **Ana mimari referansı.** Kaynakları `IUninstallerFactory` ile ayırır; `InfoAdder` pipeline'ı ile ikon, boyut, sertifika, sessiz kaldırma komutu üretir; `JunkManager` + `Confidence` ile artık skorlar. |
| [Buggo404/RID-Uninstaller](https://github.com/Buggo404/RID-Uninstaller) | 561 | Rust + Tauri 2 + Vue / MIT | Çok aktif (Ara 2026) | **Modern güvenlik modeli referansı.** `rid-core`: inventory, scan, safety, rules, ops (quarantine), trace (ETW), installer, msi, uninstall (Job Object). Her artığın "neden bulundu" kanıtı var. |
| [wpexpertinbd/BHUninstaller](https://github.com/wpexpertinbd/BHUninstaller) | 71 | Rust + Tauri / MIT | Aktif | "Hiçbir şey kalıcı silinmez, çöp kutusuna gider" felsefesi; paylaşılan vendor klasörlerini koruma kuralları. |
| [tsasioglu/Total-Uninstaller](https://github.com/tsasioglu/Total-Uninstaller) | 285 | C# WPF / — | Terk (2017) | Visual Studio bloat temizliği örneği; MahApps + Costura.Fody. Eski ama basit bir WPF iskeleti. |
| [laurentiu021/SystemManager](https://github.com/laurentiu021/SystemManager) | 116 | C# WPF / MIT | Aktif | Uninstaller + debloat + disk temizleme + startup + winget'in tek WPF kabuğunda birleşimi. |
| [harry0703/MangoDisk](https://github.com/harry0703/MangoDisk) | 6.8k | Rust / GPL-3.0 | Aktif | Çapraz platform disk temizleyici; "app uninstall" modülü ve büyük ölçekli Rust UI örneği. |
| [estebanarosemena/StellarHub](https://github.com/estebanarosemena/StellarHub) | 589 | Python / GPL-3.0 | Aktif | Çapraz platform sistem paneli; uninstaller modülü. |
| [echoVic/cleanzo](https://github.com/echoVic/cleanzo) | 142 | Go / MIT | Aktif | Kural tabanlı temizlik + AI destekli analiz fikri. |
| [amemiya02/unmark](https://github.com/amemiya02/unmark) | 0 | C++ / MIT | Yeni (Ara 2026) | **En iddialı teknik doküman.** ETW + NTFS USN journal + registry snapshot + AES-256/DPAPI karantina + 5 aşamalı kaldırma. Yıldızı yok ama mimari fikirleri altın değerinde. |
| [Mahdi-hasan-shuvo/unravel-uninstaller](https://github.com/Mahdi-hasan-shuvo/unravel-uninstaller) | 15 | C# / MIT | Yeni | Safe/Moderate/Advanced tarama modları, sonrası doğrulama (post-uninstall verification), Hunter mode. |
| [zidimi-software/zidimi-uninstaller](https://github.com/zidimi-software/zidimi-uninstaller) | 3 | C# / — | Yeni | AppX + DISM + install monitor'ü tek uygulamada göstermesi. |
| [vonkdj98/AppSentry](https://github.com/vonkdj98/AppSentry) | 2 | C# / MIT | Aktif | Kurulum değişikliklerini olay bazlı izleme (MsiInstaller event log, RegNotifyChangeKeyValue, FileSystemWatcher). |
| [darsono6/HOTS-Uninstaller](https://github.com/darsono6/HOTS-Uninstaller) | 11 | Python / GPL-3.0 | Yeni | Install Monitor + leftover scan + uncertainty flag'leri. |

### 2.2 Paket yöneticisi / yazılım yönetimi

| Proje | Yıldız | Dil / Lisans | Not |
|---|---:|---|---|
| [marticliment/UniGetUI](https://github.com/marticliment/UniGetUI) | 27.6k | C# / MIT | winget, scoop, choco, pip, npm, .NET tool, PowerShell Gallery... için birleşik GUI. Kaldırma/ güncelleme akışı bizim "paket yöneticisi kaynakları" için referans. |
| [novus-package-manager/novus](https://github.com/novus-package-manager/novus) | 212 | Rust / Apache-2.0 | Windows paket yöneticisi; 2021'de durmuş. CLI + manifest fikri. |
| [HandyOrg/HandyWinGet](https://github.com/HandyOrg/HandyWinGet) | 396 | C# / MIT | WinGet GUI; WPF örneği. |
| [Romanitho/Winget-Install-GUI](https://github.com/Romanitho/Winget-Install-GUI) | 210 | PowerShell / MIT | Toplu kurulum GUI'si. |
| [DrewNaylor/guinget](https://github.com/DrewNaylor/guinget) | 139 | VB.NET / Apache-2.0 | winget için alternatif GUI. |
| [npackd/npackd-cpp](https://github.com/npackd/npackd-cpp) | 175 | C++ / GPL-3.0 | Eski ama olgun paket yöneticisi. |
| [rzander/ruckzuck](https://github.com/rzander/ruckzuck) | 244 | C# / MS-PL | Kurumsal yazılım dağıtımı + envanter. |
| [chocolatey/choco](https://github.com/chocolatey/choco) | 11.6k | C# / — | Paket yöneticisinin kendisi; `choco list` / `choco uninstall` entegrasyonu için. |

### 2.3 Debloat / Windows bileşeni kaldırma

Bunlar "uninstaller" değil ama **aynı talebi** gösteriyor: kullanıcı zorla kaldırılamayan bileşenleri (Edge, OneDrive, Copilot, Store uygulamaları) sökmek istiyor.

| Proje | Yıldız | Dil | Not |
|---|---:|---|---|
| [Raphire/Win11Debloat](https://github.com/Raphire/Win11Debloat) | 65k | PowerShell | Windows 11 varsayılan uygulama ve ayar kaldırma; en popüler debloat scripti. |
| [Sycnex/Windows10Debloater](https://github.com/Sycnex/Windows10Debloater) | 18.8k | PowerShell | Klasik Win10 bloatware kaldırıcı. |
| [memstechtips/Winhance](https://github.com/memstechtips/Winhance) | 15.6k | C# | Optimize + debloat + uygulama kaldırma GUI'si. |
| [farag2/Sophia-Script-for-Windows](https://github.com/farag2/Sophia-Script-for-Windows) | 10k | PowerShell | Kapsamlı tweak/debloat modülü. |
| [builtbybel/FluentCleaner](https://github.com/builtbybel/FluentCleaner) | 8.1k | C# | CCleaner alternatifi; modern C# UI. |
| [builtbybel/Bloatynosy](https://github.com/builtbybel/Bloatynosy) | 6k | C# | Windows debloater. |
| [rayenghanmi/RyTuneX](https://github.com/rayenghanmi/RyTuneX) | 5.7k | C# WinUI 3 / AGPL-3.0 | WinUI 3 ile modern sistem aracı örneği. |
| [ShadowWhisperer/Remove-MS-Edge](https://github.com/ShadowWhisperer/Remove-MS-Edge) | 5.6k | Batch / CC0 | Tek bileşen (Edge) sökme. |
| [arcadesdude/BRU](https://github.com/arcadesdude/BRU) | 562 | PowerShell / MIT | Seçili bloatware'i sessizce kaldırma. |
| [Atlas-OS/Atlas](https://github.com/Atlas-OS/Atlas) | 22.5k | PowerShell | Özel Windows dağıtımı; agresif kaldırma felsefesi. |
| [undergroundwires/privacy.sexy](https://github.com/undergroundwires/privacy.sexy) | 6.2k | TypeScript | Gizlilik script üreticisi (web UI). |
| [Teraskull/PyDebloatX](https://github.com/Teraskull/PyDebloatX) | 1.7k | Python | Win10 varsayılan uygulamalar için Python GUI. |

> Not: "O&O AppBuster", "ThisIsWin11", "Windows11Debloater" gibi popüler araçların bir kısmı kapalı kaynak veya web tabanlı.

### 2.4 Tek ürüne özel temizleyiciler

Bunlar "zorlu yazılımı tamamen sökme" probleminin ne kadar büyük olduğunu gösteriyor:

| Proje | Yıldız | Not |
|---|---:|---|
| [microsoft/VisualStudioUninstaller](https://github.com/microsoft/VisualStudioUninstaller) | 3.9k | Microsoft'un kendi VS temizleyicisi; derin temizlik için resmi referans. |
| [JaredCabot/OneDrive-Uninstaller](https://github.com/JaredCabot/OneDrive-Uninstaller) | 176 | OneDrive'ı tamamen sökme. |
| [asheroto/UninstallTeams](https://github.com/asheroto/UninstallTeams) | 70 | Teams'i sökme. |
| [bequiet11/autodesk-complete-uninstaller](https://github.com/bequiet11/autodesk-complete-uninstaller) | 345 | Autodesk ürünleri için 17 noktalı kalıntı doğrulaması. |
| [babywbx/Uninstall-Aliyun-Service](https://github.com/babywbx/Uninstall-Aliyun-Service) | 129 | Bulut ajanı sökme. |

### 2.5 Dikkat: spam / sahte repolar

Aramada ~100 yıldızlı, HTML/TypeScript ile yazılmış `master-uninstaller`, `your-uninstaller`, `DavidRequim/your-uninstaller` gibi repolar çıkıyor. Bunlar gerçek uygulama değil; SEO/link farm veya sahte "full version" sayfaları. **Referans olarak kullanılmamalı.**

---

## 3. Ticari Ürünler ve Özellik Matrisi

| Özellik | Revo | Geek | IObit | HiBit | Uninstalr | Total Uninstall | Uninstall Tool | Wise |
|---|---|---|---|---|---|---|---|---|
| Artık taraması | ✅ Free/Pro | ✅ | ✅ | ✅ | ✅ (önizleme) | ✅ | ✅ | ✅ |
| Zorla kaldırma | Pro | ✅ | Pro | ✅ | ✅ | ✅ | ✅ | ✅ |
| Toplu kaldırma | Pro | Ücretli sürüm | ✅ Free | ✅ | ✅ (unattended) | ✅ | ✅ | ❌ |
| Kurulum izleme | Pro | Ücretli | Pro | ✅ | ✅ | ✅ (ana özellik) | ✅ | ❌ |
| Taşınabilir uygulama algılama | ❌ | ❌ | ❌ | ❌ | ✅ | ❌ | ❌ | ❌ |
| Store / MSIX | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| Windows Features / Updates | ❌ | ❌ | ❌ | ✅ | ❌ | ❌ | ❌ | ❌ |
| Startup / servis / task | ❌ | ❌ | ✅ | ✅ | ❌ | ❌ | ❌ | ❌ |
| Tarayıcı eklentileri | Pro | ❌ | Pro | ✅ | ❌ | ❌ | ❌ | ❌ |
| Geri alma / yedek | Restore point + registry backup | ❌ | Restore point | Restore point | Restore point | ✅ | ❌ | ❌ |
| Ücret | Free / $24.95 | Ücretsiz (kişisel) | Free / $19.99/yıl | Ücretsiz | Free / $39 (5 PC) | Ücretli | $24.95 | Ücretsiz |

**Uninstalr'ın kendi benchmark'ı** (geliştirici kendisi, yanlı olabilir; yine de yön gösterir):

| Ürün | Kalan artık | Doğruluk |
|---|---:|---:|
| Uninstalr | 23 | %94.33 |
| HiBit | 41 | %89.90 |
| Total Uninstall | 57 | %85.96 |
| Geek | 127 | %68.72 |
| Revo | 143 | %64.78 |
| BCUninstaller | 157 | %61.33 |
| Windows Ayarlar | 165 | %59.36 |

Test: Adobe Creative Cloud, Discord, Bongo Cat kaldırıldıktan sonra WinFindr ile kalıntı sayımı. Uninstalr ayrıca Notepad++ Portable, Brave Portable ve CCleaner kalıntılarını **tek başarılı** bulan ürün. Bu, "portable + leftover" alanının gerçekten zor ve fark yaratmaya açık olduğunu gösteriyor.

---

## 4. Teknik Derinlik: Windows'ta Yazılım Nasıl Bulunur ve Kaldırılır?

### 4.1 Envanter kaynakları

| Kaynak | Yol / API | Notlar |
|---|---|---|
| 64-bit makine geneli | `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall` | `DisplayName`, `DisplayVersion`, `Publisher`, `InstallDate` (YYYYMMDD), `InstallLocation`, `InstallSource`, `UninstallString`, `QuietUninstallString`, `DisplayIcon`, `EstimatedSize` (KB), `WindowsInstaller`, `SystemComponent`, `ParentKeyName`, `ReleaseType`, `BundleProviderKey`, `NoModify`, `NoRepair` |
| 32-bit (WOW64) | `HKLM\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall` | `KEY_WOW64_32KEY` ile de okunabilir; iki görünümü de taramak şart |
| Kullanıcı bazlı | `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall` | Diğer kullanıcılar için `NTUSER.DAT` yüklenmeli |
| MSI ürün verisi | `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Installer\UserData\<SID>\Products\<packed GUID>\InstallProperties` | ProductCode, LocalPackage, InstallSource; `MsiEnumProducts` / `MsiGetProductInfo` ile de alınır |
| MSI olayları | `Application.evtx`, provider `MsiInstaller` (1033/1034/11707/11724) | Kim, ne zaman kurdu/kaldırdı; sessiz uzak kurulumları yakalar |
| MSI cache | `C:\Windows\Installer\*.msi` / `*.msp` | Gizli, rastgele isimli; onarım/kaldırma için gerekli olabilir |
| Store / MSIX | `PackageManager.FindPackagesForUser`, `PackageManager.RemovePackageAsync`; `Get-AppxPackage -AllUsers` | `PackageFamilyName`, `PackageFullName`, `InstallLocation`; provisioned paketler ayrı |
| Windows Features | DISM API (`DismGetFeatures`, `DismEnableFeature/DisableFeature`) veya `Get-WindowsOptionalFeature` | `Microsoft.Windows.DISM` NuGet |
| Windows Updates | WUA COM (`Microsoft.Update.Session`, `IUpdateInstaller`) veya `Win32_QuickFixEngineering` | Her güncelleme kaldırılamaz |
| Steam | `steamapps/libraryfolders.vdf`, `appmanifest_*.acf` | Oyun adı, boyut, install dir |
| Epic / EA / GOG / Battle.net / Riot | Manifest/registry konumları | Platform başına ayrı parser |
| Scoop | `%USERPROFILE%\scoop\apps\*` | Registry'ye hiç girmez |
| Chocolatey | `C:\ProgramData\chocolatey\lib\*`, `choco list --local-only` | `choco uninstall` |
| winget | `winget list`, COM API (`Microsoft.Management.Deployment`) | Paket kimliği ile sessiz kaldırma |
| PortableApps.com | `PortableApps\*` klasörleri | `PortableApps.comInstaller` |
| Serbest portable | Heuristik: registry'de yok + Program Files/AppData/Downloads altında exe + kısayol hedefi | Yanlış pozitif riski yüksek; Uninstalr'ın farkı |
| Startup | `Run`/`RunOnce` (HKLM/HKCU, 32/64), Startup klasörleri, `StartupApproved`, servisler, zamanlanmış görevler | Task Manager'ın "Startup" sekmesiyle aynı |
| Servisler / sürücüler | SCM (`OpenSCManager`, `EnumServicesStatusEx`, `QueryServiceConfig`) | `DeleteService`, `sc stop` |
| Zamanlanmış görevler | Task Scheduler COM (`ITaskService`) veya `schtasks` | Silmeden önce devre dışı bırakma seçeneği |

**Gizli / korumalı kayıtlar:** `SystemComponent=1`, `NoRemove=1`, `ParentKeyName` dolu, `ReleaseType=Update/Hotfix` olanlar normal listede gizlenir. BCU bunları "hidden/protected" olarak ayrı gösterir.

### 4.2 Kaldırma (uninstall) çalıştırma

1. **Komut seçimi:** `QuietUninstallString` varsa onu kullan; yoksa `UninstallString`'den sessiz switch türet.
2. **Installer teknolojisi algılama:** dosya başlığı/stringleri ve ürün anahtarından:
   - **MSI:** `WindowsInstaller=1`, anahtar GUID → `msiexec /x {GUID} /qn /norestart`
   - **Inno Setup:** `/SILENT` veya `/VERYSILENT /SUPPRESSMSGBOXES /NORESTART`
   - **NSIS:** `/S`
   - **InstallShield:** `/s /v"/qn"`
   - **WiX Burn:** `/quiet /norestart`
   - **Squirrel:** `--silent`
   - **MSIX:** `RemovePackageAsync`
3. **Süreç ağacı:** `CreateProcess` + **Job Object** ile tüm çocuk süreçleri izle; uninstaller askıda kalırsa zaman aşımı ve sonlandırma.
4. **UI otomasyonu:** Sessiz switch yoksa UI Automation ile "Next/Uninstall/Finish" tıklama (BCU'nun `UninstallerAutomatizer`'ı; riskli, son çare).
5. **Sertifika doğrulama:** `WinVerifyTrust` ile uninstaller imzasını kontrol et; kullanıcıya göster.
6. **Yönetici izni:** Uygulama `requireAdministrator` manifest'i ile çalışmalı; Store işlemleri için de elevasyon gerekir.

### 4.3 Artık (leftover) tespiti — kanıt modeli

İyi bir uninstaller "isim benzerliğine göre silmez". Her bulgu bir **kanıt** taşımalı:

| Kanıt türü | Örnek | Güven |
|---|---|---|
| `InstallLocation` eşleşmesi | Registry'deki kurulum klasörü | Yüksek |
| Kısayol hedefi | Start Menu kısayolunun `TargetPath`'i o klasöre gidiyor | Yüksek |
| Publisher + ürün adı eşleşmesi | `HKCU\Software\<Publisher>\<Product>` | Orta |
| Uninstall anahtarı | Aynı GUID / aynı isim | Yüksek |
| Servis binary yolu | Servis `ImagePath` kurulum klasöründe | Yüksek |
| Zamanlanmış görev action'ı | Task action aynı exe'yi çalıştırıyor | Yüksek |
| İsim benzerliği | Sadece "Photoshop" geçiyor | Düşük — varsayılan seçili olmamalı |
| Kurulum izi (ETW/snapshot) | Installer'ın oluşturduğu dosya/key | En yüksek |

**Taranacak yerler:** Program Files, Program Files (x86), ProgramData, `%LOCALAPPDATA%`, `%APPDATA%`, Start Menu, Desktop kısayolları, `HKCU/HKLM\Software`, Uninstall anahtarları, servisler, görevler, firewall kuralları, COM kayıtları, `SharedDLLs`, Prefetch, WER, AppCompat, installer cache.

**Skorlama:** Her bulgu `High / Medium / Low` alır. Sadece `High` olanlar otomatik seçilir; `Medium/Low` kullanıcı onayı ister. Kullanıcı verisi (bookmarks, şifreler, belgeler) ayrı işaretlenir.

### 4.4 Kurulum izleme (install monitoring)

İki yaklaşım var:

1. **Snapshot diff (kolay, yaygın):** Kurulum öncesi/sonrası dosya sistemi + registry + servis + task + startup anlık görüntüsü; farkı al. Total Uninstall'ın ana yöntemi. Dezavantaj: yavaş, gürültülü, kurulum sırasında başka şeyler de değişir.
2. **ETW + USN (ileri seviye):** `Microsoft-Windows-Kernel-Process`, `-File`, `-Registry` provider'ları ile gerçek zamanlı izleme; process tree ile installer'a atıf; NTFS USN journal ile dosya değişimleri; registry snapshot ile doğrulama. RID ve unmark bunu yapıyor. Sürücü gerektirmez, admin yeterli.

**Bizim için öneri:** Faz 3'te ETW tabanlı izleme. Faz 1-2'de snapshot diff ile başlanabilir.

### 4.5 Güvenlik ve geri alma

Bu, ürünün güvenilirliğini belirleyen en kritik katman:

- **Korumalı yollar:** `C:\Windows`, `System32`, `Program Files` kökü, kullanıcı profil kökü, `Documents/Desktop/Downloads`, sürücü kökleri. Silme anında (UI'da değil, motorun içinde) kontrol edilmeli.
- **Yol kanonikleştirme:** `..`, sembolik link, junction, reparse point engelle; gerçek yolu çöz.
- **Başka uygulama sahipliği:** Silinmek istenen klasörde başka bir kurulu uygulama varsa reddet; paylaşılan vendor klasörlerini (ör. `Google`) koru.
- **Paylaşılan DLL:** `SharedDLLs` referans sayacı; başka ürün kullanıyorsa silme.
- **Geri alma:** Dosyalar → karantina (aynı sürücüde) veya Çöp Kutusu; registry → önce `.reg` export; sistem → `SRSetRestorePoint`; kilitli dosyalar → `MoveFileEx(MOVEFILE_DELAY_UNTIL_REBOOT)`.
- **Kilit tespiti:** Restart Manager (`RmStartSession`, `RmRegisterResources`, `RmGetList`) ile hangi süreç dosyayı tutuyor bul; kullanıcıya "kapat / ertele / yeniden başlat" seçeneği sun.
- **Silme sonrası doğrulama:** Registry'de hâlâ görünüyor mu, klasör gitti mi, süreç kaldı mı, yeniden tarama temiz mi? Sonucu "Removed / Still present / After restart / Kept" olarak raporla.

### 4.6 UI/UX

İyi uninstaller UI'larının ortak noktaları:

- Tek aranabilir liste; ikon, ad, yayıncı, sürüm, boyut, kurulum tarihi, kaynak (Registry/Store/Steam...).
- Satır seçince sağ panelde detay: install location, uninstall string, sertifika, sessiz kaldırma desteği, artık önizlemesi.
- Toplu seçim ve "seçilenleri kaldır" aksiyonu.
- Kaldırma öncesi **plan önizlemesi** (ne silinecek, neden, güven seviyesi).
- Canlı ilerleme: her uygulama için ayrı durum, log.
- Geçmiş + "geri al" ekranı.
- Klavye kısayolları (`Ctrl+F`, `F5`, `Delete`), erişilebilirlik (`AutomationProperties`), yüksek kontrast.
- Karanlık/aydınlık tema, Windows 11 Mica/Acrylic, Segoe UI Variable.
- Yerelleştirme: Türkçe + İngilizce başlangıç, sonra dil paketleri.

---

## 5. Önerilen Mimari (C# / .NET 8 + WPF)

> Alternatif: Rust + Tauri 2 (RID gibi). Aşağıdaki mimari C# için; Rust'ta aynı modüller `rid-core` benzeri crate'lere bölünür.

```
Uninstaller.sln
├─ src/
│  ├─ Uninstaller.Core/            (net8.0-windows, sınıf kütüphanesi)
│  │  ├─ Models/                   AppEntry, InstallSource, Evidence, JunkItem, Plan, HistoryEntry
│  │  ├─ Inventory/
│  │  │  ├─ IAppSource.cs
│  │  │  ├─ RegistryAppSource.cs   (HKLM 64/32 + HKCU + diğer kullanıcılar)
│  │  │  ├─ MsiAppSource.cs
│  │  │  ├─ StoreAppSource.cs
│  │  │  ├─ SteamAppSource.cs
│  │  │  ├─ ScoopAppSource.cs
│  │  │  ├─ ChocolateyAppSource.cs
│  │  │  ├─ PortableAppSource.cs
│  │  │  ├─ WindowsFeatureSource.cs
│  │  │  └─ WindowsUpdateSource.cs
│  │  ├─ Enrichment/               Icon, Size, Version, Certificate, InstallerType, QuietString
│  │  ├─ Uninstall/
│  │  │  ├─ IUninstallStrategy.cs
│  │  │  ├─ MsiStrategy.cs, InnoStrategy.cs, NsisStrategy.cs, StoreStrategy.cs, ScriptStrategy.cs
│  │  │  ├─ ProcessRunner.cs       (Job Object, timeout, output capture)
│  │  │  └─ UninstallService.cs    (plan → onay → çalıştır → doğrula)
│  │  ├─ Junk/
│  │  │  ├─ IJunkScanner.cs
│  │  │  ├─ InstallLocationScanner.cs, RegistryScanner.cs, ShortcutScanner.cs,
│  │  │  │  ServiceScanner.cs, TaskScanner.cs, FirewallScanner.cs, PrefetchScanner.cs
│  │  │  └─ EvidenceScorer.cs
│  │  ├─ Safety/
│  │  │  ├─ ProtectedPathPolicy.cs
│  │  │  ├─ PathCanonicalizer.cs
│  │  │  ├─ OwnershipChecker.cs
│  │  │  └─ RestorePointService.cs
│  │  ├─ Operations/
│  │  │  ├─ Quarantine.cs          (dosya + registry export + manifest)
│  │  │  ├─ FileOperations.cs      (Recycle Bin, MoveFileEx reboot)
│  │  │  ├─ RegistryOperations.cs
│  │  │  └─ Verification.cs
│  │  ├─ Monitoring/               (Faz 3: ETW + snapshot)
│  │  ├─ Startup/                  (Run keys, services, tasks)
│  │  └─ Persistence/              (SQLite: settings, history, rules, quarantine index)
│  └─ Uninstaller.App/             (WPF, MVVM)
│     ├─ Views/                    AppsView, DetailPane, ReviewDialog, ProgressView,
│     │                            HistoryView, StartupView, SettingsView
│     ├─ ViewModels/
│     ├─ Controls/                 VirtualizedDataGrid, AppIcon, ConfidenceBadge
│     └─ Themes/                   Light.xaml, Dark.xaml, Fluent renkleri
├─ src/Uninstaller.Cli/            (opsiyonel: list, scan, uninstall, restore)
├─ tests/Uninstaller.Tests/        (xUnit + FluentAssertions)
└─ docs/
```

**Temel veri modeli (`AppEntry`):**

```csharp
public sealed class AppEntry
{
    public string Id { get; init; }              // Registry key yolu veya paket kimliği
    public string DisplayName { get; init; }
    public string? DisplayVersion { get; init; }
    public string? Publisher { get; init; }
    public string? InstallLocation { get; init; }
    public string? UninstallString { get; init; }
    public string? QuietUninstallString { get; init; }
    public InstallSource Source { get; init; }   // Registry64, Registry32, HKCU, Msi, Store, Steam...
    public InstallerType InstallerType { get; init; }
    public long? EstimatedSizeBytes { get; init; }
    public DateTime? InstallDate { get; init; }
    public bool IsHidden { get; init; }
    public bool IsProtected { get; init; }
    public bool IsOrphaned { get; init; }
    public string? IconPath { get; init; }
    public CertificateInfo? Certificate { get; init; }
    public IReadOnlyList<StartupEntry> StartupEntries { get; init; }
}
```

**Kaldırma akışı:**

```
Seçim → Plan oluştur (komut + artık adayları + risk) → Kullanıcı onayı
      → Restore point + registry export
      → Vendor uninstaller (Job Object ile izle)
      → Artık taraması (kanıt + skor)
      → Onaylananları karantinaya taşı
      → Doğrulama + rapor
      → Geçmişe kaydet (geri alınabilir)
```

---

## 6. Yol Haritası

| Faz | Kapsam | Çıktı |
|---|---|---|
| **0. İskelet** | Solution, WPF kabuğu, tema, logging, ayarlar, admin manifest | Açılan boş uygulama |
| **1. Envanter + kaldırma** | Registry 64/32/HKCU, MSI, Store; ikon/boyut; arama/filtre; tek/toplu kaldırma; sessiz switch | Çalışan temel uninstaller |
| **2. Artık + güvenlik** | Kanıtlı tarama, skor, korumalı yollar, karantina, registry export, restore point, geri al | Güvenilir "derin temizlik" |
| **3. İzleme** | Snapshot diff → ETW; kurulum izi ile birebir kaldırma | Fark yaratan özellik |
| **4. Genişletme** | Startup/servis/task, Windows Features/Updates, portable, Scoop/Choco/winget, Steam, tarayıcı eklentileri | "Hepsi bir arada" |
| **5. Cila + dağıtım** | Performans, erişilebilirlik, TR/EN, portable exe, imzalama, otomatik güncelleme | Yayınlanabilir sürüm |

---

## 7. Riskler ve Tuzaklar

- **Sistemi bozma riski:** Yanlış registry/klasör silmek Windows'u açılmaz hale getirebilir. Korumalı yol politikası ve karantina zorunlu.
- **Antivirüs yanlış pozitifi:** Registry/dosya silen araçlar AV tarafından şüpheli görülür. Kod imzalama (EV sertifika) ve şeffaflık gerekir.
- **SmartScreen:** İmzasız exe "bilinmeyen yayıncı" uyarısı verir. Dağıtımda imza şart.
- **UAC / admin:** Uygulama yönetici olarak çalışmalı; Store işlemleri ve HKLM yazmaları için.
- **32/64-bit registry görünümü:** `WOW6432Node` ve `KEY_WOW64_*` doğru kullanılmazsa uygulamalar görünmez.
- **Store uygulamaları:** Bazıları sistem bileşeni; kaldırınca Store/Start Menu bozulabilir. Provisioned paketleri ayrı ele al.
- **Sürücüler:** `pnputil` ile sürücü kaldırma ayrı ve riskli bir alan; MVP'de yok.
- **Performans:** Boyut hesaplama ve ikon çıkarma pahalı; lazy/parallel yapılmazsa liste donar.
- **Yerelleştirme:** Türkçe klasör/adlarda `ToLower()` kültür sorunları; `OrdinalIgnoreCase` kullan.
- **Hukuk:** Üçüncü taraf logoları/markaları kullanma; benchmark iddialarını abartma; açık kaynak lisans uyumu (Apache-2.0/MIT).
- **Gizlilik:** Telemetri varsayılan kapalı olmalı; "hiçbir veri gönderilmiyor" mesajı güven verir.

---

## 8. Skill Araştırması (İnternetten bulunan, işimize yarayacaklar)

### 8.1 Stack'e göre kurulacak skill'ler

| Skill | Kurulum | Kullanım |
|---|---|---|
| **wpf-best-practices** (713) | `npx skills add https://github.com/jcurbelo/skills --skill wpf-best-practices` | C#/WPF/MVVM/DI/async en iyi pratikleri. WPF seçersek **şart**. |
| **winui-app** (3.8K, OpenAI) | `npx skills add https://github.com/openai/skills --skill winui-app` | WinUI 3 / Windows App SDK kurulum, bootstrap, modern Windows UX. |
| **avalonia** (291) | `npx skills add https://github.com/markpitt/claude-skills --skill avalonia` | Avalonia 11 ile çapraz platform XAML. |
| **tauri setup** (328) | `npx skills add https://github.com/dchuk/claude-code-tauri-skills --skill setting-up-tauri-projects` | Tauri 2 proje iskeleti. |
| **tauri windows** (251) | `npx skills add https://github.com/dchuk/claude-code-tauri-skills --skill customizing-tauri-windows` | Tauri'de Windows'a özgü pencere/efektler. |
| **native-feel-cross-platform-desktop** (734) | `npx skills add https://github.com/yetone/native-feel-skill --skill native-feel-cross-platform-desktop` | WebView tabanlı masaüstü uygulamasının "native hissettirmesi" için mimari ve tuzaklar. Tauri seçersek. |
| **windows-desktop-e2e** (7.7K) | `npx skills add https://github.com/affaan-m/ecc --skill windows-desktop-e2e` | pywinauto + UI Automation ile WPF/WinForms/Win32 E2E testleri. **Her stack'te faydalı.** |
| **windows-ui-automation** (1.4K) | `npx skills add https://github.com/martinholovsky/claude-skills-generator --skill windows-ui-automation` | UI Automation ile pencere/ kontrol otomasyonu; uninstaller otomasyonu ve test için. |

### 8.2 Bu ortamda zaten kurulu, doğrudan kullanacağımız skill'ler

| Skill | Kullanım |
|---|---|
| **ui-ux-pro-max** | 80 stil, 194 palet, 74 font çifti, 141 UX kuralı, masaüstü UI verisi. Tasarım sistemi ve ekran tasarımı için. |
| **ui-design** | UX Pilot canvas'ında ekran tasarlayıp sonra kodlama. (UX Pilot MCP gerekir.) |
| **design-taste-frontend** | Uygulamanın tanıtım/landing sayfası için (figma.com/x.ai seviyesi). |
| **frontend-design** | Seçkin, şablon olmayan görsel yön. |
| **impeccable** | UI kritiği, hiyerarşi, tipografi, erişilebilirlik, edge case'ler. |
| **web-design-guidelines** | UI kodunu Web Interface Guidelines'a göre denetleme (web kısmı için). |
| **web-quality-audit** | Site/landing performans, erişilebilirlik, SEO denetimi. |
| **animate** / **apple-design** | Mikro etkileşimler, akıcı geçişler, fizik tabanlı motion. |
| **reverse-engineer-anything** | Sadece açık kaynak/izinli hedeflerde dosya formatı ve installer yapısı incelemek için; ticari kapalı kaynak ürünleri decompile etmek için **kullanmayacağız**. |

> Not: Bu skill'lerin bir kısmı web/React odaklı. WPF için asıl fayda `wpf-best-practices` + `ui-ux-pro-max` + `impeccable` üçlüsünden gelir. Tauri seçilirse web skill'lerinin tamamı devreye girer.

---

## 9. Karar Bekleyen Sorular

1. **Stack:** C# WPF mi, WinUI 3 mü, Rust+Tauri mi, Avalonia mı?
2. **Kapsam:** MVP mi, "dengeli" mi, Uninstalr tarzı agresif mi?
3. **Güvenlik modeli:** Her şeyi karantinaya al + geri al mı, yoksa sadece resmi uninstaller mı?
4. **UI tarzı:** Modern Fluent mi, yoğun güç kullanıcı tablosu mu, minimal portable mı?
5. **Dağıtım:** Tek portable exe mi, installer + otomatik güncelleme mi?
6. **Dil:** Sadece Türkçe mi, TR+EN mi?
7. **Hedef:** Kişisel kullanım mı, açık kaynak GitHub projesi mi, ticari ürün mü?
8. **Test:** Bu makinede güvenli test uygulamalarıyla mı, yoksa VM'de mi?

---

## 10. Kaynaklar

- BCU: https://github.com/BCUninstaller/Bulk-Crap-Uninstaller · https://www.bcuninstaller.com/
- RID: https://github.com/Buggo404/RID-Uninstaller
- BHUninstaller: https://github.com/wpexpertinbd/BHUninstaller
- UniGetUI: https://github.com/marticliment/UniGetUI
- Uninstalr: https://uninstalr.com/ · benchmark: https://uninstalr.com/blog/windows-uninstaller-performance-comparison-2026/
- Revo: https://www.revouninstaller.com/ · Geek: https://geekuninstaller.com/ · IObit: https://www.iobit.com/en/advanceduninstaller.php · HiBit: https://www.hibitsoft.ir/Uninstaller.html
- Microsoft VisualStudioUninstaller: https://github.com/microsoft/VisualStudioUninstaller
- Windows Installer API: https://learn.microsoft.com/windows/win32/msi/installer-functions
- AppX PackageManager: https://learn.microsoft.com/uwp/api/windows.management.deployment.packagemanager
- DISM API: https://learn.microsoft.com/windows-hardware/manufacture/desktop/dism/dism-api-reference
- Restart Manager: https://learn.microsoft.com/windows/win32/rstmgr/restart-manager-portal
- ETW: https://learn.microsoft.com/windows/win32/etw/event-tracing-portal
- Skills: https://skills.sh/
