# Kendi tabanımız (kaynaktan derlenen sistem)

**Karar (proje sahibi, 2026-12-29):** Mobil İşletim Sistemi'nin altında Pardus ya da başka bir
dağıtım olmayacak. Android'de olduğu gibi yalnızca Linux çekirdeği alınır; üstündeki sistem
kaynaktan derlenir, salt okunur tek imaj olarak dağıtılır ve bütün olarak güncellenir.

Derleme aracı **Yocto Project 6.0 `wrynose`** (LTS). Yocto bir dağıtım değil, dağıtım *üretme*
aracıdır: hangi yazılımın hangi sürümle ve nasıl derleneceğine `taban/` altındaki tarifler karar verir.

## Bugünkü durum

| Aşama | İçerik | Durum |
|---|---|---|
| T1 | Konsol tabanı: çekirdek, systemd, salt okunur kök, `/data`, güvenlik duvarı | derleme ve QEMU testi `Taban` iş akışında |
| T2 | Grafik: Mesa, Qt 6 (QML yok), `phoc`, `pardusm-kabuk` | tarifler yazıldı, derlenmedi |
| T3 | Ağ ve telefon: NetworkManager, ModemManager, BlueZ, PipeWire, ekran klavyesi | tarifler yazıldı, derlenmedi |
| T4 | Uygulamalar: Sistem Merkezi, Hoş Geldiniz, Telefon ve Mesajlar (Rust + Slint) yazıldı; gerçek modemle denenmedi; tarayıcı, Flatpak başlamadı | sürüyor |
| T5 | A/B imaj güncelleme, `dm-verity`, imzalı açılış, şifreli `/data` | başlamadı |
| T6 | Gerçek cihazlar: `amd64-uefi`, Snapdragon 845 | başlamadı |

T4 bitene kadar **kullanılabilir imajlar eski Pardus 25 tabanıyla** (`build.sh`) üretilir. İki yol yan
yana durur; eski yol yeni taban aynı testleri geçince kaldırılır.

## Dizinler

