# PhoeCord 利用規約

バージョン: 4

PhoeCord をインストールする前に読んでください。短いです。一度同意する必要があり、変更された場合は再度確認されます。

## 1. PhoeCord とは

PhoeCord は、Discord クライアント向けの非公式なオープンソース改造です。**Discord Inc. と提携しておらず、同社から推奨もサポートもされていません。**「Discord」はその所有者の商標です。

## 2. Discord の規約に違反し、アカウントが危険にさらされます

Discord クライアントを改造することは、Discord の利用規約に違反します。Discord は、クライアント改造を使用するアカウントを制限、一時停止、または BAN する場合があります。**そのリスクはあなたが負います。**PhoeCord チームの誰も、BAN されたアカウントを復旧できません。

## 3. 保証なし、責任なし

PhoeCord は「現状のまま」提供されます。開発者は、その使用による損失や損害について責任を負いません。正確な文言は、[`LICENSE`](https://github.com/Nanda070/phoecord/blob/main/LICENSE) ファイルにある GPL-3.0-or-later の第15条と第16条にあります。

## 4. PhoeCord があなたのコンピューターで行うこと

- **Discord Phoenix の中でのみ**動作します（Windows、Linux、Apple Silicon の macOS）。テーマ、Quick CSS、PhoeCord 自身の設定ページです。Discord の Electron クライアント、Android、iPhone には対応していません。
- **通信の中に入ることは決してありません。**プロキシも、ローカルの認証局もなく、信頼ストアに何も追加されません。
- オンにしたままにすると、**起動時に自動で開始**できます。
- オンにしたままにすると、**自動で更新**します。最大で1時間に1回、`api.github.com` と GitHub のダウンロードサーバーに接続します。GitHub に接続できない場合は PhoeCord 自身のサイト `phoecord.dev` に接続します（サイトもホストしている GitHub にはあなたの IP アドレスが見えます。あなたや Discord アカウントに関する情報は送信されません）。このシステム用のインストーラー、`SHA256SUMS`、`SHA256SUMS.minisig` をダウンロードします。インストールするのは、`SHA256SUMS` が同じバージョンについてオーナーのオフライン minisign 鍵（公開鍵は PhoeCord に組み込まれています）で署名され、インストーラーの SHA-256 が一致する場合だけです。そうでなければ何もインストールされません。更新は、Discord が開いていないときに PhoeCord のショートカットで Discord を起動したとき、PhoeCord のウィンドウが起動したとき、または Discord を閉じた後にバックグラウンドでインストールされます。セッションの途中では決してインストールされません。Linux ではウィンドウがパスワードを尋ねます。ウィンドウの設定、または `config.toml` の `[update] auto = false` でオフにできます。`phoecord upgrade` で手動確認もできます。CLI アーカイブとソースビルドが自動更新されることはありません。
- **テレメトリーはありません。**PhoeCord にはアカウントがなく、開発者のためにあなたに関する情報を収集しません。
- **他のサイトに接続**し、それぞれにあなたの IP アドレスが見えます。Discord トークンを受け取るサイトはありません。PhoeCord 自身は、Phoenix の新しいビルドについて Discord に、インストールしたテーマやアイコンパックの更新と画像についてはそのサイトに問い合わせます。

すべてを削除するには、`phoecord uninstall` を実行してください。`phoecord setup` が行ったことをすべて元に戻し、古いバージョンが残したデータも片付けます。

## 5. 署名のないリリース

リリースはコード署名されていません（バイナリには発行者の証明書がありません）。そのため、実行時にシステムが警告する場合があります。ファイルをリリースページの `SHA256SUMS` と照合し、`SHA256SUMS` 自体を `minisign -Vm SHA256SUMS -p update-key-2.pub` で確認してください（オーナーの公開鍵、`crates/phoecord-installer/update-key-2.pub`。0.10.4 以前は `update-key.pub`）。1.6.12 以降、Linux 用の `.rpm` には OpenPGP 署名も付いています。

## 6. 報告先

- 問題、バグ、質問: [GitHub Issues](https://github.com/Nanda070/phoecord/issues)。
- 個人データや秘密の漏洩、または脆弱性: [`SECURITY.md`](https://github.com/Nanda070/phoecord/blob/main/SECURITY.md) に記載のとおり、Discord の `nandak070` へ**非公開で**報告してください。公開 issue には決して書かないでください。

## 7. 変更

この規約は変更される場合があります。各バージョンには番号があります。番号が上がると、PhoeCord は規約を再度表示し、再度同意する必要があります。
