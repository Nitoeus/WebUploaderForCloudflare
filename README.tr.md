<div align="center">
  <img src="ui/assets/icon.svg" alt="" width="88" height="88" />
  <h1>Web Uploader for Cloudflare</h1>
  <p>Cloudflare Workers ve Pages sitelerinizi tek bir Windows panelinden yayınlayın ve izleyin.</p>
  <p>
    <a href="https://github.com/Nitoeus/WebUploaderForCloudflare/releases/latest"><strong>İndir</strong></a> ·
    <a href="CHANGELOG.md">Sürüm geçmişi</a> ·
    <a href="LICENSE">GPL-3.0</a>
  </p>
  <p><a href="README.md">English</a> · <strong>Türkçe</strong></p>
  <img src="docs/images/tr.png" alt="Web Uploader for Cloudflare" width="860" />
</div>

> Bu bağımsız bir projedir. Cloudflare, Inc. ile bağlantısı yoktur ve onun tarafından desteklenmez.

## Özellikler

- **Yayınlama:** derleme, yükleme ve denetleme tek tıkla; canlı günlük ve iptal düğmesiyle.
- **İzleme:** erişilebilirlik, yanıt süresi ve sertifika bitişi kendiliğinden denetlenir.
- **Yayınlanmamış değişiklikler:** son yayından beri değişen dosyaları sayar.
- **Türkçe ve İngilizce**; açık, koyu ya da sistem teması.

Başka yerde duran siteler izlenebilir ama yayınlanamaz.

## İndirme

Windows 10 ya da 11 (64 bit) ve WebView2 (yoksa kurulum ekler) gerekir. [Son sürüm](https://github.com/Nitoeus/WebUploaderForCloudflare/releases/latest) sayfasından birini indirin:

| Dosya | |
| --- | --- |
| `Web-Uploader-for-Cloudflare-Setup-*.exe` | Kurulum, yönetici izni istemez |
| `Web-Uploader-for-Cloudflare-Portable-*.exe` | Taşınabilir, kurulum gerektirmez |

Dosyalar imzalı değildir, bu yüzden Windows SmartScreen uyarı gösterebilir. İndirdiğiniz dosyayı aynı sürümdeki `SHA256SUMS.txt` ile karşılaştırabilirsiniz:

```powershell
Get-FileHash .\Web-Uploader-for-Cloudflare-Setup-*.exe
```

Yayınlamak için [Node.js](https://nodejs.org) da gerekir, çünkü yükleme Cloudflare'in kendi `wrangler` aracıyla yapılır. Git isteğe bağlıdır; yoksa değişiklikler dosya tarihinden bulunur.

## Kullanım

1. **Ayarlar** düğmesine basıp Workers ya da Pages düzenleme izni olan bir Cloudflare API token'ı girin.
2. **Site ekle** düğmesine basın, adresini yazın ve klasörünü seçin.
3. Sitenin kartındaki **Derle ve yayınla** düğmesine basın.

## Güncelleme

Web Uploader for Cloudflare açılışta ve günde bir kez GitHub'da yeni sürüm olup olmadığına bakar ve yalnızca haber verir. Siz **Güncelle** düğmesine basmadan hiçbir şey indirilmez; kurulum dosyası çalıştırılmadan önce SHA-256 değeriyle doğrulanır. Taşınabilir sürüm bunun yerine indirme sayfasını açar.

<p align="center"><img src="docs/images/update-tr.png" alt="Güncelleme paneli" width="860" /></p>

## Güvenlik ve gizlilik

- API token'ı Windows DPAPI ile şifrelenir; yalnızca sizin Windows hesabınız okuyabilir. Bütün günlüklerde gizlenir.
- Global API anahtarı yerine yalnızca gereken izinleri olan bir token oluşturun.
- Bir site için yazdığınız derleme komutu bilgisayarınızda sizin yetkinizle çalışır. Yalnızca güvendiğiniz klasörleri ekleyin.
- İzleme yoktur. Program Cloudflare'e, eklediğiniz sitelere ve güncelleme için GitHub'a bağlanır.

## Derleme

MSVC derleme araçlarıyla [Rust](https://rustup.rs) ve [Inno Setup](https://jrsoftware.org/isdl.php) 6.7 ya da üzeri gerekir.

```powershell
cargo run --manifest-path src-tauri/Cargo.toml                 # çalıştır
cargo test --manifest-path src-tauri/Cargo.toml                # test
cargo test --manifest-path src-tauri/Cargo.toml -- --ignored   # internet isteyen testler
./scripts/build-release.ps1                                    # paketler releases/ içine
```

| Klasör | İçerik |
| --- | --- |
| `ui/` | Arayüz: düz HTML, CSS ve JavaScript modülleri, derleme adımı yok |
| `ui/locales/` | Çeviriler; bir test eksiksiz olduklarını denetler |
| `src-tauri/src/commands/` | Arayüzün çağırabildikleri |
| `src-tauri/src/services/` | Cloudflare API, site denetimi, yayınlama, saklama, güncelleme |

Başka bir veri klasörü kullanmak için `WEB_UPLOADER_DATA_DIR` değişkenini ayarlayın, örneğin denerken.

## Lisans

[GNU GPL v3.0](LICENSE) — © 2026 Nitoeus.
