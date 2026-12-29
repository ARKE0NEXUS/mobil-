# Mobil İşletim Sistemi kullanıcı kılavuzu

> Mobil İşletim Sistemi (Pardus 25 tabanlı) etkin geliştirme aşamasındadır.
> Günlük kullanılan tek telefonunuza kurmayın. Acil arama (112) ve VoLTE henüz
> gerçek cihazda **sınanmadı**.

## İlk açılış

- Kullanıcı adı: `pardus`. Varsayılan PIN/parola: `147147`.
- Kilit ekranında PIN'i girin. **Hoş Geldin** uygulaması açılır ve sizden
  varsayılan parolayı değiştirmenizi ister. Parolayı değiştirene kadar
  bu uyarı her açılışta görünür. Varsayılan parola herkesçe bilinir;
  telefonunuzu korumak için mutlaka değiştirin.
- İlk açılışta kök dosya sistemi kendiliğinden bölümün tamamına genişler.
  Bu yalnızca bir kez olur ve birkaç saniye sürer.
- Arayüz, saat dilimi (`Europe/Istanbul`), Wi-Fi düzenleme alanı (`TR`) ve klavye Türkçedir.

## Arayüz (Phosh)

| Ne yapmak istiyorsunuz | Nasıl |
|---|---|
| Uygulama listesini açmak | Ekranın altından yukarı kaydırın |
| Hızlı ayarlar (Wi-Fi, mobil veri, parlaklık, el feneri) | Ekranın üstünden aşağı kaydırın |
| Açık uygulamalar arasında geçiş | Alttan yukarı kaydırıp bekleyin |
| Uygulamayı kapatmak | Açık uygulamalar görünümünde kartı yukarı atın |
| Ekran klavyesi | Metin alanına dokunun; alttaki klavye simgesiyle açılır/kapanır |
| Ekranı kilitlemek | Güç düğmesine kısa basın |
| Kilitliyken acil arama (112) | Kilit ekranındaki "Acil durum (112)" düğmesi (gerçek telefonda henüz doğrulanmadı) |

## Özgün Arayüz: Mobil İşletim Sistemi kabuğu (`pardusm-kabuk`)

Mobil İşletim Sistemi'nin Horizon tasarım dilindeki özgün Wayland kabuğu imajda kuruludur (`--kabuk` / `PARDUSM_SHELL=1` ile doğrudan açılabilir veya uygulama ızgarasından geçilebilir):

