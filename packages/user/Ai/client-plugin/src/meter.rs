// Provider-supplied counters are authoritative only after a completed call.
// Count cached input once. Keep unreported calls distinct from zero usage.
use super::*;
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Counts {
    pub input: u64,
    pub output: u64,
}
impl Counts {
    pub fn read(provider: &str, body: &Value) -> Option<Self> {
        let u = &body["usage"];
        let counts = if provider == "claude" {
            let mut input = u["input_tokens"].as_u64()?;
            for field in ["cache_read_input_tokens", "cache_creation_input_tokens"] {
                if let Some(value) = u.get(field) {
                    if !value.is_null() {
                        input = input.checked_add(value.as_u64()?)?;
                    }
                }
            }
            Self {
                input,
                output: u["output_tokens"].as_u64()?,
            }
        } else {
            let input = u["input_tokens"]
                .as_u64()
                .or_else(|| u["prompt_tokens"].as_u64())?;
            let mut output = u["output_tokens"]
                .as_u64()
                .or_else(|| u["completion_tokens"].as_u64())?;
            // Some chat services include reasoning only in total_tokens.
            // Never add a reasoning breakdown to an already inclusive total.
            if let Some(total) = u["total_tokens"].as_u64() {
                if total < input.checked_add(output)? {
                    return None;
                }
                output = total - input;
            }
            Self { input, output }
        };
        let total = counts.input.checked_add(counts.output)?;
        (1..=u32::MAX as u64).contains(&total).then_some(counts)
    }
}
#[derive(Default, Clone)]
pub(super) struct Meter {
    pub calls: u64,
    pub unreported: u64,
    counts: Counts,
}
impl Meter {
    pub fn add(&mut self, counts: Option<Counts>) {
        self.calls += 1;
        if let Some(c) = counts {
            self.counts.input = self.counts.input.saturating_add(c.input);
            self.counts.output = self.counts.output.saturating_add(c.output);
        } else {
            self.unreported += 1;
        }
    }
    pub fn left(&self, limit: u32) -> Result<Option<u64>> {
        if limit == 0 {
            return Ok(None);
        }
        if self.unreported != 0 {
            return Err(denied("AI stopped because the provider did not report token usage. Review permissions in AI."));
        }
        let remaining = u64::from(limit)
            .saturating_sub(self.counts.input)
            .saturating_sub(self.counts.output);
        if remaining == 0 {
            return Err(denied(
                "This token budget is spent. Review permissions in AI.",
            ));
        }
        Ok(Some(remaining))
    }
    pub fn fields(&self) -> Value {
        json!({"calls":self.calls, "unreported":self.unreported, "inputTokens":self.counts.input, "outputTokens":self.counts.output})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn counts_include_cached_and_reasoning_tokens_once() {
        for (name, usage) in [
            (
                "claude",
                json!({"input_tokens":10,"output_tokens":8,"cache_read_input_tokens":6,"cache_creation_input_tokens":2}),
            ),
            (
                "openai",
                json!({"input_tokens":18,"output_tokens":8,"input_tokens_details":{"cached_tokens":9},"output_tokens_details":{"reasoning_tokens":4},"total_tokens":26}),
            ),
            (
                "gemini",
                json!({"prompt_tokens":18,"completion_tokens":8,"total_tokens":26}),
            ),
            (
                "grok",
                json!({"prompt_tokens":18,"completion_tokens":4,"total_tokens":26,"completion_tokens_details":{"reasoning_tokens":4}}),
            ),
            ("local", json!({"prompt_tokens":18,"completion_tokens":8})),
        ] {
            assert_eq!(
                Counts::read(name, &json!({"usage":usage})),
                Some(Counts {
                    input: 18,
                    output: 8
                })
            );
        }
        for usage in [
            json!(null),
            json!({"total_tokens":32}),
            json!({"prompt_tokens":18,"completion_tokens":8,"total_tokens":5}),
            json!({"prompt_tokens":-1,"completion_tokens":0}),
        ] {
            assert_eq!(Counts::read("local", &json!({"usage":usage})), None);
        }
    }
}