- `taban/kas.yml` — katmanlar (commit'e sabitli) ve derleme ayarları; `taban/kas-kabuk.yml` bunun
  üstüne Qt'yi ve kabuğu ekler.
- `taban/meta-mobil/` — kendi katmanımız: `conf/distro/mobil.conf` (sistem ilkesi), imaj ve paket tarifleri.
- `taban/qemu-test.sh` — beş açılış: ilk açılış, kalıcılık, fabrika ayarına dönüş (iki açılış), veri
  bölümü yokken açılış. `IMAGE=mobil-image-shell` ile servisler de denetlenir.
- `taban/qemu-kabuk-test.sh` — kilit ekranı, yanlış PIN, doğru PIN, ana ekran görüntüleri.
- `uygulamalar/mobil/` — kendi uygulamalarımız: `core` (saf mantık), `settingsd` (PIN, güvenlik duvarı ve fabrika
  ayarı için ayrıcalıklı servis), `telephonyd` (arama ve mesaj servisi), `kit` (ortak arayüz parçaları), `center` ve `phone`
  (Slint arayüzleri). Bağımlılık listesi `scripts/update-crates.sh` ile üretilir.

Yeni tabanın ayar, güç, operatör ve güvenlik duvarı dosyaları `mobil-*` adıyla kendi tariflerinin içindedir; `paketler/`
altındaki eski paketlere bağlı değildir. Kabuğun kaynak dizini ve ikilisi şimdilik `pardusm-kabuk` adını taşır; eski
taban kaldırılırken yeniden adlandırılacak.

## Ayrıcalıklı işlemler

Arayüzler kök yetkisi almaz. `mobil-settingsd` sistem veri yolunda dinler, her değişiklikte **mevcut PIN'i** ister,
kullanıcıyı veri yolundan öğrenir ve beşinci yanlış denemeden sonra bekleme süresini ikiye katlar (30 saniye – 1 saat).

## Telefon ve mesajlar

`mobil-telephonyd` kullanıcının oturumunda sürekli çalışır ve ModemManager ile konuşan tek bileşendir. Telefon ve
Mesajlar uygulaması ile kilit ekranı ona oturum veri yolundan (`io.github.arke0nexus.mobil.Telephony`) bağlanır; bu
yüzden uygulama kapalıyken de arama ve mesaj gelir, telefon kilitliyken arama yanıtlanır ve 112 aranır.

- Modem yetkisi yalnızca arama, mesaj, ağ kodu ve SIM PIN içindir (`50-mobil-telephony.rules`).
- Gelen mesaj önce diske yazılır, sonra modemden silinir. Kayıtlar kullanıcının ev dizininde düz metindir.
- **Çift SIM** iki biçimde desteklenir. İki modem varsa iki kart da aynı anda çalışır; arama ve mesaj için ayrı
  varsayılan seçilir, tek bir arama ya da mesaj için kart değiştirilebilir. Tek modemde iki yuva varsa aynı anda tek
  kart çalışır; "SIM kartlar" sayfasından ötekine geçilir ve modem yeniden başlar.
- Kart adları ve varsayılanlar `sims.tsv` dosyasındadır; kayıtlar kartı üzerindeki numarayla (ICCID) tanır. Seçilen kart
  kullanılamıyorsa servis başka karta geçmez, hata verir. Acil aramada ise önce hizmeti en iyi olan modem, olmazsa öteki
  denenir.
- **Numara engelleme:** liste `blocked.tsv` dosyasındadır; tam numara, gönderen adı ya da başlangıç (`0850*`) olabilir, gizli
  numaralar ayrıca engellenir. Engellenen arama çalmadan reddedilir ve son aramalarda "Engellendi" olarak görünür. Mesaj
  silinmez: sessizce saklanır, konuşma engel kalkana kadar gizlenir. Rehberdeki kişiler başlangıç kuralından etkilenmez.
  Acil numaralar engellenemez; acil aramadan sonraki 48 saat kimse engellenmez, çünkü ekipler geri arayabilir.
- **Mesaj yedeği:** Mesajlar → Yedekle ve içe aktar. Dosya Android'deki SMS Backup & Restore uygulamasının XML biçimindedir; servis
  `ImportMessages` ile yalnızca burada olmayan mesajları ekler. Dosya şifresizdir, sayfa bunu söyler.
- **Acil durum uyarıları:** telefon servisi hücre yayınının 4370-4379 kanallarını dinler (dil Türkçe değilse 4383-4392'yi de);
  4370 devletin uyarısı, 4371-4378 hayati uyarı, 4379 kayıp kişi (kaynak: Android'in Türkiye ayarı). Deneme kanalları dinlenmez.
  İlk ikisi ekranı kaplar (`x-mobil.emergency`, kabuk bunu yalnızca telefon servisinden kabul eder) ve telefon sessizdeyken de
  çalar; kayıp kişi uyarısı kritik bildirimdir. Hepsi Mesajlar'da saklanır; aynı uyarının tekrarı 24 saat yeniden gösterilmez.
- **Operatör kodları:** `*123#` gibi kodlar `RunCode` ile çalışır. Yanıt bir menüyse `AnswerCode` seçimi gönderir, `CancelCode`
  oturumu kapatır; açık kalmış menü sonraki kodu engellemez. Operatörün kendi gönderdiği metin bildirim olur; dokununca Telefon
  `--operator-text` ile açılır ve `OperatorText`'i gösterir.
- **Arama bekletme hizmeti:** ayarı operatör tutar; `CallWaiting`/`SetCallWaiting` her SIM için ağa sorar ve değiştirir.
  Operatör yanıt vermezse anahtar kapalı görünmez, "yanıt vermedi" yazar.
- **Hazır mesajlar:** Telefon › Son aramalar › Arama ayarları'nda dört ret mesajı değiştirilebilir (en çok 100 karakter,
  boş kayıt ilk metni geri getirir). `ReadyMessages`/`SetReadyMessage` ile okunur ve yazılır; arama ekranı ve kilit ekranı
  aynı metinleri gösterir.
- **Kilit ekranı:** gelen arama hazır bir mesajla reddedilebilir; mesaj aramanın geldiği SIM'den gider, gönderilemezse
  bildirim çıkar. SIM kart kilitliyse saatin yanında "SIM kilitli" düğmesi görünür; PIN, PUK ve yeni PIN oradan girilir.
  Bu sayfa kendiliğinden açılmaz: o sırada yazılan telefon PIN'i karta gidip bir deneme hakkı yakardı. Biçimi yanlış
  kod karta gönderilmez, PUK yalnızca kart PUK beklerken gönderilir (10 yanlış PUK kartı kalıcı olarak bozar).
- Görüşme sürerken gelen ikinci arama zil yerine kısa bir uyarı sesi verir. `Answer` ilk aramayı beklemeye alıp ikincisini
  açar, `SwitchCalls` iki arama arasında geçer ya da tek aramayı bekletip sürdürür, `OtherCall` arkada bekleyen aramayı
  bildirir. Görüşürken başka bir numara da aranabilir: ilk arama beklemeye alınır, yeni arama yapılamazsa geri açılır.
  İki aramadan fazlası açılmaz. Acil arama beklemeye alınmaz ve başka bir arama onun önüne geçmez.
- `telephonyd/tests/fake_modem.rs` sahte bir ModemManager ile servisi uçtan uca sınar; gerçek modem gerektirmez.
- **Eksikler:** arama sesinin yönlendirilmesi, hoparlör ve sessiz düğmeleri, MMS, SIM başına
  zil sesi ve renk, mobil veri için SIM seçimi (NetworkManager).
  Ses yönlendirme cihaza bağlıdır ve T6'da ele alınacaktır.

## Disk düzeni

| Bağlama noktası | Kaynak | Yazılabilir mi |
|---|---|---|
| `/` | EROFS (LZ4) kök imajı | hayır; dosya sistemi yazmayı desteklemez |
| `/data` | `mobil-veri` etiketli ext4 bölümü | evet |
| `/etc` | imajdaki `/etc` + `/data/overlay-etc` katmanı | evet; fabrika ayarında katman silinir |
| `/var`, `/home` | `/data/var`, `/data/home` | evet |

Bağlamaları `systemd`'den önce çalışan `taban/meta-mobil/files/preinit.sh.in` kurar. Veri bölümü
bulunamazsa sistem geçici bellekle yine açılır; o oturumda yazılanlar kaybolur.

**Fabrika ayarları:** `mobil-factory-reset --yes` veri bölümüne bir işaret bırakıp yeniden başlatır; silme,
`systemd` başlamadan önce yapılır. Yarıda kesilirse sonraki açılışta baştan başlar.

Cihazda paket yöneticisi (`apt`, `dpkg`, `opkg`) yoktur.

## Bu kararın bedeli

- **Güvenlik yamaları bize ait.** Yocto LTS dalı düzeltmeleri Nisan 2030'a kadar yayımlar; sabit
  commit'leri düzenli yükseltmek ve yeniden derlemek gerekir (en az ayda bir).
- **Derleme ağırdır.** Yocto 140 GB disk ve 32 GB bellek önerir. GitHub'ın ücretsiz derleyicileri
  bunun altında; bu yüzden `rm_work`, ortak önbellek ve aşamalı imajlar kullanılır. T4'ten itibaren
  ayrı bir derleme makinesi gerekebilir.
- **Dil ve arayüz (karar, 2026-12-29):** kabuk C++/Qt 6 Widgets olarak kalır; yeni uygulamalar Rust + Slint ile yazılır.
- **Qt:** 6.8 LTS'in son yamaları yalnızca Qt'nin ticari deposunda olduğu için açık dal olan 6.11
  kullanılır; destek süresi kısadır, sürüm izlenmelidir.

## Derleme

```sh
pip install kas==5.5
kas build taban/kas.yml          # konsol tabanı
kas build taban/kas-kabuk.yml    # kabuklu imaj
taban/qemu-test.sh build/tmp/deploy/images/qemux86-64
```

Çalışma dizininin yolu ASCII olmalı ve dosya sistemi büyük/küçük harfe duyarlı olmalıdır.
