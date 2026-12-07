//! 公式プラグイン: Slack・Discord・Microsoft Teams・JSON Webhook への通知。
//!
//! - `on-order-status-changed`: 注文の作成・状態の変化を送る（`notify_on` の状態のみ）
//! - `on-content-published`: コンテンツの公開を送る（`notify_published = true` のとき）
//! - `send-notification`: 通知のチャネルになる（サーバーの `[notifications].channels` に
//!   `"plugin:official-notifier"`）。ホストがテンプレートから作った通知（注文・監査イベント）を送る。
//!   チャネルとして使うなら、注文が二重に届かないよう `notify_on = "none"` にする
//!
//! 設定（サーバーの `[plugins.settings.official-notifier]`）:
//!
//! | キー | 内容 |
//! | --- | --- |
//! | `webhook_url` | 送信先（必須）。`env:NAME` で環境変数から |
//! | `more_webhook_urls` | ほかの送信先（1 行に 1 つ）。通知はすべてに送る（合わせて 8 つまで） |
//! | `format` | `auto`（既定。アドレスから Slack・Discord・Teams を決める）・`slack`・`discord`・`teams`・`json` |
//! | `notify_on` | 通知する注文の状態（カンマ区切り。既定 `pending_payment,paid,cancelled`。`none` で送らない） |
//! | `notify_published` | `true` でコンテンツの公開を送る（既定 `false`） |
//! | `published_types` | 公開を送るコンテンツの種類（カンマ区切り。空ならすべて） |
//! | `channel_recipients` | チャネルとして送る宛先: `staff`（既定。運営者向けの通知だけ）か `all`（顧客向けも） |
//! | `channel_kinds` | チャネルとして送る通知の種類（カンマ区切りの前方一致。例 `audit.,order.placed`。空ならすべて） |
//! | `extra_allowed_domains` | 送ってよいドメインに足す（本体が読む。Teams の Workflows など） |
//!
//! 送信先のドメインはマニフェストの `capabilities.network.allowed_domains`（Slack・Discord・Teams の
//! 既定）か、設定 `extra_allowed_domains` に含めること。

use aegis_plugin_sdk::prelude::*;

mod format;

use format::{render, Format, Message};

#[derive(Default)]
pub struct NotifierPlugin;

const DEFAULT_NOTIFY_ON: &str = "pending_payment,paid,cancelled";
/// 1 回のフックで使える HTTP の回数
const MAX_DESTINATIONS: usize = 8;

/// 小数部を持たない通貨（Stripe の zero-decimal currencies）
const ZERO_DECIMAL_CURRENCIES: [&str; 16] = [
    "bif", "clp", "djf", "gnf", "jpy", "kmf", "krw", "mga", "pyg", "rwf", "ugx", "vnd", "vuv",
    "xaf", "xof", "xpf",
];

/// 最小単位の金額を表示用にする（`1200, "jpy"` → `¥1,200`、`1250, "usd"` → `USD 12.50`）
fn money(amount: i64, currency: &str) -> String {
    let sign = if amount < 0 { "-" } else { "" };
    let abs = amount.unsigned_abs();
    if ZERO_DECIMAL_CURRENCIES.contains(&currency) {
        let symbol = if currency == "jpy" {
            "¥".to_string()
        } else {
            format!("{} ", currency.to_ascii_uppercase())
        };
        format!("{}{}{}", sign, symbol, group(&abs.to_string()))
    } else {
        format!(
            "{}{} {}.{:02}",
            sign,
            currency.to_ascii_uppercase(),
            group(&(abs / 100).to_string()),
            abs % 100
        )
    }
}

fn group(digits: &str) -> String {
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

fn status_label(status: Option<&str>) -> &'static str {
    match status {
        Some("pending_payment") => "New order (awaiting payment)",
        Some("paid") => "Order paid",
        Some("shipped") => "Order shipped",
        Some("completed") => "Order completed",
        Some("cancelled") => "Order cancelled",
        _ => "Order updated",
    }
}

