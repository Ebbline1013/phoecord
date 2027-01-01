// The latest GitHub release, read once at build time. The site rebuilds on every published
// release (.github/workflows/pages.yml), so the buttons always point at current files.
// Any failure (offline, rate limit, a missing asset) falls back to the releases/latest page.

export const REPO = "https://github.com/Ebbline1013/phoecord";
export const LATEST = `${REPO}/releases/latest`;

export type Target = "windows" | "macosArm" | "deb" | "rpm" | "archive" | "debArm" | "rpmArm" | "appimage" | "flatpak" | "appimageArm" | "flatpakArm";

export interface Release {
  tag: string | null;
  url: string;
  assets: Record<Target, string>;
}

const PATTERNS: Record<Target, RegExp> = {
  windows: /_x64-setup\.exe$/,
  macosArm: /_aarch64\.dmg$/,
  deb: /_amd64\.deb$/,
  rpm: /_x86_64\.rpm$/,
  archive: /-linux-x86_64\.tar\.gz$/,
  debArm: /_arm64\.deb$/,
  rpmArm: /_aarch64\.rpm$/,
  appimage: /_x86_64\.AppImage$/,
  flatpak: /_x86_64\.flatpak$/,
  appimageArm: /_aarch64\.AppImage$/,
  flatpakArm: /_aarch64\.flatpak$/,
};

function fallback(): Release {
  const assets = Object.fromEntries(Object.keys(PATTERNS).map((k) => [k, LATEST])) as Record<Target, string>;
  return { tag: null, url: LATEST, assets };
}

// A download button must only ever point at this repository's own release files, whatever
// the API answer says: https on github.com, under the repository's releases download path.
function assetUrl(url: string, repoPath: string): string | null {
  try {
    const u = new URL(url);
    if (u.protocol !== "https:" || u.hostname !== "github.com") return null;
    if (!u.pathname.startsWith(`/${repoPath}/releases/download/`)) return null;
    return u.href;
  } catch {
    return null;
  }
}

let cached: Promise<Release> | null = null;

export function getRelease(): Promise<Release> {
  cached ??= load();
  return cached;
}

async function load(): Promise<Release> {
  try {
    const headers: Record<string, string> = { Accept: "application/vnd.github+json" };
    if (process.env.GITHUB_TOKEN) headers.Authorization = `Bearer ${process.env.GITHUB_TOKEN}`;
    const res = await fetch("https://api.github.com/repos/Ebbline1013/phoecord/releases/latest", {
      headers,
      signal: AbortSignal.timeout(10_000),
    });
    if (!res.ok) return fallback();
    const data = (await res.json()) as { tag_name: string; html_url: string; assets: { name: string; browser_download_url: string }[] };
    const out = fallback();
    out.tag = data.tag_name;
    out.url = assetUrl(data.html_url.replace("/releases/tag/", "/releases/download/"), "Ebbline1013/phoecord")
      ? data.html_url
      : LATEST;
    for (const [target, re] of Object.entries(PATTERNS) as [Target, RegExp][]) {
      const hit = data.assets.find((a) => re.test(a.name));
      const url = hit ? assetUrl(hit.browser_download_url, "Ebbline1013/phoecord") : null;
      if (url) out.assets[target] = url;
    }
    return out;
  } catch {
    return fallback();
  }
}
