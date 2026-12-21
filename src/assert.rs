//! Response body assertions (`--assert`, and `assert` on flow steps):
//! check that a response body contains a substring, matches a regular
//! expression, or satisfies a JSONPath check. A failed assertion marks the
//! request as failed so it shows up in the dashboard, error clustering,
//! `--fail-if`, and JSON report.

use crate::flow::{json_path, Key};

#[derive(Debug, Clone)]
pub enum Assertion {
    /// Body contains this literal UTF-8 substring
    Contains { raw: String, needle: String },
    /// Body matches this regular expression
    Regex {
        raw: String,
        regex: regex_lite::Regex,
    },
    /// JSONPath check: existence (`json:$.a.b`) or equality (`json:$.a == b` / `!= b`)
    Json {
        raw: String,
        keys: Vec<Key>,
        op: JsonOp,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JsonOp {
    Exists,
    Eq(String),
    Ne(String),
}

impl Assertion {
    /// Parse an assertion spec:
    /// - `contains:TEXT` (or bare `TEXT` without a recognized prefix)
    /// - `regex:PATTERN`
    /// - `json:$.path` | `json:$.path == VALUE` | `json:$.path != VALUE`
    pub fn parse(spec: &str) -> Result<Self, String> {
        let trimmed = spec.trim();
        if trimmed.is_empty() {
            return Err("assertion cannot be empty".to_string());
        }
        if let Some(rest) = trimmed.strip_prefix("contains:") {
            if rest.is_empty() {
                return Err(format!("{spec:?}: expected text after contains:"));
            }
            return Ok(Self::Contains {
                raw: trimmed.to_string(),
                needle: rest.to_string(),
            });
        }
        if let Some(rest) = trimmed.strip_prefix("regex:") {
            let pattern = rest.trim();
            if pattern.is_empty() {
                return Err(format!(
                    "{spec:?}: expected a regular expression after regex:"
                ));
            }
            let regex =
                regex_lite::Regex::new(pattern).map_err(|e| format!("regex {pattern:?}: {e}"))?;
            return Ok(Self::Regex {
                raw: trimmed.to_string(),
                regex,
            });
        }
        if let Some(rest) = trimmed.strip_prefix("json:") {
            let expr = rest.trim();
            let (path_str, op) = if let Some((lhs, rhs)) = expr.split_once("==") {
                (lhs.trim(), JsonOp::Eq(unquote(rhs.trim())))
            } else if let Some((lhs, rhs)) = expr.split_once("!=") {
                (lhs.trim(), JsonOp::Ne(unquote(rhs.trim())))
            } else {
                (expr, JsonOp::Exists)
            };
            if path_str.is_empty() {
                return Err(format!("{spec:?}: expected a JSON path after json:"));
            }
            let keys = json_path(path_str)?;
            return Ok(Self::Json {
                raw: trimmed.to_string(),
                keys,
                op,
            });
        }
        Ok(Self::Contains {
            raw: trimmed.to_string(),
            needle: trimmed.to_string(),
        })
    }

    /// Check this assertion against a response body; `Err` explains why it failed
    pub fn check(&self, body: &[u8]) -> Result<(), String> {
        match self {
            Self::Contains { raw, needle } => {
                let text = String::from_utf8_lossy(body);
                if text.contains(needle.as_str()) {
                    Ok(())
                } else {
                    Err(format!("assertion failed: {raw}"))
                }
            }
            Self::Regex { raw, regex } => {
                let text = String::from_utf8_lossy(body);
                if regex.is_match(&text) {
                    Ok(())
                } else {
                    Err(format!("assertion failed: {raw}"))
                }
            }
            Self::Json { raw, keys, op } => {
                let mut value: serde_json::Value = serde_json::from_slice(body)
                    .map_err(|_| format!("assertion failed: {raw} (response is not JSON)"))?;
                for key in keys {
                    value = match key {
                        Key::Field(name) => match value.get_mut(name) {
                            Some(v) => v.take(),
                            None => return Err(format!("assertion failed: {raw} (missing key)")),
                        },
                        Key::Index(i) => match value.get_mut(*i) {
                            Some(v) => v.take(),
                            None => {
                                return Err(format!(
                                    "assertion failed: {raw} (index out of bounds)"
                                ))
                            }
                        },
                    };
                }
                let actual = match &value {
                    serde_json::Value::String(s) => s.clone(),
                    serde_json::Value::Null => "null".to_string(),
                    other => other.to_string(),
                };
                match op {
                    JsonOp::Exists => {
                        if value.is_null() {
                            Err(format!("assertion failed: {raw} (value is null)"))
                        } else {
                            Ok(())
                        }
                    }
                    JsonOp::Eq(expected) => {
                        if &actual == expected {
                            Ok(())
                        } else {
                            Err(format!("assertion failed: {raw} (got {actual:?})"))
                        }
                    }
                    JsonOp::Ne(unexpected) => {
                        if &actual != unexpected {
                            Ok(())
                        } else {
                            Err(format!("assertion failed: {raw} (got {actual:?})"))
                        }
                    }
                }
            }
        }
    }
}

fn unquote(s: &str) -> String {
    if (s.starts_with('"') && s.ends_with('"') && s.len() >= 2)
        || (s.starts_with('\'') && s.ends_with('\'') && s.len() >= 2)
    {
        s[1..s.len() - 1].to_string()
    } else {
        s.to_string()
    }
}

/// Check every assertion in order; returns the first failure message
pub fn check_all(assertions: &[Assertion], body: &[u8]) -> Result<(), String> {
    for assertion in assertions {
        assertion.check(body)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_checks_contains() {
        let a = Assertion::parse("contains:healthy").unwrap();
        assert!(a.check(b"service is healthy").is_ok());
        assert!(a.check(b"service is down").is_err());

        let bare = Assertion::parse("ok").unwrap();
        assert!(bare.check(b"status: ok").is_ok());
        assert!(bare.check(b"status: fail").is_err());
    }

    #[test]
    fn parses_and_checks_regex() {
        let a = Assertion::parse(r#"regex:"id"\s*:\s*\d+"#).unwrap();
        assert!(a.check(br#"{"id": 42}"#).is_ok());
        assert!(a.check(br#"{"id": "abc"}"#).is_err());
    }

    #[test]
    fn parses_and_checks_json_exists_eq_ne() {
        let body = br#"{"status":"ok","count":3,"items":[{"id":9}],"err":null}"#;

        let exists = Assertion::parse("json:$.items[0].id").unwrap();
        assert!(exists.check(body).is_ok());

        let null_exists = Assertion::parse("json:$.err").unwrap();
        assert!(null_exists.check(body).is_err());

        let eq_str = Assertion::parse("json:$.status == ok").unwrap();
        assert!(eq_str.check(body).is_ok());

        let eq_quoted = Assertion::parse(r#"json:$.status == "ok""#).unwrap();
        assert!(eq_quoted.check(body).is_ok());

        let eq_num = Assertion::parse("json:$.count == 3").unwrap();
        assert!(eq_num.check(body).is_ok());

        let ne = Assertion::parse("json:$.status != error").unwrap();
        assert!(ne.check(body).is_ok());

        let fail_eq = Assertion::parse("json:$.status == error").unwrap();
        let msg = fail_eq.check(body).unwrap_err();
        assert!(msg.contains("got \"ok\""), "{msg}");
    }

    #[test]
    fn rejects_invalid_specs() {
        assert!(Assertion::parse("").is_err());
        assert!(Assertion::parse("contains:").is_err());
        assert!(Assertion::parse("regex:[").is_err());
        assert!(Assertion::parse("json:").is_err());
    }
}
