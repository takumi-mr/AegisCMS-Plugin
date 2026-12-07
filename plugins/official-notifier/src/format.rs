//! 通知の文面を、送り先のサービスの形（Slack・Discord・Teams・JSON）にする

use serde_json::{json, Value};

/// 送る内容。文面（`title` と `lines`）と、JSON 形式でそのまま送る元のデータ
pub struct Message {
    pub title: String,
    pub lines: Vec<String>,
    pub raw: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Slack,
    Discord,
    Teams,
    Json,
}

impl Format {
    /// 設定の `format`。`auto` と未設定は `None`（アドレスから決める）
    pub fn parse(value: Option<&str>) -> Option<Format> {
        match value.map(str::trim) {
            Some("slack") => Some(Format::Slack),
            Some("discord") => Some(Format::Discord),
            Some("teams") => Some(Format::Teams),
            Some("json") => Some(Format::Json),
            _ => None,
        }
    }

    /// アドレスのホストから送り先のサービスを決める。分からなければ Slack の形
    /// （`{"text": ...}` は Mattermost などの互換の Webhook でも通じる）
    pub fn detect(url: &str) -> Format {
        let host = host_of(url);
        let under = |domain: &str| host == domain || host.ends_with(&format!(".{}", domain));
        if under("discord.com") || under("discordapp.com") {
            Format::Discord
        } else if under("office.com")
            || under("office365.com")
            || under("logic.azure.com")
            || under("powerplatform.com")
            || under("webhook.office.com")
        {
            Format::Teams
        } else {
            Format::Slack
        }
    }
}

/// エラーに書く送信先の名前（ホストだけ。アドレスの後ろの部分にある秘密の値は出さない）
pub fn host_label(url: &str) -> String {
    host_of(url)
}

fn host_of(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let authority = authority.rsplit('@').next().unwrap_or("");
    authority
        .split(':')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
}

/// 1 メッセージの文字数の上限（サービスの上限より少し小さく取る）
const SLACK_MAX: usize = 3500;
const DISCORD_MAX: usize = 1900;
const TEAMS_MAX: usize = 3500;

fn cut(text: String, max: usize) -> String {
    if text.chars().count() <= max {
        return text;
    }
    text.chars().take(max).collect::<String>() + "\n…"
}

/// Slack は `&` `<` `>` を特別に扱う（`<!channel>` や `<@U123>` で全員に通知できてしまうため、無効にする）
fn slack_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

pub fn render(message: &Message, format: Format) -> Value {
    let body = message.lines.join("\n");
    match format {
        Format::Slack => {
            let text = format!(
                "*{}*\n{}",
                slack_escape(&message.title),
                slack_escape(&body)
            );
            json!({ "text": cut(text, SLACK_MAX) })
        }
        Format::Discord => {
            let text = format!("**{}**\n{}", message.title, body);
            // 文面の `@everyone` や `<@id>` で誰にも通知しない
            json!({
                "content": cut(text, DISCORD_MAX),
                "allowed_mentions": { "parse": [] },
            })
        }
        Format::Teams => {
            // Teams の TextBlock は Markdown の段落で改行するので、改行を 2 つにする
            let paragraphs = cut(body, TEAMS_MAX).replace('\n', "\n\n");
            let mut blocks = vec![json!({
                "type": "TextBlock",
                "text": message.title,
                "weight": "Bolder",
                "size": "Medium",
                "wrap": true,
            })];
            if !paragraphs.trim().is_empty() {
                blocks.push(json!({ "type": "TextBlock", "text": paragraphs, "wrap": true }));
            }
            json!({
                "type": "message",
                "attachments": [{
                    "contentType": "application/vnd.microsoft.card.adaptive",
                    "contentUrl": null,
                    "content": {
                        "$schema": "http://adaptivecards.io/schemas/adaptive-card.json",
                        "type": "AdaptiveCard",
                        "version": "1.4",
                        "body": blocks,
                    },
                }],
            })
        }
        Format::Json => message.raw.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message() -> Message {
        Message {
            title: "Order paid".to_string(),
            lines: vec!["• Mug × 2".to_string(), "Coupon: SPRING".to_string()],
            raw: json!({ "kind": "x" }),
        }
    }

    #[test]
    fn test_the_service_is_detected_from_the_address() {
        let detect = Format::detect;
        assert_eq!(
            detect("https://hooks.slack.com/services/T/B/X"),
            Format::Slack
        );
        assert_eq!(
            detect("https://discord.com/api/webhooks/1/abc"),
            Format::Discord
        );
        assert_eq!(
            detect("https://ptb.discord.com/api/webhooks/1/abc"),
            Format::Discord
        );
        assert_eq!(
            detect("https://discordapp.com/api/webhooks/1/abc"),
            Format::Discord
        );
        assert_eq!(
            detect("https://prod-12.japaneast.logic.azure.com:443/workflows/x"),
            Format::Teams
        );
        assert_eq!(
            detect("https://default1.environment.api.powerplatform.com/powerautomate/x"),
            Format::Teams
        );
        assert_eq!(
            detect("https://contoso.webhook.office.com/webhookb2/x"),
            Format::Teams
        );
        assert_eq!(detect("https://chat.example.com/hooks/abc"), Format::Slack);
        // A look-alike host is not Discord
        assert_eq!(detect("https://discord.com.evil.example/x"), Format::Slack);
        assert_eq!(detect("https://evil.example/discord.com"), Format::Slack);
    }

    #[test]
    fn test_parse_leaves_auto_to_the_address() {
        assert_eq!(Format::parse(Some("discord")), Some(Format::Discord));
        assert_eq!(Format::parse(Some(" json ")), Some(Format::Json));
        assert_eq!(Format::parse(Some("auto")), None);
        assert_eq!(Format::parse(None), None);
    }

    #[test]
    fn test_slack_escapes_the_mention_syntax() {
        let mut m = message();
        m.title = "Hi <!channel> & <@U1>".to_string();
        let text = render(&m, Format::Slack)["text"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(
            text.starts_with("*Hi &lt;!channel&gt; &amp; &lt;@U1&gt;*\n"),
            "{}",
            text
        );
        assert!(text.ends_with("• Mug × 2\nCoupon: SPRING"));
    }

    #[test]
    fn test_discord_pings_nobody_and_stays_under_the_limit() {
        let mut m = message();
        m.lines = vec!["@everyone ".to_string() + &"あ".repeat(5000)];
        let payload = render(&m, Format::Discord);
        assert_eq!(payload["allowed_mentions"]["parse"], json!([]));
        let content = payload["content"].as_str().unwrap();
        assert!(content.starts_with("**Order paid**\n@everyone"));
        assert!(
            content.chars().count() <= 2000,
            "{}",
            content.chars().count()
        );
        assert!(content.ends_with('…'));
    }

    #[test]
    fn test_teams_gets_an_adaptive_card() {
        let payload = render(&message(), Format::Teams);
        assert_eq!(payload["type"], "message");
        let attachment = &payload["attachments"][0];
        assert_eq!(
            attachment["contentType"],
            "application/vnd.microsoft.card.adaptive"
        );
        let body = &attachment["content"]["body"];
        assert_eq!(body[0]["text"], "Order paid");
        assert_eq!(body[1]["text"], "• Mug × 2\n\nCoupon: SPRING");
    }

    #[test]
    fn test_json_is_the_raw_data() {
        assert_eq!(render(&message(), Format::Json), json!({ "kind": "x" }));
    }
}
