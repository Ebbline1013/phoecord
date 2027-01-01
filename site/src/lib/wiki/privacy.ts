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
            "The zip from **{gui-logs-collect}** tries to hide tokens, cookies, e-mails and IDs in the logs it collects, but no masking is perfect: look through it yourself before you give it to anybody, and never send it anywhere public.",
            "Zip от **{gui-logs-collect}** старается скрыть токены, cookie, почту и ID в собранных логах, но маскировка не бывает идеальной: просмотрите его сами, прежде чем кому-то отдавать, и никогда не отправляйте в публичные места.",
            "**{gui-logs-collect}** düğmesinin zip'i, topladığı günlüklerdeki token, çerez, e-posta ve kimlikleri gizlemeye çalışır ama hiçbir gizleme kusursuz değildir: birine vermeden önce kendin göz at ve asla herkese açık bir yere gönderme.",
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
          `This version installs no certificate (setup and uninstall remove one an older version left) and no token is ever read or kept. More: [SECURITY.md](${REPO}/blob/main/SECURITY.md) (it includes the security audit).`,
          `Эта версия не устанавливает сертификат (установка и удаление убирают оставшийся от старой версии), а токен никогда не читается и не хранится. Подробнее: [SECURITY.md](${REPO}/blob/main/SECURITY.md) (там же аудит безопасности).`,
          `Bu sürüm sertifika kurmaz (kurulum ve kaldırma, eski sürümden kalanı kaldırır) ve token hiç okunmaz, saklanmaz. Daha fazlası: [SECURITY.md](${REPO}/blob/main/SECURITY.md) (güvenlik denetimi de içinde).`,
        ] },
        { note: [
          "Found a vulnerability or a leak? Report it privately as SECURITY.md says, never in a public issue.",
          "Нашли уязвимость или утечку? Сообщите приватно, как описано в SECURITY.md, не в публичном issue.",
          "Bir güvenlik açığı veya sızıntı mı buldun? Herkese açık bir issue açma, SECURITY.md dosyasında anlatıldığı gibi özel olarak bildir.",
        ] },
      ],
    },
  ],
};