fn setting(key: &str) -> Option<String> {
    config::get(key)
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn csv(key: &str) -> Vec<String> {
    setting(key)
        .unwrap_or_default()
        .split(',')
        .map(|item| item.trim().to_string())
        .filter(|item| !item.is_empty())
        .collect()
}

/// 注文の通知の文面
fn order_message(change: &OrderStatusChange) -> Result<Message> {
    let order = &change.order;
    let customer = if order.customer_name.is_empty() {
        "-"
    } else {
        &order.customer_name
    };
    let title = format!(
        "{} {} — {} ({})",
        status_label(change.to_status.as_deref()),
        order.order_number.as_deref().unwrap_or("-"),
        money(order.total, &order.currency),
        customer
    );
    let mut lines: Vec<String> = order
        .lines
        .iter()
        .map(|line| format!("• {} × {}", line.title, line.quantity))
        .collect();
    if let Some(code) = &order.coupon_code {
        lines.push(format!("Coupon: {}", code));
    }
    Ok(Message {
        title,
        lines,
        raw: serde_json::to_value(change)?,
    })
}

/// コンテンツの公開の文面
fn published_message(content: &PublishedContent) -> Result<Message> {
    Ok(Message {
        title: format!("Published: {}", content.title),
        lines: vec![
            format!("{} /{}", content.content_type, content.slug),
            content.published_at.clone(),
        ],
        raw: serde_json::to_value(content)?,
    })
}

/// 通知のチャネルの文面（件名を見出し、本文をそのまま）
fn channel_message(message: &NotificationMessage) -> Result<Message> {
    Ok(Message {
        title: message.subject.clone(),
        lines: vec![message.body.trim_end().to_string()],
        raw: serde_json::to_value(message)?,
    })
}

/// チャネルとして送るか（`channel_recipients` / `channel_kinds`）
fn wants_notification(message: &NotificationMessage) -> bool {
    let all_recipients =
        setting("channel_recipients").is_some_and(|value| value.eq_ignore_ascii_case("all"));
    if !all_recipients && message.recipient != Recipient::Staff {
        return false;
    }
    let prefixes = csv("channel_kinds");
    prefixes.is_empty()
        || prefixes
            .iter()
            .any(|p| message.kind.starts_with(p.as_str()))
}

/// 送信先の一覧（`webhook_url` と、`more_webhook_urls` の 1 行に 1 つ）
fn destinations() -> Result<Vec<String>> {
    let first = setting("webhook_url")
        .ok_or_else(|| PluginError::Rejected("webhook_url is not configured".to_string()))?;
    let mut urls = vec![first];
    for line in setting("more_webhook_urls").unwrap_or_default().lines() {
        let line = line.trim();
        if !line.is_empty() && !urls.iter().any(|u| u == line) {
            urls.push(line.to_string());
        }
    }
    urls.truncate(MAX_DESTINATIONS);
    Ok(urls)
}

/// 1 つの送信先に送る。4xx（429 を除く）は設定の誤りなので再試行しない
fn post(url: &str, format: Format, message: &Message) -> Result<()> {
    let response = http::fetch(&http::Request::post_json(url, &render(message, format))?)?;
    if response.is_success() {
        return Ok(());
    }
    let detail = format!(
        "{} answered {}: {}",
        format::host_label(url),
        response.status,
        response.body.chars().take(200).collect::<String>()
    );
    if (400..500).contains(&response.status) && response.status != 429 {
        Err(PluginError::Rejected(detail))
    } else {
        Err(PluginError::Execution(detail))
    }
}

/// すべての送信先に送る。1 つが失敗しても残りには送る。失敗があれば、再試行で直りうるもの
/// （通信の失敗・429・5xx）を優先して返す（再試行すると、成功した送信先にも二重に届きうる）
fn send(message: &Message) -> Result<()> {
    let forced = Format::parse(setting("format").as_deref());
    let mut failure: Option<PluginError> = None;
    for url in destinations()? {
        let format = forced.unwrap_or_else(|| Format::detect(&url));
        if let Err(error) = post(&url, format, message) {
            let transient = !matches!(error, PluginError::Rejected(_));
            if failure.is_none() || (transient && matches!(failure, Some(PluginError::Rejected(_))))
            {
                failure = Some(error);
            }
        }
    }
    failure.map_or(Ok(()), Err)
}

impl Plugin for NotifierPlugin {
    fn send_notification(&mut self, message: NotificationMessage) -> Result<Delivery> {
        if !wants_notification(&message) {
            return Ok(Delivery::Skipped);
        }
        send(&channel_message(&message)?)?;
        Ok(Delivery::Sent)
    }

    fn on_order_status_changed(&mut self, change: OrderStatusChange) -> Result<()> {
        // 空の設定値はホストから「未設定」として届くため、止めるときは `none` と書く
        let notify_on = setting("notify_on").unwrap_or_else(|| DEFAULT_NOTIFY_ON.to_string());
        if notify_on.eq_ignore_ascii_case("none") {
            return Ok(());
        }
        let wanted = change
            .to_status
            .as_deref()
            .is_some_and(|status| notify_on.split(',').any(|s| s.trim() == status));
        if !wanted {
            return Ok(());
        }
        send(&order_message(&change)?)
    }

    fn on_content_published(&mut self, content: PublishedContent) -> Result<()> {
        if !setting("notify_published").is_some_and(|v| v.eq_ignore_ascii_case("true")) {
            return Ok(());
        }
        let types = csv("published_types");
        if !types.is_empty() && !types.contains(&content.content_type) {
            return Ok(());
        }
        send(&published_message(&content)?)
    }
}

aegis_plugin_sdk::register_plugin!(NotifierPlugin);

#[cfg(test)]
mod tests {
    use super::*;
    use aegis_plugin_sdk::host::mock;

    const SLACK: &str = "https://hooks.slack.com/services/T/B/X";
    const DISCORD: &str = "https://discord.com/api/webhooks/1/abc";

    fn change(to: &str) -> OrderStatusChange {
        OrderStatusChange {
            order: OrderContext {
                order_number: Some("261023-ABC234".to_string()),
                currency: "jpy".to_string(),
                lines: vec![OrderLine {
                    title: "Mug".to_string(),
                    quantity: 2,
                    ..Default::default()
                }],
                total: 2900,
                customer_name: "Buyer".to_string(),
                ..Default::default()
            },
            from_status: None,
            to_status: Some(to.to_string()),
            occurred_at: "2026-10-23T00:00:00Z".to_string(),
        }
    }

    fn body_of(request: &http::Request) -> serde_json::Value {
        serde_json::from_str(request.body.as_deref().unwrap()).unwrap()
    }

    #[test]
    fn test_money() {
        assert_eq!(money(1_234_567, "jpy"), "¥1,234,567");
        assert_eq!(money(1250, "usd"), "USD 12.50");
        assert_eq!(money(5, "eur"), "EUR 0.05");
    }

    #[test]
    fn test_posts_selected_statuses_to_slack() {
        mock::reset();
        mock::set_config("webhook_url", SLACK);
        let mut plugin = NotifierPlugin;

        plugin
            .on_order_status_changed(change("pending_payment"))
            .unwrap();
        plugin.on_order_status_changed(change("shipped")).unwrap();
        let requests = mock::take_http_requests();
        assert_eq!(requests.len(), 1, "shipped is not in the default notify_on");
        assert_eq!(requests[0].url, SLACK);
        let text = body_of(&requests[0])["text"].as_str().unwrap().to_string();
        assert!(text.contains("261023-ABC234"), "{}", text);
        assert!(text.contains("¥2,900"), "{}", text);
        assert!(text.contains("Mug × 2"), "{}", text);

        mock::set_config("format", "json");
        mock::set_config("notify_on", "shipped");
        plugin.on_order_status_changed(change("shipped")).unwrap();
        let requests = mock::take_http_requests();
        assert_eq!(body_of(&requests[0])["to_status"], "shipped");
    }

    #[test]
    fn test_each_destination_gets_its_own_format() {
        mock::reset();
        mock::set_config("webhook_url", SLACK);
        mock::set_config("more_webhook_urls", &format!("{}\n\n{}\n", DISCORD, SLACK));
        NotifierPlugin
            .on_order_status_changed(change("paid"))
            .unwrap();
        let requests = mock::take_http_requests();
        assert_eq!(requests.len(), 2, "a repeated address is sent once");
        assert!(body_of(&requests[0]).get("text").is_some());
        assert!(body_of(&requests[1]).get("content").is_some());
        assert_eq!(requests[1].url, DISCORD);

        // A format in the settings applies to every destination
        mock::set_config("format", "teams");
        NotifierPlugin
            .on_order_status_changed(change("paid"))
            .unwrap();
        for request in mock::take_http_requests() {
            assert_eq!(body_of(&request)["type"], "message");
        }
    }

    #[test]
    fn test_published_content_is_off_until_enabled() {
        mock::reset();
        mock::set_config("webhook_url", DISCORD);
        let content =
            PublishedContent::new("1", "article", "Hello", "hello", "2026-12-07T00:00:00Z");
        let mut plugin = NotifierPlugin;

        plugin.on_content_published(content.clone()).unwrap();
        assert!(mock::take_http_requests().is_empty());

        mock::set_config("notify_published", "true");
        plugin.on_content_published(content.clone()).unwrap();
        let requests = mock::take_http_requests();
        assert_eq!(requests.len(), 1);
        let text = body_of(&requests[0])["content"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(text.contains("Published: Hello"), "{}", text);
        assert!(text.contains("article /hello"), "{}", text);

        mock::set_config("published_types", "page, product");
        plugin.on_content_published(content).unwrap();
        assert!(mock::take_http_requests().is_empty());
    }

    fn notification(kind: &str, recipient: Recipient) -> NotificationMessage {
        NotificationMessage {
            kind: kind.to_string(),
            recipient,
            html: None,
            subject: "【Shop】ログインをロックしました（root）".to_string(),
            body: "日時: 2026-10-23T05:00:00Z\nIP アドレス: 203.0.113.7\n".to_string(),
            data: serde_json::json!({ "audit": { "action": "session.create" } }),
        }
    }

    #[test]
    fn test_sends_staff_notifications_as_a_channel() {
        mock::reset();
        mock::set_config("webhook_url", SLACK);
        let mut plugin = NotifierPlugin;

        let sent = plugin
            .send_notification(notification("audit.session.create", Recipient::Staff))
            .unwrap();
        assert_eq!(sent, Delivery::Sent);
        let requests = mock::take_http_requests();
        assert_eq!(requests.len(), 1);
        assert_eq!(
            body_of(&requests[0])["text"],
            "*【Shop】ログインをロックしました（root）*\n日時: 2026-10-23T05:00:00Z\nIP アドレス: 203.0.113.7"
        );

        // 顧客向けは既定では送らない
        let customer = Recipient::Person {
            email: "hanako@example.com".to_string(),
            name: None,
        };
        assert_eq!(
            plugin
                .send_notification(notification("order.shipped", customer.clone()))
                .unwrap(),
            Delivery::Skipped
        );
        mock::set_config("channel_recipients", "all");
        assert_eq!(
            plugin
                .send_notification(notification("order.shipped", customer))
                .unwrap(),
            Delivery::Sent
        );

        // 種類で絞る
        mock::set_config("channel_kinds", "audit., order.placed");
        assert_eq!(
            plugin
                .send_notification(notification("order.shipped", Recipient::Staff))
                .unwrap(),
            Delivery::Skipped
        );
        assert_eq!(
            plugin
                .send_notification(notification("order.placed", Recipient::Staff))
                .unwrap(),
            Delivery::Sent
        );

        // json 形式は通知をそのまま送る
        mock::take_http_requests();
        mock::set_config("format", "json");
        plugin
            .send_notification(notification("audit.session.create", Recipient::Staff))
            .unwrap();
        let requests = mock::take_http_requests();
        let body = body_of(&requests[0]);
        assert_eq!(body["kind"], "audit.session.create");
        assert_eq!(body["recipient"]["type"], "staff");
        assert_eq!(body["data"]["audit"]["action"], "session.create");
    }

    #[test]
    fn test_a_missing_url_is_not_retried() {
        mock::reset();
        let mut plugin = NotifierPlugin;
        let error = plugin
            .send_notification(notification("audit.session.create", Recipient::Staff))
            .unwrap_err();
        assert!(
            error.is_permanent(),
            "a missing webhook_url will not fix itself"
        );
        assert!(plugin.on_order_status_changed(change("paid")).is_err());
    }

    #[test]
    fn test_notify_on_none_disables_the_order_hook() {
        mock::reset();
        mock::set_config("webhook_url", SLACK);
        mock::set_config("notify_on", "none");
        NotifierPlugin
            .on_order_status_changed(change("pending_payment"))
            .unwrap();
        assert!(mock::take_http_requests().is_empty());
    }
}
