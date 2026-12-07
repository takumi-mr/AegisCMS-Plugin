# AegisCMS Plugin

AegisCMS の公式プラグインと公式テーマを置くリポジトリです（本体から移したもの。本体には同梱しません。本体に残るテーマは `default` と、WordPress のテーマの取り込みの土台にする `wordpress-classic` だけです。移行の計画は AegisCMS の [docs/store.ja.md の 7](https://github.com/takumi-mr/AegisCMS/blob/main/docs/store.ja.md)）。配布は [AegisCMS-Store](https://github.com/takumi-mr/AegisCMS-Store) が、このリポジトリのタグから ZIP を作って行います。

| プラグイン                 | 内容                                                                                                    |
| -------------------------- | ------------------------------------------------------------------------------------------------------- |
| `official-ads`             | Google AdSense と独自の広告（ブロック・ヘッダーへの挿入・Cookie の同意と連携）                          |
| `official-back-to-top`     | 記事の末尾か画面上に「ページの先頭へ」ボタン                                                            |
| `official-blocks`          | ボタン・リンクカード・音声・ギャラリー・FAQ・カラム・タブなどのブロック（外部に依存しない）             |
| `official-charts`          | 棒・積み上げ・横棒・折れ線・ドーナツのグラフのブロック（サーバーで SVG にする）                         |
| `official-clarity`         | Microsoft Clarity（ヒートマップ・録画）。同意を待ち、非公開・会員限定のページには入れない               |
| `official-code-enhancer`   | コードのハイライト（Prism.js）とコピーのボタン                                                          |
| `official-code-lines`      | コードブロックの行番号とファイル名                                                                      |
| `official-embeds`          | YouTube・Vimeo・地図・CodePen・Google カレンダー／フォーム・X と Threads の投稿などの埋め込みのブロック |
| `official-external-links`  | 外部リンクを新しいタブで開き、`rel="noopener nofollow"` とアイコンを付ける（ブラウザーで動く）          |
| `official-lightbox`        | 記事の画像をクリックで全画面表示（前後の移動・キーボード操作・キャプション）                            |
| `official-link-embed`      | URL だけの段落を OGP / oEmbed のリンクカードにする（保存のときに一度だけ取得）                          |
| `official-mermaid`         | Mermaid の図（図のあるページだけで読み込む）                                                            |
| `official-order-notifier`  | 注文と通知を Slack・Webhook に送る（通知のチャネルにもなる）                                            |
| `official-page-toc`        | 目次と読み進めの進捗バー                                                                                |
| `official-plantuml`        | PlantUML の図（PlantUML のサーバーの画像にする。スクリプトを足さない）                                  |
| `official-post-navigation` | 前後の記事へのリンクの見た目（どの記事かは本体の設定 `[adjacent_articles]`）                            |
| `official-reading-time`    | 読了時間・文字数                                                                                        |
| `official-share-buttons`   | SNS の共有ボタン（X・LINE・URL のコピー・Facebook・はてな・Bluesky・Threads など）                      |
| `official-shop-rules`      | 送料・クーポン・税                                                                                      |
| `official-translate`      | 自動翻訳（DeepL・Google・Claude。本体の `[i18n.translation].provider` に指定する）                            |

| テーマ              | 内容                                                                             |
| ------------------- | -------------------------------------------------------------------------------- |
| `app-shell`         | アプリのような画面（上のツールバー・横のメニュー・浮かぶボタン）。スクリプトなし |
| `cyber-neon`        | ネオンのサイバーパンク風                                                         |
| `emerald-luxury`    | エメラルドと金の高級感のある見た目                                               |
| `minimal-editorial` | 余白の多い読み物向け                                                             |
| `roastery`          | 小さな店のショップ向け（コーヒーの焙煎所の例）                                   |
| `trailhead`         | 掲示板のあるコミュニティ向け（山歩きの例）                                       |

## 構成

- `plugins/<名前>/`: 1 プラグイン = 1 ディレクトリ（`plugin.manifest.json`・ビルド済みの `plugin.wasm`・ソース）。ストアの ZIP にはソース（`Cargo.toml`・`src/`）を入れない。
- `themes/<ID>/`: 1 テーマ = 1 ディレクトリ（`theme.json`・`templates/`・`assets/`・`locales/`）。文言は `locales/<言語>.json` に持つ（本体 v0.13.0 から）。
- `crates/plugin-tests/`: ビルド済みの `plugin.wasm` を本体のホスト（`aegis-runtime`）で動かすテストと、テーマを本体のテーマエンジン（`aegis-theme`）で検査・描画するテスト。
    - `tests/conformance.rs` は `plugins/*` のすべてにかける適合検査（マニフェストと実体の一致、宣言したフックの export、通信・保存の宣言と `plugin.wasm` の import、設定・ブロックの宣言の検査、サイズとリソースの上限、宣言していないフックの拒否）。プラグインを足すと、テストを書かなくても対象になる。
- SDK（`aegis-plugin-sdk`）とテスト用のホストは、本体のタグを git で参照する（ルートの `Cargo.toml` の `[workspace.dependencies]`）。

## 開発

```bash
rustup target add wasm32-unknown-unknown

cargo test --workspace                 # plugin.wasm を本体のホストで動かす
node scripts/build-wasm.mjs            # plugins/*/plugin.wasm をビルドし直す
node scripts/build-wasm.mjs --check    # ビルドしたものとコミット済みの plugin.wasm を比べる
```

ソースを直したら `plugin.wasm` もビルドし直してコミットします。Wasm のバイト列はビルドした環境で変わるため、CI は「ビルドできること」と「コミットした `plugin.wasm` がテストを通ること」だけを確かめ、ソースとの一致は確かめません。プラグインの書き方は本体の [docs/plugin_sdk_guide.ja.md](https://github.com/takumi-mr/AegisCMS/blob/main/docs/plugin_sdk_guide.ja.md)。

## リリース

1. プラグインのバージョン（`plugin.manifest.json` と `Cargo.toml` の `version`）を上げ、`CHANGELOG.md` に書く。テーマは `theme.json` の `version` を上げる。
2. main に入れたら、このリポジトリにタグ（例: `v2026.11.28`）を打つ。
3. AegisCMS-Store の `store.json` の `sources.plugins.ref` をそのタグにする。ストアが、まだ出していないバージョンだけを ZIP にして配る。

本体の新しい版に合わせるときは、ルートの `Cargo.toml` の `tag` をまとめて上げ、テストを通してから出します。

## ライセンス

MIT OR Apache-2.0（本体と同じ）。
