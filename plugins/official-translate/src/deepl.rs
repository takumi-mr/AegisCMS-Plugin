//! DeepL（`POST /v2/translate`）。`tag_handling` は 1 回の呼び出しごとの指定なので、
//! プレーンな文字列と HTML の文字列を別々の呼び出しにする

use crate::{check_status, primary, required, setting};
use aegis_plugin_sdk::prelude::*;
use serde_json::{json, Value};

/// DeepL が 1 回に受け付ける文字列の数
const MAX_TEXTS: usize = 50;

/// 無料のキーは `:fx` で終わり、別のホストを使う
fn endpoint(key: &str) -> &'static str {
    if key.ends_with(":fx") {
        "https://api-free.deepl.com/v2/translate"
    } else {
        "https://api.deepl.com/v2/translate"
    }
}

/// 原文の言語（`EN`）。地域は付けない
fn source_language(code: &str) -> String {
    primary(code).to_ascii_uppercase()
}

/// 訳す先の言語。英語とポルトガル語は地域を決める必要がある（`EN` / `PT` だけの指定は受け付けない）
fn target_language(code: &str) -> String {
    let normalized = code.replace('_', "-").to_ascii_uppercase();
    match normalized.as_str() {
        "EN" => "EN-US".to_string(),
        "PT" => "PT-BR".to_string(),
        "ZH-CN" | "ZH-HANS" => "ZH-HANS".to_string(),
        "ZH-TW" | "ZH-HK" | "ZH-HANT" => "ZH-HANT".to_string(),
        "EN-US" | "EN-GB" | "PT-BR" | "PT-PT" => normalized,
        _ => primary(code).to_ascii_uppercase(),
    }
}

/// 1 回の呼び出しの本文
fn body(request: &TranslateRequest, texts: &[&str], html: bool) -> Value {
    let mut body = json!({
        "text": texts,
        "source_lang": source_language(&request.source_locale),
        "target_lang": target_language(&request.target_locale),
    });
    if html {
        body["tag_handling"] = json!("html");
    }
    // 丁寧さに対応しない言語では DeepL が 400 を返すので、選んだときだけ送る
    if let Some(formality) = setting("formality").filter(|value| value != "default") {
        body["formality"] = json!(formality);
    }
    body
}

/// 応答から訳を取り出す。数が合わなければ失敗（ホストが再試行する）
fn parse(response_body: &str, expected: usize) -> Result<Vec<String>> {
    let value: Value = serde_json::from_str(response_body)
        .map_err(|e| PluginError::Execution(format!("DeepL answered invalid JSON: {}", e)))?;
    let texts: Vec<String> = value["translations"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item["text"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    if texts.len() != expected {
        return Err(PluginError::Execution(format!(
            "DeepL returned {} translations for {} texts",
            texts.len(),
            expected
        )));
    }
    Ok(texts)
}

pub fn translate(request: &TranslateRequest) -> Result<Vec<TranslatedSegment>> {
    let key = required("deepl_api_key")?;
    let mut out = Vec::with_capacity(request.segments.len());
    for html in [false, true] {
        let group: Vec<&TranslationSegment> = request
            .segments
            .iter()
            .filter(|s| (s.format == SegmentFormat::Html) == html)
            .collect();
        for chunk in group.chunks(MAX_TEXTS) {
            let texts: Vec<&str> = chunk.iter().map(|s| s.text.as_str()).collect();
            let call = http::Request::post_json(endpoint(&key), &body(request, &texts, html))?
                .header("Authorization", format!("DeepL-Auth-Key {}", key));
            let response = http::fetch(&call)?;
            check_status("DeepL", &response)?;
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

    fn request(target: &str) -> TranslateRequest {
        TranslateRequest {
            source_locale: "en-US".to_string(),
            target_locale: target.to_string(),
            segments: vec![
                TranslationSegment {
                    id: "title".to_string(),
                    text: "Hello".to_string(),
                    format: SegmentFormat::Plain,
                },
                TranslationSegment {
                    id: "b:0:text".to_string(),
                    text: "<p>Hi <b>there</b></p>".to_string(),
                    format: SegmentFormat::Html,
                },
            ],
        }
    }

    #[test]
    fn test_languages() {
        assert_eq!(source_language("en-US"), "EN");
        assert_eq!(target_language("ja"), "JA");
        assert_eq!(target_language("en"), "EN-US");
        assert_eq!(target_language("en-gb"), "EN-GB");
        assert_eq!(target_language("pt"), "PT-BR");
        assert_eq!(target_language("pt_PT"), "PT-PT");
        assert_eq!(target_language("zh-TW"), "ZH-HANT");
        assert_eq!(target_language("de-AT"), "DE");
    }

    #[test]
    fn test_the_free_key_uses_the_free_host() {
        assert!(endpoint("abc:fx").starts_with("https://api-free.deepl.com/"));
        assert!(endpoint("abc").starts_with("https://api.deepl.com/"));
    }

    #[test]
    fn test_plain_and_html_are_sent_in_separate_calls() {
        mock::reset();
        mock::set_config("deepl_api_key", "secret:fx");
        mock::set_config("formality", "prefer_more");
        // The mock host answers with an empty body, so only the requests are checked
        let _ = translate(&request("ja"));
        let calls = mock::take_http_requests();
        assert_eq!(calls.len(), 1, "stops at the first unreadable answer");
        assert_eq!(calls[0].url, "https://api-free.deepl.com/v2/translate");
        assert_eq!(
            calls[0].headers["Authorization"],
            "DeepL-Auth-Key secret:fx"
        );
        let sent: Value = serde_json::from_str(calls[0].body.as_deref().unwrap()).unwrap();
        assert_eq!(sent["text"], json!(["Hello"]));
        assert_eq!(sent["source_lang"], "EN");
        assert_eq!(sent["target_lang"], "JA");
        assert_eq!(sent["formality"], "prefer_more");
        assert!(sent.get("tag_handling").is_none());

        let html = body(&request("ja"), &["<p>x</p>"], true);
        assert_eq!(html["tag_handling"], "html");
    }

    #[test]
    fn test_parse_checks_the_count() {
        let ok = r#"{"translations":[{"text":"こんにちは"},{"text":"<p>やあ</p>"}]}"#;
        assert_eq!(parse(ok, 2).unwrap(), vec!["こんにちは", "<p>やあ</p>"]);
        assert!(matches!(parse(ok, 3), Err(PluginError::Execution(_))));
        assert!(matches!(parse("oops", 1), Err(PluginError::Execution(_))));
    }

    #[test]
    fn test_a_missing_key_is_not_retried() {
        mock::reset();
        assert!(matches!(
            translate(&request("ja")),
            Err(PluginError::Rejected(_))
        ));
    }
}
