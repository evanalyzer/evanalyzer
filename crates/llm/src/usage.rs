//! # evanalyzer_llm::usage
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-16
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.
//!
//! What the requests of a Build or an Ask took: tokens sent (of these from
//! the provider's cache), tokens received and the time, per request and
//! together - as the AI assistant and the command line show it
//! ("2 requests · 38.2k in (31.0k from cache) · 4.1k out · 12.4 s").

use std::time::Duration;

/// The tokens of one request as the provider tells them; `None`: it
/// didn't say.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Tokens {
    /// All the model read: the prompt.
    pub sent: Option<u32>,
    /// Of `sent`, read from the provider's cache.
    pub cached: Option<u32>,
    /// What the model wrote, thinking included.
    pub received: Option<u32>,
}

/// One request: what it was for, its tokens and how long it took.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    /// "Choose commands", "Build", "Correction", "Ask".
    pub label: &'static str,
    pub tokens: Tokens,
    pub duration: Duration,
}

/// The requests of one Build or Ask, in order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Requests(pub Vec<Request>);

impl Requests {
    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The sum of what the requests told; `None` if none did.
    fn sum(&self, field: impl Fn(&Tokens) -> Option<u32>) -> Option<u64> {
        let known: Vec<u64> = self
            .0
            .iter()
            .filter_map(|r| field(&r.tokens))
            .map(u64::from)
            .collect();
        (!known.is_empty()).then(|| known.iter().sum())
    }

    pub fn sent(&self) -> Option<u64> {
        self.sum(|t| t.sent)
    }

    pub fn cached(&self) -> Option<u64> {
        self.sum(|t| t.cached)
    }

    pub fn received(&self) -> Option<u64> {
        self.sum(|t| t.received)
    }

    pub fn duration(&self) -> Duration {
        self.0.iter().map(|r| r.duration).sum()
    }

    /// "2 requests · 38.2k in (31.0k from cache) · 4.1k out · 12.4 s";
    /// tokens a provider didn't tell are left out.
    pub fn summary(&self) -> String {
        let count = match self.len() {
            1 => "1 request".to_string(),
            n => format!("{n} requests"),
        };
        let mut parts = vec![count];
        parts.extend(tokens_part(self.sent(), self.cached(), self.received()));
        parts.push(duration(self.duration()));
        parts.join(" · ")
    }

    /// For a folded turn: "38.2k in · 4.1k out" ("" if no tokens told).
    pub fn short(&self) -> String {
        tokens_part(self.sent(), None, self.received()).join(" · ")
    }

    /// One line per request: "Choose commands: 15.6k in · 0.2k out · 3.1 s".
    pub fn details(&self) -> String {
        self.0
            .iter()
            .map(|r| {
                let t = r.tokens;
                let mut parts = tokens_part(
                    t.sent.map(u64::from),
                    t.cached.map(u64::from),
                    t.received.map(u64::from),
                );
                parts.push(duration(r.duration));
                format!("{}: {}", r.label, parts.join(" · "))
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// "38.2k in (31.0k from cache)", "4.1k out" - each only if told.
fn tokens_part(sent: Option<u64>, cached: Option<u64>, received: Option<u64>) -> Vec<String> {
    let mut parts = Vec::new();
    if let Some(sent) = sent {
        parts.push(match cached.filter(|&c| c > 0) {
            Some(cached) => format!("{} in ({} from cache)", amount(sent), amount(cached)),
            None => format!("{} in", amount(sent)),
        });
    }
    if let Some(received) = received {
        parts.push(format!("{} out", amount(received)));
    }
    parts
}

/// "850", "15.1k".
fn amount(tokens: u64) -> String {
    if tokens < 1000 {
        tokens.to_string()
    } else {
        format!("{:.1}k", tokens as f64 / 1000.0)
    }
}

/// "0.8 s", "12.4 s", "2:05 min".
fn duration(d: Duration) -> String {
    let secs = d.as_secs_f64();
    if secs < 60.0 {
        format!("{secs:.1} s")
    } else {
        let whole = d.as_secs();
        format!("{}:{:02} min", whole / 60, whole % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(label: &'static str, tokens: Tokens, ms: u64) -> Request {
        Request {
            label,
            tokens,
            duration: Duration::from_millis(ms),
        }
    }

    #[test]
    fn summary_adds_the_requests_up() {
        let requests = Requests(vec![
            request(
                "Choose commands",
                Tokens {
                    sent: Some(15_600),
                    cached: Some(0),
                    received: Some(200),
                },
                3_100,
            ),
            request(
                "Build",
                Tokens {
                    sent: Some(22_600),
                    cached: Some(18_000),
                    received: Some(3_900),
                },
                9_300,
            ),
        ]);
        assert_eq!(
            requests.summary(),
            "2 requests · 38.2k in (18.0k from cache) · 4.1k out · 12.4 s"
        );
        assert_eq!(requests.short(), "38.2k in · 4.1k out");
        assert_eq!(
            requests.details(),
            "Choose commands: 15.6k in · 200 out · 3.1 s\nBuild: 22.6k in (18.0k from cache) · 3.9k out · 9.3 s"
        );
    }

    /// A server that tells no tokens: the count and the time still show.
    #[test]
    fn untold_tokens_are_left_out() {
        let requests = Requests(vec![request("Ask", Tokens::default(), 125_000)]);
        assert_eq!(requests.summary(), "1 request · 2:05 min");
        assert_eq!(requests.short(), "");
        assert_eq!(requests.details(), "Ask: 2:05 min");
    }
}
