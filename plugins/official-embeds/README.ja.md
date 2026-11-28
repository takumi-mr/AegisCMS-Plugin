# official-embeds

[English](README.md) | **日本語**

外部のサービスのページを、本文に `<iframe>` で埋め込むブロックを足す公式プラグインです。動画（YouTube・Vimeo）・地図（OpenStreetMap・Google マップ）・CodePen・Google カレンダー・Google フォーム・X と Threads の投稿に対応します（[`render-blocks` フック](https://github.com/takumi-mr/AegisCMS/blob/main/docs/plugin_hooks.ja.md#110-render-blocks)と[外部のページの埋め込み](https://github.com/takumi-mr/AegisCMS/blob/main/docs/plugin_hooks.ja.md#32-外部のページの埋め込み-capabilitiesembed)の実例）。

外部のサイトに依存するブロックは、このプラグインにまとめています。外部に依存しないブロック（ボタン・カード・ギャラリーなど）は [`official-blocks`](https://github.com/takumi-mr/AegisCMS/tree/main/plugins/official-blocks) にあります。埋め込みを使わないサイトは、このプラグインを有効にしなければ、CSP にどのホストも足されません。

| ブロック                          | 入力欄                                                                                                          | 表示                                                   |
| --------------------------------- | --------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------ |
| `official-embeds/video`           | 動画の URL（必須。YouTube・Vimeo）・タイトル（読み上げ用）・形（16:9 / 4:3 / 9:16）                             | 動画のプレーヤー                                       |
| `official-embeds/openstreetmap`   | 緯度（必須）・経度（必須）・拡大率（1〜19、既定 15）・場所の名前                                                | マーカーつきの OpenStreetMap の地図                    |
| `official-embeds/codepen`         | Pen の URL（必須）・最初に開くタブ・高さ（200〜1200px、既定 400）・クリックで実行・タイトル                     | CodePen の Pen                                         |
| `official-embeds/google-map`      | 埋め込みのコード（必須）・形（16:10 / 4:3 / 1:1）・場所の名前                                                   | Google マップの地図                                    |
| `official-embeds/google-calendar` | カレンダー（必須。ID か埋め込みのコード）・表示（月 / 週 / 予定リスト）・タイムゾーン・高さ・タイトル           | Google カレンダー                                      |
| `official-embeds/google-form`     | フォームの URL（必須。URL か埋め込みのコード）・高さ（300〜3000px、既定 800）・タイトル                         | Google フォーム                                        |
| `official-embeds/iframe`          | ページの URL（必須。管理者が許可したホスト）・タイトル（必須）・高さ（100〜3000px、既定 500）・全画面表示を許可 | 許可したサイトのページ（`sandbox` つき）               |
| `official-embeds/x-post`          | 投稿の URL（必須。URL か埋め込みのコード）・高さ（150〜3000px、既定 500）・タイトル                             | X の投稿（`sandbox` つき。高さは投稿に合わせる）       |
| `official-embeds/threads-post`    | 投稿の URL（必須。URL か埋め込みのコード）・高さ（150〜3000px、既定 500）・タイトル                             | Threads の投稿（`sandbox` つき。高さは投稿に合わせる） |

## 共通の動き

- **入力された URL や HTML は、そのまま出しません。** 動画の ID・Pen の ID・カレンダー ID など、必要な値だけを取り出して検証し、`<iframe>` の `src` はこのプラグインが組み立てます。サービスが出す埋め込みのコード（`<iframe ...>`）を貼った場合も、使うのは `src` の中の値だけです（`style` などの属性は捨てます）。
- 読めない URL・形の違う値のブロックは表示しません。
- 埋め込めるのはマニフェストの `capabilities.embed.frame_domains` に書いたホストだけです。有効にしている間、このホストは CSP の `frame-src` に自動で足されます。

| サービス          | `frame-src` に足すホスト   |
| ----------------- | -------------------------- |
| YouTube           | `www.youtube-nocookie.com` |
| Vimeo             | `player.vimeo.com`         |
| OpenStreetMap     | `www.openstreetmap.org`    |
| CodePen           | `codepen.io`               |
| Google マップ     | `www.google.com`           |
| Google カレンダー | `calendar.google.com`      |
| Google フォーム   | `docs.google.com`          |
| X                 | `platform.twitter.com`     |
| Threads           | `www.threads.com`          |

- CSP はホスト単位で効きます。たとえば `www.google.com` を足すと、google.com のほかのページもフレームに入れられるようになります（本文に入るのは、このプラグインが組み立てた `/maps/embed` だけです）。
- **プライバシー**: 埋め込みを表示すると、閲覧者の IP アドレスなどがそのサービスに送られ、サービスによっては Cookie が使われます。プライバシーポリシーに、使う外部のサービスを書いてください。`[embed].consent` に同意の区分を書くと、その区分の同意まで埋め込みを読み込みません（[Cookie の同意 2.3](https://github.com/takumi-mr/AegisCMS/blob/main/docs/consent.ja.md#23-プラグインのブロックの埋め込み)。このプラグインの設定は要りません）。
- サーバーから外部への通信や KVS は使いません（埋め込みは閲覧者のブラウザーが読み込みます）。
- 外部のスクリプトは、このサイトのページに読み込みません。スクリプトを足すのは、X・Threads の投稿があるページに、同梱の小さなスクリプト（`/plugins/official-embeds/assets/frame-height.js`。このサイトから配信）を足すときだけです（[X・Threads の投稿](#xthreads-の投稿)）。

## 動画（YouTube・Vimeo）

- YouTube は `youtube.com/watch?v=`・`youtu.be/`・`youtube.com/shorts/`・`youtube.com/embed/`・`youtube.com/live/` の URL を読み、再生開始位置（`t=90`・`t=1m30s`・`start=90`）も使います。Vimeo は `vimeo.com/<ID>`（限定公開の `vimeo.com/<ID>/<ハッシュ>`）と `player.vimeo.com/video/<ID>`。
- YouTube はプライバシー強化モード（`www.youtube-nocookie.com`）、Vimeo は `dnt=1`（視聴の記録をしない）で埋め込みます。

## 地図（OpenStreetMap）

- API キーは要りません。住所からの検索はせず、緯度・経度で指定します（openstreetmap.org で場所を右クリックすると座標をコピーできます）。
- 緯度は -85〜85、経度は -180〜180 の範囲外だとブロックを表示しません。地図の下に「大きな地図で見る」リンクと著作権表示（© OpenStreetMap）を出します。

## CodePen

- `codepen.io/<ユーザー>/pen/<ID>` の URL（`/full/`・`/details/`・`/embed/` も）か、CodePen の「Embed」で出る埋め込みのコードを貼ります。
- 「最初に開くタブ」で、実行結果だけか、HTML・CSS・JS のどれかと実行結果を並べるかを選びます。
- 「クリックで実行」にすると、プレビューを出し、訪問者がクリックしたときだけ Pen を動かします（重い Pen やページに複数置くとき向け）。
- 非公開（Private）の Pen は、CodePen の有料プランでないと埋め込めません。

## Google マップ

- Google マップで場所を開き、「共有」›「地図を埋め込む」›「HTML をコピー」で出るコードを貼ります（`https://www.google.com/maps/embed?pb=...` の URL だけでも可）。API キーは要りません。
- 使うのは URL の `pb` の値だけです。`www.google.com/maps/embed` 以外の URL（地図のページの URL・短縮 URL など）は読みません。
- 場所の名前を入れると、地図の下に出し、フレームの読み上げにも使います。

## Google カレンダー

- カレンダーは**一般公開**にしておく必要があります（Google カレンダーの設定 ›「アクセス権限」›「一般公開して誰でも利用できるようにする」）。公開していないと、閲覧者には中身が見えません。
- 入力欄には、カレンダー ID（`xxxx@group.calendar.google.com`・`xxxx@gmail.com`）か、設定の「カレンダーの統合」にある埋め込みのコード・URL を貼ります。埋め込みのコードに複数のカレンダーがあれば、そのまま並べます（10 件まで）。
- タイムゾーン（`Asia/Tokyo` など）を空欄にすると、埋め込みのコードにあるもの、無ければカレンダーのものを使います。
- 埋め込みのコードの色・表示する項目などの細かい指定は引き継ぎません（カレンダー・タイムゾーン・表示だけ）。

## Google フォーム

- フォームの「送信」›「<>」（HTML を埋め込む）のコードか、フォームの URL（`docs.google.com/forms/d/e/<ID>/viewform`）を貼ります。
- 短縮 URL（`forms.gle/...`）は、開かないと ID が分からないため使えません。ブラウザーで開いて、長い URL をコピーしてください。
- フォームの高さは自動では変わりません。質問の数に合わせて「高さ」を調整してください（足りないとフォームの中にスクロールが出ます）。

## X・Threads の投稿

- 投稿の URL（X は `x.com/<ユーザー>/status/<ID>`・`twitter.com/...`、Threads は `threads.com/@<ユーザー>/post/<コード>`・`threads.net/...`）か、それぞれの「埋め込む」で出るコードを貼ります。埋め込みのコードを貼っても、使うのは中の投稿のリンクだけで、コードの中のスクリプト（X の `widgets.js`・Threads の `embed.js`）は読みません。
- X・Threads が公式に用意している、投稿を表示するためのページ（X は `platform.twitter.com/embed/Tweet.html`、Threads は投稿の URL の末尾に `/embed` を付けたページ）を iframe で読みます。API キーは要りません。X には `dnt=true`（埋め込みの閲覧を、広告などの個人に合わせた表示に使わない）を付けます。
- `sandbox="allow-scripts allow-same-origin allow-popups allow-popups-to-escape-sandbox"` を付けます。投稿の中のリンク（フォロー・返信など）は新しいタブで開き、このサイトのページ（親）を移すことはできません。
- **高さ**: 投稿の長さで高さが変わるため、投稿があるページだけに、同梱のスクリプト（`assets/frame-height.js`）を足します（マニフェストの `on-render-page` フックと `capabilities.local_scripts`）。埋め込んだページが送ってくる高さの知らせを、送り元のオリジン（`https://platform.twitter.com`・`https://www.threads.com`）と送り元の iframe を確かめてから使い、iframe の高さを合わせます。高さが届くまでと、スクリプトが動かないときは、ブロックの「高さ」で表示します（足りなければ枠の中でスクロールできます）。
- 幅は X が 550px、Threads が 540px まで（公式の埋め込みと同じ）で、本文の中央に置きます。
- 削除された投稿・非公開のアカウントの投稿は、埋め込み先が「表示できません」と出します。

## 埋め込み（許可したサイト）

- サイトの管理者が許可したホストのページを埋め込む汎用のブロックです。ホストは Admin Studio の **Settings › Headers**（「埋め込みを許可するホスト」）か、設定ファイルの `[embed].frame_domains` で許可します（[設定 2.23a](https://github.com/takumi-mr/AegisCMS/blob/main/docs/configuration.ja.md#223a-embed--プラグインのブロックの埋め込みiframe)）。マニフェストの `capabilities.embed.site_domains` で、このホストを受け入れることを宣言しています。
- このプラグインは許可したホストの一覧を知りません。`https://` の URL かどうかとホスト名の形だけを確かめ、許可していないホストの iframe は、サーバーのサニタイズで取り除かれます（エディタのプレビューにも出ません）。
- `sandbox="allow-scripts allow-same-origin allow-forms allow-popups allow-popups-to-escape-sandbox"` を付けます。埋め込んだページは動きますが、このサイトのページ（親）を別の URL に移すことはできません。
- 許可したホストは、このプラグインを有効にしている間、CSP の `frame-src` に足されます。

## 使い方

設定ファイルの `[plugins].enabled` に `"official-embeds"` を足すか、Admin Studio の **Settings › Plugins** で有効にします。エディタのブロックの追加ボタンに「動画」「Google マップ」などが出ます。

```toml
[plugins]
enabled = ["official-embeds"]
```

- 配置・余白は詳細度 0 の CSS（`:where()`）です。テーマで変えるときは `.oe-frame`・`.oe-video`・`.oe-map`・`.oe-post`（`.oe-x`・`.oe-threads`）などのクラスを指定します。

## ビルド

```bash
node scripts/build-wasm.mjs official-embeds   # plugin.wasm を作り直す（要 rustup target add wasm32-unknown-unknown）
cargo test -p aegis-plugin-embeds
```
