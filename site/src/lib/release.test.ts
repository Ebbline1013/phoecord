import { test } from "node:test";
import assert from "node:assert/strict";
import { LATEST } from "./release.ts";

const realFetch = globalThis.fetch;
let copy = 0;
/** A fresh copy of the module (it remembers its answer) with `fetch` answering `reply`. */
async function withReply(reply: () => Promise<Response>) {
  globalThis.fetch = reply as typeof fetch;
  try {
    const m: typeof import("./release.ts") = await import(`./release.ts?copy=${copy++}`);
    return await m.getRelease();
  } finally {
    globalThis.fetch = realFetch;
  }
}

test("without GitHub's answer every button still leads to a release page", async () => {
  for (const reply of [async () => new Response("", { status: 403 }), async () => Promise.reject(new Error("offline"))]) {
    const r = await withReply(reply);
    assert.deepEqual(new Set(Object.values(r.assets)), new Set([LATEST]));
    assert.equal(r.url, LATEST);
    assert.equal(r.tag, null);
  }
});

test("each button takes its own file", async () => {
  const names = ["PhoeCord_1.4.4_x64-setup.exe", "PhoeCord_1.4.4_aarch64.dmg", "PhoeCord_1.4.4_amd64.deb", "PhoeCord_1.4.4_x86_64.rpm",
    "phoecord-v1.4.4-linux-x86_64.tar.gz", "phoecord-v1.4.4-windows-x86_64.zip",
    "PhoeCord_1.4.4_arm64.deb", "PhoeCord_1.4.4_aarch64.rpm",
    "PhoeCord_1.4.4_x86_64.AppImage", "PhoeCord_1.4.4_x86_64.flatpak", "PhoeCord_1.4.4_aarch64.AppImage", "PhoeCord_1.4.4_aarch64.flatpak"];
  const url = (name: string) => `https://github.com/Ebbline1013/phoecord/releases/download/v1.4.4/${name}`;
  const assets = names.map((name) => ({ name, browser_download_url: url(name) }));
  const r = await withReply(async () => Response.json({ tag_name: "v1.4.4", html_url: "https://github.com/Ebbline1013/phoecord/releases/tag/v1.4.4", assets }));
  assert.deepEqual(r.assets, { windows: url(names[0]), macosArm: url(names[1]), deb: url(names[2]), rpm: url(names[3]), archive: url(names[4]), debArm: url(names[6]), rpmArm: url(names[7]), appimage: url(names[8]), flatpak: url(names[9]), appimageArm: url(names[10]), flatpakArm: url(names[11]) });
});

test("a download URL outside the repository is refused", async () => {
  const assets = [{ name: "PhoeCord_1.4.4_x64-setup.exe", browser_download_url: "https://evil.example/PhoeCord_1.4.4_x64-setup.exe" },
    { name: "PhoeCord_1.4.4_aarch64.dmg", browser_download_url: "https://github.com/Nanda070/phoecord/releases/download/v1.4.4/PhoeCord_1.4.4_aarch64.dmg" }];
  const r = await withReply(async () => Response.json({ tag_name: "v1.4.4", html_url: "https://evil.example/", assets }));
  assert.equal(r.assets.windows, LATEST);
  assert.equal(r.assets.macosArm, LATEST);
  assert.equal(r.url, LATEST);
});
