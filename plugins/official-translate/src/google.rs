//! Google Cloud Translation（Basic / v2、`POST /language/translate/v2`）。
//! `format` は 1 回の呼び出しごとの指定なので、プレーンな文字列と HTML の文字列を別々の呼び出しにする

use crate::{check_status, primary, required};
use aegis_plugin_sdk::prelude::*;
use serde_json::{json, Value};

const ENDPOINT: &str = "https://translation.googleapis.com/language/translate/v2";
/// Google が 1 回に受け付ける文字列の数は 128 まで
const MAX_TEXTS: usize = 100;

/// 言語のコード。中国語だけ、簡体字（`zh-CN`）と繁体字（`zh-TW`）を分ける
fn language(code: &str) -> String {
    let normalized = code.replace('_', "-").to_ascii_lowercase();
    match normalized.as_str() {
        "zh" | "zh-cn" | "zh-hans" | "zh-sg" => "zh-CN".to_string(),
        "zh-tw" | "zh-hk" | "zh-hant" => "zh-TW".to_string(),
        _ => primary(code),
    }
}

fn body(request: &TranslateRequest, texts: &[&str], html: bool) -> Value {
    json!({
        "q": texts,
        "source": language(&request.source_locale),
        "target": language(&request.target_locale),
        "format": if html { "html" } else { "text" },
    })
}

/// 応答から訳を取り出す。数が合わなければ失敗（ホストが再試行する）
fn parse(response_body: &str, expected: usize) -> Result<Vec<String>> {
    let value: Value = serde_json::from_str(response_body)
        .map_err(|e| PluginError::Execution(format!("Google answered invalid JSON: {}", e)))?;
    let texts: Vec<String> = value["data"]["translations"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item["translatedText"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    if texts.len() != expected {
        return Err(PluginError::Execution(format!(
            "Google returned {} translations for {} texts",
            texts.len(),
            expected
        )));
    }
    Ok(texts)
}

pub fn translate(request: &TranslateRequest) -> Result<Vec<TranslatedSegment>> {
    let key = required("google_api_key")?;
    let mut out = Vec::with_capacity(request.segments.len());
    for html in [false, true] {
        let group: Vec<&TranslationSegment> = request
            .segments
            .iter()
            .filter(|s| (s.format == SegmentFormat::Html) == html)
            .collect();
        for chunk in group.chunks(MAX_TEXTS) {
            let texts: Vec<&str> = chunk.iter().map(|s| s.text.as_str()).collect();
            let call = http::Request::post_json(ENDPOINT, &body(request, &texts, html))?
                .header("x-goog-api-key", key.as_str());
            let response = http::fetch(&call)?;
            check_status("Google", &response)?;
            for (segment, text) in chunk.iter().zip(parse(&response.body, chunk.len())?) {
                out.push(TranslatedSegment {
                    id: segment.id.clone(),
                    text,
                });
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use aegis_plugin_sdk::host::mock;

    fn request() -> TranslateRequest {
        TranslateRequest {
            source_locale: "en-US".to_string(),
            target_locale: "ja".to_string(),
            segments: vec![
                TranslationSegment {
                    id: "title".to_string(),
                    text: "Hello".to_string(),
                    format: SegmentFormat::Plain,
                },
                TranslationSegment {
                    id: "b:0:text".to_string(),
                    text: "<p>Hi</p>".to_string(),
                    format: SegmentFormat::Html,
                },
            ],
        }
    }

    #[test]
    fn test_languages() {
        assert_eq!(language("en-US"), "en");
        assert_eq!(language("ja"), "ja");
        assert_eq!(language("zh"), "zh-CN");
        assert_eq!(language("zh_Hant"), "zh-TW");
        assert_eq!(language("pt-BR"), "pt");
    }

    #[test]
    fn test_the_request_carries_the_key_and_the_format() {
        mock::reset();
        mock::set_config("google_api_key", "AIza-test");
        // The mock host answers with an empty body, so only the request is checked
        let _ = translate(&request());
        let calls = mock::take_http_requests();
        assert_eq!(calls.len(), 1, "stops at the first unreadable answer");
        assert_eq!(calls[0].url, ENDPOINT);
        assert_eq!(calls[0].headers["x-goog-api-key"], "AIza-test");
        let sent: Value = serde_json::from_str(calls[0].body.as_deref().unwrap()).unwrap();
        assert_eq!(sent["q"], json!(["Hello"]));
        assert_eq!(sent["source"], "en");
        assert_eq!(sent["target"], "ja");
        assert_eq!(sent["format"], "text");
        assert_eq!(body(&request(), &["<p>x</p>"], true)["format"], "html");
    }

    #[test]
    fn test_parse_checks_the_count() {
        let ok = r#"{"data":{"translations":[{"translatedText":"こんにちは"},{"translatedText":"<p>やあ</p>"}]}}"#;
        assert_eq!(parse(ok, 2).unwrap(), vec!["こんにちは", "<p>やあ</p>"]);
        assert!(matches!(parse(ok, 3), Err(PluginError::Execution(_))));
        assert!(matches!(parse("oops", 1), Err(PluginError::Execution(_))));
    }

    #[test]
    fn test_a_missing_key_is_not_retried() {
        mock::reset();
        assert!(matches!(
            translate(&request()),
            Err(PluginError::Rejected(_))
        ));
    }
}
