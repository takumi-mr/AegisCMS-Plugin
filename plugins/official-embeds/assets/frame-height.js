// official-embeds: X・Threads の投稿の iframe の高さを、埋め込み先のページから届く高さの知らせに合わせる。
// 送り元のオリジンが X・Threads のもので、送り元がこのプラグインの投稿の iframe のときだけ使う。
// 動かなくても、iframe はブロックの `height` の高さで表示される。
(() => {
  "use strict";

  const MIN = 100;
  const MAX = 5000;

  // X: {"twttr.embed": {"method": "twttr.private.resize", "params": [{"height": 225, ...}]}}
  const xHeight = (data) => {
    let message = data;
    if (typeof message === "string") {
      try {
        message = JSON.parse(message);
      } catch {
        return NaN;
      }
    }
    const embed = message && message["twttr.embed"];
    if (
      !embed ||
      embed.method !== "twttr.private.resize" ||
      !Array.isArray(embed.params)
    ) {
      return NaN;
    }
    return Number(embed.params[0] && embed.params[0].height);
  };

  // Threads: 高さの数値（文字列のこともある）
  const threadsHeight = (data) =>
    typeof data === "number" ||
    (typeof data === "string" && /^\d+(\.\d+)?$/.test(data))
      ? Number(data)
      : NaN;

  const SOURCES = {
    "https://platform.twitter.com": {
      selector: ".oe-x iframe",
      height: xHeight,
    },
    "https://www.threads.com": {
      selector: ".oe-threads iframe",
      height: threadsHeight,
    },
  };

  window.addEventListener("message", (event) => {
    const source = SOURCES[event.origin];
    if (!source) return;
    const height = source.height(event.data);
    if (!Number.isFinite(height) || height <= 0) return;
    for (const frame of document.querySelectorAll(source.selector)) {
      if (frame.contentWindow === event.source) {
        frame.height = String(Math.round(Math.min(MAX, Math.max(MIN, height))));
        // 高さが合ったら、枠のスクロールバーを出さない（高さが届くまでは、長い投稿もスクロールで読める）
        frame.scrolling = "no";
        return;
      }
    }
  });
})();