| Ne yapmak istiyorsunuz | Nasıl |
|---|---|
| Kabuğa geçmek / Phosh'a dönmek | İzgaradan **Mobil İşletim Sistemi kabuğu** (`Phosh'a dön` ile geri dönüş) |
| Kilidi açmak | PIN'inizi tuşlayıp ✓'ye dokunun; harfli parola için **Harfli parola** (3 hatada artan bekleme uygulanır) |
| Acil durum / 112 ve tıbbi kart | Kilit ekranındaki acil düğmesine dokunun (veriler **Sistem Merkezi**'nden düzenlenir) |
| Hızlı Ayarlar ve Bildirimler | Üst durum çubuğuna dokunun (Wi-Fi, Bluetooth, Uçak, Sessiz, Fener, Paylaşım, parlaklık ve PipeWire ses) |
| Wi-Fi (gizli ağ, `eduroam`, WPA3-SAE, QR) | Hızlı Ayarlar → **Wi-Fi ağları** satırından ağ ekleyin, kurumsal (`EAP-TLS`/`PEAP`) bağlanın veya sıcak nokta QR kodu paylaşın |
| Bluetooth eşleştirme ve pil | Hızlı Ayarlar → **Bluetooth cihazları** (kilitliyken eşleştirme reddedilir) |
| Kamera ve QR okuyucu | Hızlı Ayarlar veya kilit ekranı üzerinden açıp Wi-Fi / TOTP / URL QR kodlarını okuyun |
| Ana ekran & Uygulama arama | Alt gezinme çubuğundan yukarı kaydırın; arama kutusuna Türkçe (`isik` → `Işık`) yazın |
| Son uygulamalar | Alt çubuğu kaydırın veya yukarı sürükleyin; açık pencereler arasında geçin ya da kapatın |

## Hazır uygulamalar ve araçlar

- **Sistem ve Kullanıcı Uygulamaları:** Telefon (`gnome-calls`), Mesajlar (`chatty`), Kişiler, Web (tarayıcı),
  Dosyalar, Metin Düzenleyici, Hesap Makinesi, Hava Durumu, Saatler (alarm,
  kronometre), Takvim, Haritalar, Kamera, Resim Görüntüleyici, Belge
  Görüntüleyici (PDF), Video Oynatıcı, Müzik, Ses Kaydedici, Konsol, E-posta
  (Geary), **Hoş Geldin**, **Sistem Merkezi** (`pardusm-merkez`) ve Yazılım (Flatpak/Flathub).
- **Komut satırı sistem yardımcıları (ana hat Linux):**
  - `pardusm-tani [--mainline | --android | --health | --report]` — donanım, A/B ve güvenlik tanısı
  - `pardusm-guc --status` / `--profile <powersave|balanced|performance>` — `s2idle` derin uyku ve CPU güç profili
  - `pardusm-charge-guard --status` — ana hat `%80` pil şarj limiti ve termal koruma
  - `pardusm-apn --list` / `--lookup <mccmnc>` — Turkcell (`28601`), Vodafone TR (`28602`), Türk Telekom (`28603`/`28604`) APN & 464XLAT ayarları
  - `pardusm-android-uyum --check` / `--prepare` — Halium olmadan saf ana hat `binderfs` + Mesa Waydroid denetimi

## Güncellemeler ve güvenlik

- **Güvenlik güncellemeleri kendiliğinden kurulur.** Bunun için telefonun
  şarjda olması ve ölçülü olmayan (ör. Wi-Fi) bir bağlantıda olması gerekir;
  mobil veriniz harcanmaz. Telefon kendiliğinden yeniden başlamaz.
- Diğer güncellemeler için **Yazılım → Güncellemeler** sayfasını kullanın
  ya da uçbirimde: `sudo apt update && sudo apt full-upgrade`.
- **Güvenlik duvarı ve USB kilidi** varsayılan olarak açıktır: dışarıdan gelen
  bağlantılar `nftables` ile reddedilir ve ekran kilitliyken yeni USB veri
  aygıtları engellenerek yalnızca şarj modunda tutulur. İnternette gezinmek,
  arama, mesaj ve USB ağı (`172.16.42.1`) etkilenmez. Kapatmak için (önerilmez):
  `sudo systemctl disable --now pardusm-guvenlik-duvari`.

## Bilgisayara USB ile bağlanmak

Telefonu USB kablosuyla bilgisayara takın (`pardusm-usb-ag`). Bilgisayarda
yeni bir ağ bağlantısı görünür ve adres kendiliğinden alınır. Telefonun adresi
`172.16.42.1`'dir. SSH ile girmek için telefonda önce
`sudo apt install openssh-server` kurun, sonra bilgisayardan:
`ssh pardus@172.16.42.1`. SSH yalnızca USB bağlantısından açıktır.

## Sorun giderme

- **Donanım tanı aracı:** Uçbirimde `pardusm-tani` komutu modem, SIM,
  mobil veri, Wi-Fi, ses, Bluetooth, pil ve sensörleri denetler ve elle
  denenecek adımları listeler. Hiçbir ayarı değiştirmez. Hata
  bildirirken çıktısını ekleyin.
- **Kilit ekranı açılmıyor:** PIN'i değiştirdiyseniz yeni PIN'i kullanın.
  Varsayılan `147147`'dir.
- **Mobil veri çalışmıyor:** Ayarlar → Mobil Ağ'da APN ayarını denetleyin
  ya da `pardusm-apn --lookup <mccmnc>` ile operatör ayarını uygulayın.

## Sık sorulan sorular

**WhatsApp, banka uygulamaları ya da Android uygulamaları çalışır mı?**
Mobil İşletim Sistemi saf bir Linux dağıtımıdır (**Halium / Android çekirdeği kullanmaz**).
Banka uygulamaları ve Google Play Integrity gerektiren yazılımlar çalışmaz.
Günlük Android uygulamaları için ana hat Linux çekirdeğinin yerleşik `CONFIG_ANDROID_BINDERFS`
desteğini kullanan isteğe bağlı **Waydroid** kapsayıcısı hedeflenmiştir; hazır
durumu `pardusm-tani --android` ile denetlenir, kurulumu `sudo apt install waydroid && sudo pardusm-android-uyum --prepare`
komutuyla hazırlanır. Halium + Waydroid çakışması yaşanmaz; ana çekirdek saf ana hat Linux olarak kalır.

**Hangi telefonlara kurulabilir?**
Snapdragon 845 işlemcili bazı modellere (OnePlus 6/6T, Xiaomi Poco F1
vb.; liste için [cihazlar/sdm845/KURULUM.md](../cihazlar/sdm845/KURULUM.md)),
`x86_64` UEFI tablet/akıllı tahtalara (`amd64-uefi`) ve bilgisayarda sanal
cihaza (QEMU `arm64`/`amd64`). Durum çizelgesi: [CIHAZLAR.md](CIHAZLAR.md).

**Android'e geri dönebilir miyim?**
Evet. Üreticinin resmî Android imajını fastboot ile yeniden yazarak
dönebilirsiniz. Ayrıntılar `KURULUM.md` dosyasının sonundadır.

**Kişisel verilerim bir yere gönderiliyor mu?**
Hayır. Sistem telemetri içermez ve veri toplamaz. Yalnızca güncelleme denetimi
için Pardus ve proje deposuna bağlanır.

**Resmî bir Pardus ürünü mü?**
Hayır. Pardus 25 üzerine kurulmuş açık kaynak (`GPL-3.0-or-later`)
bir işletim sistemidir. TÜBİTAK ULAKBİM'in resmî ürünü değildir.

**Kaynak koduna nereden ulaşabilirim?**
[docs/KAYNAK-KODU.md](KAYNAK-KODU.md).
