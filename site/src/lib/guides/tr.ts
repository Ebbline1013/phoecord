import type { Guide } from "./types.ts";
import { MACOS, STABLE, STABLE_OLDER, list } from "../builds.ts";

// The app says "sen", so the site does too.
const DC = "https://discord.gg/dV3pVd2aDY";
const SHORTCUT = "**Discord Phoenix (PhoeCord)**";

export const tr: Guide[] = [
  {
    slug: "vencord-for-discord-phoenix",
    title: "Discord Phoenix için Vencord",
    description: "Vencord, Discord Phoenix'te çalışmaz. Temanı PhoeCord'a nasıl taşırsın, Quick CSS orada ne yapar ve neler seninle gelmez?",
    lead: "Vencord'un kendisi Phoenix'te çalışmıyor. Temanı nasıl yanında götüreceğini ve nelerin eksik kalacağını burada bulabilirsin.",
    sections: [
      {
        title: "Vencord neden Phoenix'te çalışmıyor?",
        blocks: [
          { p: "Vencord, normal Discord uygulamasının JavaScript kodunu değiştirir. Phoenix ise Rust ile yazılmış, derlenmiş bir program. İçinde değiştirilecek JavaScript yok, bu yüzden Vencord'un tutunacağı bir yer de yok." },
          { p: "PhoeCord, Phoenix için yapılmış ayrı ve ücretsiz bir mod: temalar, Quick CSS ve istemcinin içinde kendi ayar sayfası. Eklentisi yok ve trafiğine hiç girmez. PhoeCord'u Vencord ekibi yapmıyor." },
        ],
      },
      {
        title: "Temanı taşı",
        howto: true,
        blocks: [
          { ol: [
            `Discord'u ${SHORTCUT} kısayoluyla aç ve Discord ayarlarına gir.`,
            "Soldaki listenin sonunda PhoeCord bölümünü bul ve **{phoenix-sidebar-themes}** sayfasını aç.",
            "**{phoenix-themes-import}** düğmesine bas ve temanın `.css` dosyasını seç.",
            "Listede temaya tıkla. Discord'un kendi görünüm ayarı koyu ya da açık temada olsun: renkli Nitro temaları PhoeCord temasının üstünü boyar.",
          ] },
          { p: "Yalnızca renkler gelir. Yerleşim, yazı tipleri ve diğer CSS kuralları gelmez, çünkü Phoenix bir web sayfası değil. Midnight, system24, ClearVision ve dört Catppuccin çeşidi zaten listede var, onları içe aktarman gerekmez." },
        ],
      },
      {
        title: "Neler yok?",
        blocks: [
          { ul: [
            "Vencord eklentileri gelmez: PhoeCord'da Phoenix'te de başka yerde de eklenti sistemi yok.",
            "Vencord'un CSS parçaları çalışmaz, çünkü biçimlendirilecek bir web sayfası yok. PhoeCord'un 1.6.0'dan beri [Phoenix kurallarıyla](/tr/wiki/themes#quick-css) kendi hızlı CSS'i var.",
            "Web sürümü düzeltmelerinin ve tarayıcı geliştirici araçlarının Phoenix'te bir işi yok.",
            "Mac'te bazı tema kuralları Windows ve Linux'taki kadar iş görmez. Bkz. [Mac'te Discord Phoenix](/tr/guides/discord-phoenix-mac).",
          ] },
        ],
      },
    ],
    questions: [
      { q: "Eski Discord'umda Vencord kalabilir mi?", a: "Evet. PhoeCord, Vencord'un dosyalarına dokunmaz. Phoenix de normal Discord'un yanında durur." },
      { q: "PhoeCord normal Discord'da da çalışır mı?", a: "Hayır. PhoeCord yalnızca Discord Phoenix'in içinde çalışır: temalar, Quick CSS ve kendi ayar sayfası." },
      { q: "Vencord için yazılmış üçüncü taraf eklentiler (userplugin) çalışır mı?", a: "Hayır. TypeScript kodları Phoenix'te çalışamaz ve PhoeCord hiçbir türde eklenti yüklemez." },
    ],
  },
  {
    slug: "get-discord-phoenix",
    title: "Discord Phoenix nasıl kurulur?",
    description: "Discord Phoenix'i edinmenin iki yolu: erken erişimin varsa Discord ayarlarındaki geçiş düğmesi, Phoenix sayfası yoksa PhoeCord ile kurulum.",
    lead: "Phoenix, Discord'un bilgisayarlar için yeni yerel istemcisi. Discord sana sunuyorsa tek bir düğme yeter. Sunmuyorsa Windows ve Linux'ta PhoeCord kurabilir.",
    sections: [
      {
        title: "Erken erişimin varsa",
        howto: true,
        blocks: [
          { ol: [
            "Discord'u aç ve **Kullanıcı Ayarları → Phoenix** sayfasına gir.",
            "**Switch to Phoenix** düğmesine bas. Discord, Phoenix olarak yeniden başlar.",
          ] },
          { p: "Aynı sayfadan geri dönebilirsin. Bu seçim yalnızca o bilgisayar için geçerli. Bu Phoenix'i Discord kendisi günceller." },
          { p: `Tema da istiyorsan [PhoeCord'u kur](/tr/download) ve bundan sonra Discord'u ${SHORTCUT} kısayoluyla aç. Discord'un kendi kısayolu Phoenix'i PhoeCord olmadan başlatır.` },
        ],
      },
      {
        title: "Ayarlarında Phoenix sayfası yoksa",
        howto: true,
        blocks: [
          { p: "Bu yol Windows 10 ve 11 (x64) ile Linux (x86_64) için." },
          { ol: [
            "[PhoeCord'u indir](/tr/download), kur ve penceresini aç.",
            "**{gui-tab-install}** sekmesinde **{gui-phoenix-install-title}** kartını bul.",
            "Seçimi **{gui-dbuild-channel-stable}** olarak bırak ve **{gui-phoenix-install-action|Stable}** düğmesine bas. PhoeCord, Discord'un kendi paketini Discord'dan indirir ve SHA-256 değerini kontrol eder.",
            "Daha önce basmadıysan **{gui-install-action}** düğmesine bas.",
            `Discord'u ${SHORTCUT} kısayoluyla aç ve giriş yap.`,
          ] },
          { p: "Terminalde: `phoecord phoenix install`. Canary için `--release canary` ekle." },
        ],
      },
      {
        title: "Mac'te",
        blocks: [
          { p: "PhoeCord, Mac'e Phoenix kuramaz. Discord'un sana erken erişim vermesi gerekir. Ondan sonra PhoeCord, Apple Silicon işlemcili Mac'lerde Phoenix ile çalışır: [Mac'te Discord Phoenix](/tr/guides/discord-phoenix-mac)." },
        ],
      },
      {
        title: "Stable mı, Canary mi?",
        blocks: [
          { p: `Stable'ı seç. PhoeCord'un bu sürümü Stable ${STABLE} ile kontrol edildi. Canary'ye değişiklikler daha erken gelir ve daha sık bozulur. Desteklenen tüm sürümler [gereksinimler](/tr/wiki/start#requirements) bölümünde.` },
          { p: "Windows'ta PhoeCord yeni bir Discord sürümünü henüz tanımıyorsa Discord yine açılır, ama PhoeCord güncellenene kadar temaları ve ayar sayfası olmadan çalışır." },
        ],
      },
    ],
    questions: [
      { q: "Phoenix eski Discord'umun yerine mi geçer?", a: "Hayır. Onun yanında durur, eskisini kullanmaya devam edebilirsin." },
      { q: "Discord \"This app isn't available for your account\" diyor.", a: `Phoenix, PhoeCord olmadan başlatılmış. Kapat ve ${SHORTCUT} kısayoluyla ya da PhoeCord penceresinden aç.` },
      { q: "Discord \"Build expired\" diyor.", a: "Discord bir sürümü, çıkışından 14 gün sonra durdurur. Güncelle: **{gui-tab-install}** sekmesi, **{gui-dbuild-title}** kartı. Daha yenisi yoksa Discord ayarlarındaki PhoeCord sayfasında **{phoenix-pc-no-expiry}** seçeneğini aç. Discord çok eski bir sürümü yine de kabul etmeyebilir." },
      { q: "Hiçbir şey kurmadan deneyebilir miyim?", a: "Bu fork'un böyle bir indirmesi yok: PhoeCord Portable, asıl projenin sürümünü taşıyan bir indirmedir. Bu fork'u [indirme sayfasından](/tr/download) kur; taşınabilir mod (`portable.txt` programın yanında) verilerini o klasörde tutar." },
    ],
  },
  {
    slug: "betterdiscord-on-discord-phoenix",
    title: "Discord Phoenix'te BetterDiscord temaları",
    description: "BetterDiscord eklentileri Discord Phoenix'te çalışmaz, ama bir tema renklerini getirebilir. Nasıl içe aktarılır ve geride ne kalır?",
    lead: "BetterDiscord'un eklenti dosyaları Phoenix'te çalışmıyor. Temalar renklerini getirebilir; PhoeCord'un kendi Quick CSS'i de var.",
    sections: [
      {
        title: ".plugin.js ve .theme.css dosyalarına ne olur?",
        blocks: [
          { ul: [
            "`.plugin.js` dosyası, normal Discord uygulaması için yazılmış JavaScript'tir. Phoenix'in içinde JavaScript yok, bu yüzden dosya orada PhoeCord ile de onsuz da çalışmaz.",
            "`.theme.css` dosyası içe aktarılabilir. Renkleri gelir, CSS'in geri kalanı gelmez.",
            "BetterDiscord'un eklenti listesi ve ayarları içe aktarılamaz; PhoeCord'da açılacak eklenti de yok.",
          ] },
        ],
      },
      {
        title: "BetterDiscord temasını içe aktar",
        howto: true,
        blocks: [
          { ol: [
            "Phoenix'te Discord ayarlarını aç, PhoeCord bölümünde **{phoenix-sidebar-themes}** sayfasına gir.",
            "**{phoenix-themes-import}** düğmesine bas ve `.theme.css` dosyasını seç. Düğmede Vencord yazar, ama iki mod da aynı tür dosyayı kullanır.",
            "Uygulamak için listede yeni temaya tıkla.",
          ] },
          { p: "Çoğunlukla renklerden oluşan bir tema aslına yakın görünür. Pencerenin düzenini değiştiren bir tema ise başka renkte bir Discord'a dönüşür." },
        ],
      },
    ],
    questions: [
      { q: "BetterDiscord ve PhoeCord aynı bilgisayarda olabilir mi?", a: "Evet. BetterDiscord normal Discord'unda kalır, PhoeCord ise Phoenix'te çalışır. Bunlar iki ayrı program." },
      { q: "Temam içe aktardıktan sonra yanlış görünüyor.", a: "Yalnızca renkleri geldi. Geri kalanı için PhoeCord'un Quick CSS'inde [Phoenix kuralları](/tr/wiki/themes#quick-css) var; takılırsan [Discord sunucumuzda](" + DC + ") sor." },
    ],
  },
  {
    slug: "discord-phoenix-linux",
    title: "Linux'ta Discord Phoenix",
    description: "Debian, Ubuntu, Mint, Fedora, openSUSE ve Arch'ta PhoeCord ile Discord Phoenix kurulumu: paketler, gereken kütüphaneler, komutlar ve çalışmayanlar.",
    lead: "Phoenix'in Linux sürümü var. Bu sayfa onu PhoeCord ile kurar, gereken kütüphaneleri sayar ve henüz nelerin çalışmadığını söyler.",
    sections: [
      {
        title: "Neler gerekiyor?",
        blocks: [
          { ul: [
            "64 bit Intel veya AMD işlemcili bir bilgisayar (x86_64).",
            "`libxkbcommon-x11`. Bu olmadan Phoenix açılmaz. Debian, Ubuntu ve Mint: `sudo apt install libxkbcommon-x11-0`. Arch: `sudo pacman -S libxkbcommon-x11`.",
          ] },
        ],
      },
      {
        title: "Kurulum",
        howto: true,
        blocks: [
          { ol: [
            "[PhoeCord'u indir](/tr/download): Debian, Ubuntu ve Mint için `.deb`, Fedora ve openSUSE için `.rpm`.",
            "Dosyayı `sudo apt install ./<dosya>` ya da `sudo dnf install ./<dosya>` ile kur.",
            "Uygulama menüsünden **PhoeCord**'u aç.",
            "Phoenix henüz yok mu? **{gui-tab-install}** sekmesinde **{gui-phoenix-install-action|Stable}** düğmesine bas. PhoeCord, Discord'un kendi Linux paketini indirir.",
            "**{gui-install-action}** düğmesine bas.",
            `Açık bir Discord varsa kapat ve uygulama menüsündeki ${SHORTCUT} girdisiyle başlat.`,
          ] },
          { p: "Fedora: `.rpm` PhoeCord'un anahtarıyla imzalı. Anahtarı bir kez ekle, sonra kur. Fedora, imzasını doğrulayamadığı paketleri artık kurmamaya geçiyor." },
          { code: "sudo rpm --import https://raw.githubusercontent.com/Ebbline1013/phoecord/main/packaging/phoecord-rpm.asc\nsudo dnf install ./PhoeCord_<version>_x86_64.rpm" },
          { p: "Anahtar olmadan ya da imzadan önceki bir sürüm için: `sudo rpm -U --nosignature ./PhoeCord_<version>_x86_64.rpm`. Bu komut eksik bağımlılıkları kendisi kurmaz ve imzayı denetlemez, bu yüzden önce dosyayı `SHA256SUMS` ile karşılaştır." },
          { p: "Arch ve diğer dağıtımlar için [sürümler](https://github.com/Ebbline1013/phoecord/releases) sayfasından `phoecord-*-linux-x86_64.tar.gz` arşivini al. Bu, penceresi olmayan komut satırı aracıdır:" },
          { code: "phoecord phoenix install             # henüz Phoenix yoksa\nphoecord setup\nphoecord launch --channel phoenix" },
        ],
      },
      {
        title: "Ne çalışıyor, ne çalışmıyor?",
        blocks: [
          { p: `PhoeCord'un Linux'ta desteklediği Phoenix Stable sürümleri: ${list([STABLE, ...STABLE_OLDER], "tr")}. Temalar, Quick CSS ve ayar sayfaları çalışıyor.` },
          { p: "Linux'ta olmayanlar:" },
          { ul: [
            "Hareketli arka planlar yalnızca Windows'ta.",
            "Birkaç tema öğe kuralı henüz bir şey yapmıyor: üretilen üzerine gelme stilleri, `::before` ve `::after`, `@font-face` dosyaları.",
            "[Temalar sayfasında](/tr/wiki/themes) yalnızca Windows denen her şey.",
          ] },
          { p: "Discord'un kendisi Windows'takiyle aynı program; farklı olan yalnızca PhoeCord'un ekran katmanı." },
        ],
      },
      {
        title: "Bir sorun varsa",
        blocks: [
          { ul: [
            "Discord açılmıyor: önce `libxkbcommon-x11` kurulu mu, ona bak.",
            "Discord bir türlü bağlanmıyor: bu, PhoeCord'un dokunmadığı Discord'un kendi ağ yolu. Bağlantını denetleyip Discord'u yeniden başlat.",
            "PhoeCord'dan hiçbir iz yok: büyük ihtimalle Discord kendi menü girdisinden açılmış. Öyle değilse `~/.local/share/phoecord/` klasöründeki `loader.log` dosyasına bak.",
          ] },
        ],
      },
    ],
    questions: [
      { q: "Flatpak ile kurulan Discord'da çalışır mı?", a: "PhoeCord, Flatpak klasöründeki Phoenix'i görür, ama onu korumalı alanın dışından başlatmak denenmedi. PhoeCord'un kurduğu Phoenix'i kullan." },
      { q: "PhoeCord Linux'ta nasıl güncellenir?", a: "`.deb` ve `.rpm` sürümleri güncellemeleri kendisi arar. Kurmak için PhoeCord penceresi parolanı sorar. Arşiv kendiliğinden güncellenmez." },
      { q: "Nasıl kaldırırım?", a: "PhoeCord penceresinde **{gui-uninstall}** düğmesine bas, sonra `sudo apt remove phoecord` ya da `sudo dnf remove phoecord` komutunu çalıştır." },
    ],
  },
  {
    slug: "discord-phoenix-mac",
    title: "Mac'te Discord Phoenix",
    description: "Apple Silicon işlemcili Mac'te temalı Discord Phoenix: neler gerekiyor, macOS uyarıları nasıl geçilir ve orada neler çalışıyor?",
    lead: "PhoeCord, Apple Silicon işlemcili Mac'lerde Phoenix ile çalışıyor. macOS bu sırada birkaç izin istiyor. Bu sayfa hepsini sırayla anlatıyor.",
    sections: [
      {
        title: "Neler gerekiyor?",
        blocks: [
          { ul: [
            "M1 veya daha yeni işlemcili bir Mac. Intel işlemcili Mac'ler için hazır indirme yok, yalnızca [kaynak koddan derleme](/tr/wiki/development#build) var.",
            "macOS 13 Ventura veya daha yenisi.",
            "Discord'un kendisinden gelen Phoenix: **Kullanıcı Ayarları → Phoenix → Switch to Phoenix**. PhoeCord, Mac'e Phoenix kuramaz. Ayarlarında bu sayfa yoksa erken erişimi beklemen gerekir.",
          ] },
        ],
      },
      {
        title: "PhoeCord'u kur",
        howto: true,
        blocks: [
          { ol: [
            "Apple Silicon için `.dmg` dosyasını [indir](/tr/download) ve **PhoeCord**'u **Uygulamalar** klasörüne sürükle.",
            "PhoeCord'u aç. macOS uygulamayı doğrulayamadığını söyler. **Bitti** düğmesine bas, uygulamayı Çöp Sepeti'ne taşıma.",
            "**Sistem Ayarları → Gizlilik ve Güvenlik** bölümünü aç, PhoeCord ile ilgili satıra kadar in ve **Yine de Aç** düğmesine bas. Bunu bir kez yaparsın.",
            "**{gui-tab-install}** sekmesinde **{gui-install-action}** düğmesine bas.",
            "Listede Discord Phoenix yoksa macOS, Discord'un klasörünü gizliyordur. **{gui-open-privacy}** düğmesine bas, **Tam Disk Erişimi** bölümünde PhoeCord'u etkinleştir, sonra **{gui-check-again}** düğmesine bas.",
            "Discord'dan tamamen çık. Sonra onu PhoeCord penceresinden ya da PhoeCord'un senin kullanıcı klasöründeki Uygulamalar'a koyduğu `Discord … (PhoeCord)` uygulamasıyla aç. Spotlight ile bulabilirsin.",
          ] },
          { p: "Dock'tan veya Finder'dan açılan Discord, PhoeCord olmadan başlar." },
        ],
      },
      {
        title: "Neler çalışıyor?",
        blocks: [
          { p: `PhoeCord'un Mac'te desteklediği Phoenix Stable sürümleri: ${list(MACOS, "tr")}. Temalar, Quick CSS ve PhoeCord'un ayar sayfaları, hook'ları Apple Silicon'da bulunduğu yerde çalışır.` },
          { p: "Açılan, Phoenix'in PhoeCord tarafından yeniden imzalanmış bir kopyasıdır; Discord'un kendi uygulamasına dokunulmaz, bu yüzden bir kez daha giriş yapman gerekebilir." },
        ],
      },
      {
        title: "Bir sorun varsa",
        blocks: [
          { ul: [
            "macOS, PhoeCord'un hasarlı olduğunu söylüyor: Terminal'de `xattr -dr com.apple.quarantine /Applications/PhoeCord.app` komutunu çalıştır ve uygulamayı yeniden aç.",
            "Discord hiç başlamıyor: tamamen kapat, sonra yeniden imzalanmış kopyanın çalışması için PhoeCord penceresinden aç.",
            "1.5.10 veya daha yeni bir sürüme güncelledikten sonra Phoenix listeden kayboldu: PhoeCord'u Tam Disk Erişimi listesinden çıkar ve yeniden ekle.",
            "\"Build expired\": Discord ayarlarındaki PhoeCord sayfasında **{phoenix-pc-no-expiry}** seçeneğini aç.",
          ] },
        ],
      },
    ],
    questions: [
      { q: "PhoeCord, Mac'te erken erişim olmadan Phoenix'i açabilir mi?", a: "Hayır. Phoenix'i orada indiremez, güncel Mac sürümlerinde Discord'un kendi erişim ekranını da geçemez." },
      { q: "PhoeCord'u nasıl kaldırırım?", a: "Önce PhoeCord penceresinde **{gui-uninstall}** düğmesine bas, sonra uygulamayı Çöp Sepeti'ne taşı." },
    ],
  },
];
