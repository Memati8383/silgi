# Silgi GUI E2E testleri

Bu paket, gerçek `silgi-slint.exe` penceresini UI Automation (pywinauto) ile
sürer. Ekran görüntüsü karşılaştırması değildir: düğmelere gerçek fare
tıklaması gönderilir, metin kutularına gerçek klavye girişi yapılır ve sonuçlar
hem arayüzden hem de `settings.json` / `history.json` dosyalarından doğrulanır.

## Gereksinimler

- Windows 10/11, açık ve kilitli olmayan bir masaüstü oturumu
- Rust araç zinciri (`cargo`)
- Python 3.10+ ve paketler:

```powershell
python -m pip install -r test/gui/requirements.txt
```

## Derleme ve çalıştırma

```powershell
cd src-tauri
cargo build --bin silgi-slint
cd ..
python -m pytest test/gui -v
```

Varsayılan olarak `src-tauri\target\debug\silgi-slint.exe` kullanılır. Release
ikili dosyasını denemek için:

```powershell
$env:SILGI_APP_PATH = "src-tauri\target\release\silgi-slint.exe"
python -m pytest test/gui -v
```

## Test izolasyonu

- Her test kendi veri klasörünü kullanır: `SILGI_DATA_DIR` geçici dizine
  yönlendirilir, içine bilinen varsayılanlarla bir `settings.json` yazılır.
  Böylece `%LOCALAPPDATA%\Silgi` içindeki gerçek ayarlar okunmaz/değiştirilmez.
- `test/fake-app.ps1` yalnızca HKCU altında `SilgiTestApp` kaydı, bir klasör ve
  bir Run girdisi oluşturur; yönetici izni gerekmez. Testler bittikten sonra
  `-Remove` ile hepsi silinir.
- Onayı iptal testi hiçbir şeyin silinmediğini kayıt defterinden doğrular.
- Gerçek kaldırma testi sahte uygulamayı kaldırır, `history.json` kaydını ve
  karantina oturumunu kontrol eder.

## Kapsam

| Dosya | Kapsam |
| --- | --- |
| `test_smoke.py` | Pencere açılışı, gösterge paneli, 12 sekmenin tamamına geçiş, kenar çubuğu daralt/genişlet |
| `test_settings.py` | Ayar kaydı, yeniden başlatma sonrası geri yükleme, hızlı ardışık değişiklikler, 900x600 minimum boyutta gezinme ve kaydırma |
| `test_uninstall.py` | Arama, onay penceresi, iptal, gerçek kaldırma, geçmiş kaydı, kalıntı karantinası, büyük/küçük harf duyarsız arama |

## Sorun giderme

- **Pencere bulunamıyor:** Uygulamayı elle bir kez çalıştırıp açıldığını
  doğrulayın. Uzaktan masaüstü oturumları kilitliyken UI Automation çalışmaz.
- **Tıklama etkisiz:** Slint erişilebilirlik ağacı salt okunurdur; bu yüzden
  testler UIA `Invoke` yerine gerçek fare olayı kullanır. Başka bir pencere
  öne geçerse testler pencereyi yeniden öne getirir.
- **Kaldırma testi başarısız:** `history.json` içindeki `status` ve `log`
  alanına bakın; ayrıca `test/fake-app.ps1 -Remove` ile kalıntıları temizleyin.
- **Yavaş makine:** Bekleme süreleri cömert tutuldu (kaldırma için 120 sn).
  Gerekirse `pytest.ini` içindeki `timeout` değerini artırın.
