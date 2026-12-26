use anyhow::{Result, ensure};
use serde_json::{Value, json};

pub fn enabled() -> bool {
    std::env::var_os("DARK_TEXT").is_some()
}

#[derive(Default)]
pub struct Budget {
    used: u64,
    largest: u64,
}

impl Budget {
    pub fn record(&mut self, usage: &Value) {
        if let Some(count) = usage["promptTokenCount"].as_u64() {
            self.used = self.used.saturating_add(count);
            self.largest = self.largest.max(count);
        }
    }
    pub fn check_next(&self) -> Result<()> {
        let reserve = self.largest.saturating_add(4096);
        ensure!(
            self.used.saturating_add(reserve) <= 65000,
            "Trial input budget reached after {} prompt tokens, next reserve {}",
            self.used,
            reserve
        );
        Ok(())
    }
}

pub fn instruction() -> Result<String> {
    let text = std::env::var("DARK_TEXT")?;
    ensure!(valid(&text), "Use one lowercase plain prompt");
    Ok(text)
}

pub async fn finish_usage(reader: &mut crate::transport::Reader) -> Result<()> {
    let until = tokio::time::Instant::now() + std::time::Duration::from_millis(500);
    while let Ok(Ok((_, msg))) = tokio::time::timeout_at(until, reader.read()).await {
        if let Some(usage) = msg.get("usageMetadata") {
            return crate::config::trace("usage", usage);
        }
    }
    crate::config::trace("usageMissing", &json!({"after":"display"}))
}

pub fn message(text: &str, image: &[u8], ticket: u64) -> Value {
    crate::screen_turn(image, json!({"view":ticket,"request":text}))
}

fn valid(text: &str) -> bool {
    text.trim() == text
        && !text.is_empty()
        && text.len() <= 300
        && text
            .chars()
            .all(|c| c.is_lowercase() || c == ' ' || c.is_ascii_digit())
}

#[cfg(test)]
#[test]
fn single_plain_turn() {
    let mut budget = Budget::default();
    for n in [7357, 8077, 9041, 11000, 12000] {
        budget.record(&json!({"promptTokenCount":n}));
    }
    assert!(budget.check_next().is_ok());
    budget.record(&json!({"promptTokenCount":12395}));
    assert!(budget.check_next().is_err());
    assert!(valid("what is on this page"));
    for invalid in ["", "OK", "one\ntwo", "next?", "   "] {
        assert!(!valid(invalid));
    }
}
