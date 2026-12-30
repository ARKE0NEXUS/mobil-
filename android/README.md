# Android denemesi

Bugünkü sistem (Yocto tabanı ve Qt kabuğu) kendi dallarında duruyor. Bu klasör, aynı görünümü
**Android üzerinde** deniyor. Önce ekranlar normal Android uygulaması olarak yazılır, Android'in
tamamı (AOSP) en son derlenir.

| Modül | Ne işe yarar |
|---|---|
| `kit` | Ortak renkler, yazı tipi (Inter), simgeler, bileşenler ve duvar kâğıdı |
| `home` | Ana ekran: tarih, saat, sonraki alarm, uygulama sayfaları, arama, dok |
| `center` | Sistem Merkezi: koruma durumu, ayarlara kısayollar, telefon hakkında |

## Telefonda denemek

1. GitHub'da **Actions → Android → son çalışma → denemelik-apk** dosyasını indirip açın.
2. `home-debug.apk` ve `center-debug.apk` dosyalarını telefona kopyalayıp dokunun.
   Android "bilinmeyen kaynak" izni ister.
3. **Ana Ekran** uygulamasını açın. Bu hâliyle yalnızca bir uygulamadır, telefonunuzun kendi ana ekranı değişmez.
4. Sürekli kullanmak isterseniz: **Sistem Merkezi → Ana ekran**. Geri dönmek için aynı yerden eski ana ekranı seçin.
5. Vazgeçerseniz iki uygulamayı kaldırın. Telefonda başka hiçbir şey değişmez.

Denemelik APK'lar her derlemede geçici bir anahtarla imzalanır. Yenisini kurarken "uygulama yüklenmedi"
derse önce eskisini kaldırın.

Uygulamalar internet izni istemez.

## Derlemek

JDK 21, Android SDK 36 ve Gradle 8.14.3 ile:

    gradle assembleDebug testDebugUnitTest lintDebug

Ekran resimleri her modülün `build/screens` klasörüne yazılır.
