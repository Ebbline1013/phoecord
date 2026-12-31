import { REPO, type TPage } from "./types.ts";

const IP: [string, string, string] = ["Your IP address", "Ваш IP-адрес", "IP adresini"];

export const PAGE: TPage = {
  slug: "privacy",
  group: "inside",
  title: ["Privacy and security", "Приватность и безопасность", "Gizlilik ve güvenlik"],
  lead: [
    "What PhoeCord can see, what leaves your computer and where it goes, and how your account is protected.",
    "Что видит PhoeCord, что уходит с вашего компьютера и куда и как защищён ваш аккаунт.",
    "PhoeCord neyi görebilir, bilgisayarından ne çıkar ve nereye gider, hesabın nasıl korunur.",
  ],
  description: [
    "What PhoeCord sends over the network and to whom, why it never touches your traffic or token, and how to report a leak.",
    "Что и кому PhoeCord отправляет по сети, почему он никогда не трогает ваш трафик и токен и как сообщить об утечке.",
    "PhoeCord ağ üzerinden neyi kime gönderir, trafiğine ve token'ına neden hiç dokunmaz ve bir sızıntı nasıl bildirilir.",
  ],
  sections: [
    {
      id: "network",
      title: ["What goes over the network", "Что уходит в сеть", "Ağa ne çıkar"],
      blocks: [
        { p: [
          "PhoeCord has no telemetry, no account and no server of its own, and it never sits in your traffic: no proxy, no certificate. It works on your computer, inside Discord Phoenix. Besides Discord it contacts only these:",
          "У PhoeCord нет телеметрии, аккаунта и своего сервера, и в ваш трафик он никогда не встаёт: ни прокси, ни сертификата. Он работает на вашем компьютере, внутри Discord Phoenix. Кроме Discord он обращается только сюда:",
          "PhoeCord'un telemetrisi, hesabı ve kendi sunucusu yoktur ve trafiğine hiç girmez: proxy de yok, sertifika da. Bilgisayarında, Discord Phoenix'in içinde çalışır. Discord dışında yalnızca bunlara bağlanır:",
        ] },
        { table: {
          head: [["Where", "Куда", "Nereye"], ["When", "Когда", "Ne zaman"], ["What they learn", "Что там узнают", "Ne öğrenirler"]],
          rows: [
            ["GitHub", ["At most once an hour, to look for a new PhoeCord, and to download it", "Не чаще раза в час, чтобы найти новый PhoeCord и скачать его", "En çok saatte bir, yeni PhoeCord aramak ve indirmek için"], IP],
            [["Discord's download servers", "Серверы загрузки Discord", "Discord'un indirme sunucuları"], ["For builds of Discord Phoenix that PhoeCord keeps", "За сборками Discord Phoenix, которые держит PhoeCord", "PhoeCord'un tuttuğu Discord Phoenix sürümleri için"], IP],
            [["The site a theme or icon pack came from", "Сайт, откуда взята тема или набор иконок", "Temanın veya simge paketinin geldiği site"], ["When you install it, and when you let it update", "Когда вы их ставите и когда разрешили обновляться", "Kurduğunda ve güncellenmesine izin verdiğinde"], IP],
            [["The picture host of a theme", "Сайт с картинкой темы", "Temanın resminin olduğu site"], ["Only with themes whose picture is a link, such as ClearVision and Discord+", "Только у тем, где картинка по ссылке, например ClearVision и Discord+", "Yalnızca resmi bağlantı olan temalarda, örneğin ClearVision ve Discord+"], IP],
          ],
        } },
      ],
    },
    {
      id: "stored",
      title: ["What stays on your computer", "Что хранится на вашем компьютере", "Bilgisayarında ne kalır"],
      blocks: [
        { ul: [
          [
            "**Logs** have no token in them. The zip from **{gui-logs-collect}** also hides cookies, e-mails and IDs. Look through it before you give it to anybody.",
            "**В логах** нет токена. Zip от **{gui-logs-collect}** скрывает и cookie, почту и ID. Просмотрите его, прежде чем кому-то отдавать.",
            "**Günlüklerde** token yoktur. **{gui-logs-collect}** düğmesinin zip'i çerezleri, e-postaları ve kimlikleri de gizler. Birine vermeden önce göz at.",
          ],
          ["**Everything else:** [Files and logs](/wiki/files).", "**Всё остальное:** [Файлы и логи](/wiki/files).", "**Gerisi:** [Dosyalar ve günlükler](/wiki/files)."],
        ] },
      ],
    },
    {
      id: "security",
      title: ["How it is protected", "Как это защищено", "Nasıl korunur"],
      blocks: [
        { table: {
          head: ["", ""],
          rows: [
            [[
              "**IPC pipe**",
              "**IPC-канал**",
              "**IPC kanalı**",
            ], [
              `The Windows named pipe \`\\\\.\\pipe\\phoecord-<SID>\` accepts only your user, only from this computer; through it the loader reads and sets its own keys and draws PhoeCord's pages and themes. It cannot read your token. Details: [SECURITY.md](${REPO}/blob/main/SECURITY.md)`,
              `Именованный канал Windows \`\\\\.\\pipe\\phoecord-<SID>\` принимает только вашего пользователя и только с этого компьютера; через него загрузчик читает и меняет свои ключи и рисует страницы и темы PhoeCord. Прочитать токен через него нельзя. Подробнее: [SECURITY.md](${REPO}/blob/main/SECURITY.md)`,
              `Windows'taki \`\\\\.\\pipe\\phoecord-<SID>\` adlı kanal yalnızca senin kullanıcını ve yalnızca bu bilgisayardan kabul eder. Yükleyici bu kanal üzerinden kendi anahtarlarını okur ve ayarlar, PhoeCord sayfalarını ve temalarını çizer. Token'ını okuyamaz. Ayrıntılar: [SECURITY.md](${REPO}/blob/main/SECURITY.md)`,
            ]],
            [[
              "**Updates**",
              "**Обновления**",
              "**Güncellemeler**",
            ], [
              "Only published releases, only when `SHA256SUMS` is signed with PhoeCord's offline minisign key for that exact version and the installer's SHA-256 matches. CI never sees the key",
              "Только опубликованные релизы, только если `SHA256SUMS` подписан офлайн-ключом minisign PhoeCord для именно этой версии и SHA-256 установщика совпадает. CI ключа не видит",
              "Yalnızca yayımlanmış sürümler; yalnızca `SHA256SUMS` tam o sürüm için PhoeCord'un çevrimdışı minisign anahtarıyla imzalanmışsa ve kurulum dosyasının SHA-256 değeri eşleşiyorsa. CI anahtarı hiç görmez",
            ]],
            [[
              "**Telemetry**",
              "**Телеметрия**",
              "**Telemetri**",
            ], [
              "None",
              "Нет",
              "Yok",
            ]],
          ],
        } },
        { p: [
          `There is no certificate to remove and no token is ever read or kept. More: [SECURITY.md](${REPO}/blob/main/SECURITY.md) (it includes the security audit).`,
          `Сертификата, который нужно убирать, нет, а токен никогда не читается и не хранится. Подробнее: [SECURITY.md](${REPO}/blob/main/SECURITY.md) (там же аудит безопасности).`,
          `Kaldırılacak sertifika yok ve token hiç okunmaz, saklanmaz. Daha fazlası: [SECURITY.md](${REPO}/blob/main/SECURITY.md) (güvenlik denetimi de içinde).`,
        ] },
        { note: [
          "Found a vulnerability or a leak? Report it privately by DM to `nandak070` on Discord, never in a public issue.",
          "Нашли уязвимость или утечку? Сообщите приватно личным сообщением `nandak070` в Discord, не в публичном issue.",
          "Bir güvenlik açığı veya sızıntı mı buldun? Herkese açık bir issue açma, Discord'da `nandak070` hesabına DM atarak özel olarak bildir.",
        ] },
      ],
    },
  ],
};
