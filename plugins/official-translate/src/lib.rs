//! 公式プラグイン: 自動翻訳（DeepL / Google / Claude）。
//!
//! `translate` フックだけを実装する。サーバーの `[i18n.translation].provider =
//! "plugin:official-translate"` に指定すると、ホストが渡した文字列を選んだサービスで訳して返す。
//!
//! 設定（サーバーの `[plugins.settings.official-translate]`）:
//!
//! | キー | 内容 |
//! | --- | --- |
//! | `provider` | `deepl`（既定）・`google`・`claude` |
//! | `deepl_api_key` | DeepL のキー。`:fx` で終わるキーは無料の API。`env:NAME` で環境変数から |
//! | `google_api_key` | Google Cloud Translation（Basic / v2）のキー。`env:NAME` で環境変数から |
//! | `formality` | DeepL の丁寧さ（`default`・`prefer_more`・`prefer_less`） |
//! | `anthropic_api_key` | Anthropic のキー。`env:NAME` で環境変数から |
//! | `model` | Claude のモデル（既定 `claude-haiku-5-5`） |
//! | `instructions` | Claude への追加の指示（文体・用語） |
//!
//! 通信先はマニフェストの `capabilities.network.allowed_domains` に書いてある。

use aegis_plugin_sdk::prelude::*;

mod claude;
mod deepl;
mod google;

#[derive(Default)]
pub struct TranslatePlugin;

/// 設定値を読む。空は未設定として扱う
pub(crate) fn setting(key: &str) -> Option<String> {
    config::get(key)
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

pub(crate) fn required(key: &str) -> Result<String> {
    setting(key).ok_or_else(|| PluginError::Rejected(format!("{} is not configured", key)))
}

/// 翻訳サービスの応答の状態を、ホストが再試行するか決める失敗に直す。
/// 設定の誤り・キーの拒否・上限超過は再試行しても直らないので `Rejected`、
/// 混雑・サービス側の不調（429・5xx・529）は `Execution`（再試行する）
pub(crate) fn check_status(service: &str, response: &http::Response) -> Result<()> {
    if response.is_success() {
        return Ok(());
    }
    let detail = format!(
        "{} answered {}: {}",
        service,
        response.status,
        response.body.chars().take(200).collect::<String>()
    );
    match response.status {
        429 | 500..=599 => Err(PluginError::Execution(detail)),
        _ => Err(PluginError::Rejected(detail)),
    }
}

/// 言語の先頭の部分（`en-US` → `en`）
pub(crate) fn primary(code: &str) -> String {
    code.split(['-', '_'])
        .next()
        .unwrap_or(code)
        .to_ascii_lowercase()
}

impl Plugin for TranslatePlugin {
    fn translate(&mut self, request: TranslateRequest) -> Result<TranslateResponse> {
        if request.segments.is_empty() {
            return Ok(TranslateResponse::default());
        }
        let segments = match setting("provider").as_deref() {
            None | Some("deepl") => deepl::translate(&request)?,
            Some("google") => google::translate(&request)?,
            Some("claude") => claude::translate(&request)?,
            Some(other) => {
                return Err(PluginError::Rejected(format!(
                    "Unknown provider \"{}\" (deepl, google or claude)",
                    other
                )))
            }
        };
        Ok(TranslateResponse { segments })
    }
}

aegis_plugin_sdk::register_plugin!(TranslatePlugin);

#[cfg(test)]
mod tests {
    use super::*;
    use aegis_plugin_sdk::host::mock;

    #[test]
    fn test_primary() {
        assert_eq!(primary("en-US"), "en");
        assert_eq!(primary("pt_BR"), "pt");
        assert_eq!(primary("JA"), "ja");
    }

    #[test]
    fn test_statuses_decide_whether_the_host_retries() {
        let answer = |status| http::Response {
            status,
            ..Default::default()
        };
        assert!(check_status("X", &answer(200)).is_ok());
        for status in [429, 500, 503, 529] {
            assert!(matches!(
                check_status("X", &answer(status)),
                Err(PluginError::Execution(_))
            ));
        }
        for status in [400, 401, 403, 456] {
            assert!(matches!(
                check_status("X", &answer(status)),
                Err(PluginError::Rejected(_))
            ));
        }
    }

    #[test]
    fn test_a_missing_key_and_an_unknown_provider_are_not_retried() {
        mock::reset();
        let request = TranslateRequest {
            source_locale: "en".to_string(),
            target_locale: "ja".to_string(),
            segments: vec![TranslationSegment {
                id: "title".to_string(),
                text: "Hello".to_string(),
                format: SegmentFormat::Plain,
            }],
        };
        let mut plugin = TranslatePlugin;
        assert!(matches!(
            plugin.translate(request.clone()),
            Err(PluginError::Rejected(_))
        ));
        mock::set_config("provider", "google");
        assert!(matches!(
            plugin.translate(request),
            Err(PluginError::Rejected(_))
        ));
    }

    #[test]
    fn test_no_segments_means_no_request() {
        mock::reset();
        let mut plugin = TranslatePlugin;
        let response = plugin
            .translate(TranslateRequest {
                source_locale: "en".to_string(),
                target_locale: "ja".to_string(),
                segments: vec![],
            })
            .unwrap();
        assert!(response.segments.is_empty());
        assert!(mock::take_http_requests().is_empty());
    }
}
