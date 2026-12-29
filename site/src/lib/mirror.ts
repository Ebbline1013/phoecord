// The files of the latest release that phoecord.dev has itself, for people whose network does not
// let them through to GitHub. scripts/updates.mjs puts them there.

/** One file each: the four installers and the Linux archive. */
export const MIRRORED = [/_x64-setup\.exe$/, /_aarch64\.dmg$/, /_amd64\.deb$/, /_x86_64\.rpm$/, /-linux-x86_64\.tar\.gz$/];

/** The same file on our site, or null for a link that leads to no single file. */
export function mirrored(url: string): string | null {
  const at = url.indexOf("/releases/download/");
  return at >= 0 && MIRRORED.some((re) => re.test(url)) ? url.slice(at) : null;
}
