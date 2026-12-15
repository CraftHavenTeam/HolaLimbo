# Hola Limbo

Minecraft Java için Rust ile geliştirilen bağımsız bekleme sunucusu. Oyuncu girişi, sunucu listesi, oyuncu sınırı, karşılama mesajı ve keep-alive desteği içerir. Sunucu dünyayı simüle etmez.

## Başlatma

Depo kökünde `cargo run --release --locked` çalıştırın. Windows derlemesi mevcutsa aynı klasörden `.\dist\holalimbo.exe` komutunu da kullanabilirsiniz. İlk açılışta çalışma dizininde `config.toml` oluşturulur. Ayarları değiştirdikten sonra sunucuyu yeniden başlatın.

Varsayılan adres `127.0.0.1:25566`. Doğrudan bağlantıda Mojang oturumu doğrulanmaz. Bu modu yalnızca yerel test için kullanın. Örnek ayarlar [config.example.toml](config.example.toml) dosyasındadır.

## Velocity Modern

Velocity ile aynı makinede çalıştırırken `velocity.toml` içindeki mevcut ayarları güncelleyin. Aynı bölüm başlığını iki kez eklemeyin.

```toml
player-info-forwarding-mode = "modern"
forwarding-secret-file = "forwarding.secret"

[servers]
limbo = "127.0.0.1:25566"
```

Hola Limbo tarafında `config.toml` içindeki bölümü düzenleyin.

```toml
[velocity]
enabled = true
secret_file = 'D:\Velocity\forwarding.secret'
```

Dosya yolunu kendi Velocity kurulumunuza göre ayarlayın. Göreli yollar çalışma dizinine bağlıdır. Anahtarı Git'e eklemeyin. Bu modda HMAC-SHA256 imzası ve kullanıcı adı doğrulanır. Sunucu, geçersiz imzaları ve 1.13 öncesi doğrudan protokolleri reddeder. [Velocity belgeleri](https://docs.papermc.io/velocity/player-information-forwarding/)

## Uyumluluk

Java 1.7.2–26.4 aralığındaki 53 protokol kimliği için deneysel paket desteği bulunur. Snapshot ve Bedrock kapsam dışıdır. 1.20.5 ve sonrası istemcinin yerleşik Minecraft veri paketini onaylamasını gerektirir. Dünya kayıtları sınırlıdır. Gerçek istemcilerde dünya yükleme ve sürüm geçişleri henüz doğrulanmadı. Özellikle 26.2–26.4 paket eşlemeleri ek doğrulama gerektirir.

Schematic, Floodgate, BungeeCord, skin aktarımı, sıkıştırma, komutlar, boss bar ve özel TAB listesi henüz uygulanmadı.

## Testler

```sh
cargo test --release --locked
cargo build --release --locked
node tests/smoke.mjs target/release/holalimbo
```

Windows'ta son komutta çalıştırılabilir dosyanın sonuna `.exe` ekleyin. Özel Cargo hedef dizini kullanıyorsanız yolu değiştirin. Node.js 20+ testi geçici bir klasörde iki sunucu başlatır. TCP üzerinden giriş, modern yapılandırma, imzalı profil, hatalı imza, eski istemci reddi ve keep-alive akışlarını kontrol eder. Test istemcisi tüm NBT alanlarını ve paket kimliklerini bağımsız olarak doğrulamaz.

Protokol bilgileri için [Minecraft Wiki](https://minecraft.wiki/w/Java_Edition_protocol/Packets), [minecraft-data](https://github.com/PrismarineJS/minecraft-data) ve [mcmeta](https://github.com/misode/mcmeta) kullanıldı.
