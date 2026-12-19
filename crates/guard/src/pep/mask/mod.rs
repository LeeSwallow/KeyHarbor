//! Response masking (03 §3.7): every vault value — and the forms it commonly takes in pages
//! and URLs — is replaced by its `{{secret:item.field}}` placeholder before text reaches an
//! agent; a one-time code the session typed, by `{{otp:item}}` (`guard::codes`). One Aho-Corasick scan per string;
//! every byte any value covers is hidden, also where values overlap (J-308).
//!
//! Values shorter than 4 characters are not masked (they would match almost any text). The
//! automaton keeps its own copy of the patterns, which is not zeroized on drop.

use aho_corasick::{AhoCorasick, MatchKind};
use anyhow::Result;
use keyharbor_core::{PlaintextAccess, Vault};
use serde_json::Value;
use zeroize::Zeroizing;

mod variants;

/// Defined with the vault's vocabulary, where saving a short secret warns about it (J-230).
pub use keyharbor_domain::vault::MIN_MASKED_CHARS;
pub struct Masker {
    automaton: Option<AhoCorasick>,
    /// The placeholder for each pattern, by pattern index.
    replacements: Vec<String>,
    version: Option<i64>,
}

impl std::fmt::Debug for Masker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Masker")
            .field("patterns", &self.replacements.len())
            .field("version", &self.version)
            .finish()
    }
}

pub use variants::variants;

impl Masker {
    /// A masker that changes nothing.
    pub fn empty() -> Self {
        Self {
            automaton: None,
            replacements: Vec::new(),
            version: None,
        }
    }

    /// A masker for `values` and their common forms, each replaced by its placeholder (a
    /// field's `{{secret:…}}`, or a typed code's `{{otp:…}}`). Fails when the automaton cannot
    /// be built; callers then withhold what they would have masked (fail-closed).
    pub fn build<P: std::fmt::Display>(
        values: impl IntoIterator<Item = (P, Zeroizing<String>)>,
    ) -> Result<Self> {
        let mut patterns: Vec<(Zeroizing<String>, String)> = Vec::new();
        for (reference, value) in values {
            let placeholder = reference.to_string();
            for variant in variants(&value) {
                patterns.push((variant, placeholder.clone()));
            }
        }
        if patterns.is_empty() {
            return Ok(Self::empty());
        }
        // The first value to produce a pattern names it (the sort is stable).
        patterns.sort_by(|a, b| a.0.as_str().cmp(b.0.as_str()));
        patterns.dedup_by(|later, first| later.0 == first.0);
        let (keys, replacements): (Vec<_>, Vec<_>) = patterns.into_iter().unzip();
        Ok(Self {
            automaton: Some(automaton(&keys)?),
            replacements,
            version: None,
        })
    }

    pub fn with_version(mut self, version: i64) -> Self {
        self.version = Some(version);
        self
    }

    /// The vault version the values were read at.
    pub fn version(&self) -> Option<i64> {
        self.version
    }

    pub fn redact(&self, text: &str) -> String {
        // Patterns are whole strings, so a match in valid UTF-8 starts and ends on a
        // character boundary and the result is valid UTF-8; the fallback is never taken.
        String::from_utf8(self.redact_bytes(text.as_bytes()))
            .unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())
    }

    /// `bytes` with every stretch that values cover replaced by their placeholders. Values
    /// that overlap are hidden together: no one value's match can leave part of another
    /// showing, whichever starts first or is longer (#251). A value inside another is not
    /// named.
    pub fn redact_bytes(&self, bytes: &[u8]) -> Vec<u8> {
        let Some(ac) = &self.automaton else {
            return bytes.to_vec();
        };
        let mut found: Vec<Found> = ac
            .find_overlapping_iter(bytes)
            .map(|m| Found {
                start: m.start(),
                end: m.end(),
                pattern: m.pattern().as_usize(),
            })
            .collect();
        if found.is_empty() {
            return bytes.to_vec();
        }
        // By start, the longer first: a match that ends no later than one before it lies
        // inside it.
        found.sort_by(|a, b| a.start.cmp(&b.start).then(b.end.cmp(&a.end)));
        let mut out = Vec::with_capacity(bytes.len());
        let mut covered = 0;
        for one in found {
            if one.end <= covered {
                continue;
            }
            if one.start > covered {
                out.extend_from_slice(&bytes[covered..one.start]);
            }
            out.extend_from_slice(self.replacements[one.pattern].as_bytes());
            covered = one.end;
        }
        out.extend_from_slice(&bytes[covered..]);
        out
    }

    /// Masks every string in a JSON value, object keys included.
    pub fn redact_json(&self, value: Value) -> Value {
        if self.automaton.is_none() {
            return value;
        }
        match value {
            Value::String(s) => Value::String(self.redact(&s)),
            Value::Array(items) => {
                Value::Array(items.into_iter().map(|v| self.redact_json(v)).collect())
            }
            Value::Object(map) => Value::Object(
                map.into_iter()
                    .map(|(k, v)| (self.redact(&k), self.redact_json(v)))
                    .collect(),
            ),
            other => other,
        }
    }
}

/// One occurrence of a pattern in a text.
struct Found {
    start: usize,
    end: usize,
    pattern: usize,
}

/// The automaton over `keys`, reporting every occurrence (overlapping ones too; `Standard`
/// is the match kind that can). Fails only past aho-corasick's own limits
/// (state or pattern ids, pattern length); the error never names a pattern.
fn automaton(keys: &[Zeroizing<String>]) -> Result<AhoCorasick> {
    #[cfg(test)]
    if fail::take() {
        anyhow::bail!(AUTOMATON_FAILED);
    }
    AhoCorasick::builder()
        .match_kind(MatchKind::Standard)
        .build(keys.iter().map(|k| k.as_bytes()))
        .map_err(|_| anyhow::anyhow!(AUTOMATON_FAILED))
}

/// Why a masker could not be built. Callers withhold what they would have masked.
const AUTOMATON_FAILED: &str = "the masking automaton could not be built";

/// Test-only: makes the next automaton built on this thread fail, as one past aho-corasick's
/// limits would (those limits are out of reach of a test's memory).
#[cfg(test)]
pub(crate) mod fail {
    use std::cell::Cell;

    thread_local! {
        static NEXT_BUILD: Cell<bool> = const { Cell::new(false) };
    }

    pub(crate) fn next_build() {
        NEXT_BUILD.set(true);
    }

    pub(super) fn take() -> bool {
        NEXT_BUILD.replace(false)
    }
}

/// A masker for every field value in the vault, whatever its status or policy (an item an
/// agent may not use must not leak either), tagged with the vault version it was read at.
/// Fails if any value cannot be decrypted, so callers can withhold responses rather than send
/// them unmasked. The value list never leaves this function; only the automaton does (J-37).
pub fn masker(vault: &Vault) -> Result<Masker> {
    let values = vault.mask_values(&PlaintextAccess::issue())?;
    Ok(Masker::build(values.values)?.with_version(values.version))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{env, field, init, login, pref};
    use keyharbor_domain::vault::ItemKind;
    use serde_json::json;

    fn masker(values: &[(&str, &str, &str)]) -> Masker {
        Masker::build(
            values
                .iter()
                .map(|(i, f, v)| (pref(i, f), Zeroizing::new((*v).to_owned()))),
        )
        .unwrap()
    }

    #[test]
    fn an_automaton_that_cannot_be_built_is_an_error_not_a_panic() {
        fail::next_build();
        let err = Masker::build([(
            pref("github", "password"),
            Zeroizing::new("hunter22".into()),
        )])
        .unwrap_err();
        assert_eq!(err.to_string(), "the masking automaton could not be built");
        assert!(!format!("{err:?}").contains("hunter22"));
    }

    #[test]
    fn values_become_placeholders() {
        let m = masker(&[("github", "password", "hunter22")]);
        assert_eq!(
            m.redact("pw=hunter22; again hunter22."),
            "pw={{secret:github.password}}; again {{secret:github.password}}."
        );
        assert_eq!(m.redact("nothing here"), "nothing here");
        assert_eq!(Masker::empty().redact("hunter22"), "hunter22");
    }

    /// #251: a value an agent stored so that it overlaps a real one (`vault_put` of the
    /// text before a key plus the key's known start) must not uncover the rest of it.
    #[test]
    fn a_planted_value_that_overlaps_a_real_one_uncovers_nothing() {
        let m = masker(&[
            ("api", "value", "sk-KH-SYNTH-9f2a"),
            ("api~draft-1", "value", "key: sk-"),
        ]);
        let shown = m.redact("Your key: sk-KH-SYNTH-9f2a.");
        assert_eq!(
            shown,
            "Your {{secret:api~draft-1.value}}{{secret:api.value}}."
        );
        let bytes = m.redact_bytes(b"Your key: sk-KH-SYNTH-9f2a.");
        assert_eq!(bytes, shown.as_bytes());
        // A value inside another names only the outer one; text between values stays.
        let m = masker(&[("a", "value", "abcd"), ("b", "value", "xabcdx")]);
        assert_eq!(
            m.redact("1 xabcdx 2 abcd 3"),
            "1 {{secret:b.value}} 2 {{secret:a.value}} 3"
        );
        assert_eq!(m.redact("가xabcdx나"), "가{{secret:b.value}}나");
    }

    #[test]
    fn longest_overlapping_value_wins() {
        let m = masker(&[("a", "value", "abcd"), ("b", "value", "abcdefgh")]);
        assert_eq!(m.redact("xabcdefghx"), "x{{secret:b.value}}x");
        assert_eq!(m.redact("xabcdefx"), "x{{secret:a.value}}efx");
        let m = masker(&[("a", "value", "1234-5678"), ("b", "value", "5678-9999")]);
        // Two values that share a stretch are both hidden whole (J-308; before, the tail
        // of the second stayed).
        assert_eq!(
            m.redact("1234-5678-9999"),
            "{{secret:a.value}}{{secret:b.value}}"
        );
    }

    #[test]
    fn encoded_forms_are_masked() {
        let m = masker(&[("api", "value", "p@ss w&rd'<x>")]);
        for form in [
            "p%40ss%20w%26rd'%3Cx%3E",
            "p%40ss%20w%26rd%27%3Cx%3E",
            "p%40ss+w%26rd'%3Cx%3E",
            "p%40ss%20w%26rd'%3cx%3e",
            "p@ss w&amp;rd&#39;&lt;x&gt;",
            "p@ss w&amp;rd&#x27;&lt;x&gt;",
            "p@ss w&rd'<x>",
        ] {
            assert_eq!(
                m.redact(&format!("?k={form}&")),
                "?k={{secret:api.value}}&",
                "{form}"
            );
        }
    }

    #[test]
    fn json_escaped_and_form_encoded_forms_are_masked() {
        // I2: a value with quotes, backslashes or control characters, as JSON text holds it.
        let m = masker(&[("site", "username", "KH\"q\\z\n\u{1}x")]);
        for form in ["KH\\\"q\\\\z\\n\\u0001x", "KH\"q\\z\n\u{1}x"] {
            assert_eq!(
                m.redact(&format!("value=\"{form}\"")),
                "value=\"{{secret:site.username}}\"",
                "{form}"
            );
        }
        let snapshot = format!(
            "[1] textbox value={}",
            serde_json::to_string("KH\"q\\z\n\u{1}x").unwrap()
        );
        assert_eq!(
            m.redact(&snapshot),
            "[1] textbox value=\"{{secret:site.username}}\""
        );
        // I5: what a browser sends for a form field: `*` kept, `~ ! ' ( )` encoded, `+` for space.
        let m = masker(&[("api", "value", "a~b!c'd(e)f*g h")]);
        for form in ["a%7Eb%21c%27d%28e%29f*g+h", "a%7eb%21c%27d%28e%29f*g+h"] {
            assert_eq!(
                m.redact(&format!("?q={form}&")),
                "?q={{secret:api.value}}&",
                "{form}"
            );
        }
    }

    #[test]
    fn short_values_are_not_masked() {
        let m = masker(&[("visa", "exp_month", "12"), ("visa", "cvc", "123")]);
        assert_eq!(m.redact("12/2030 cvc 123"), "12/2030 cvc 123");
        let m = masker(&[("visa", "cvc", "1234"), ("me", "full_name", "김민수")]);
        assert_eq!(m.redact("cvc 1234"), "cvc {{secret:visa.cvc}}");
        assert_eq!(m.redact("김민수"), "김민수", "three characters");
    }

    #[test]
    fn card_numbers_are_masked_in_common_layouts() {
        let m = masker(&[("visa", "number", "4242 4242 4242 4242")]);
        for form in [
            "4242424242424242",
            "4242 4242 4242 4242",
            "4242-4242-4242-4242",
        ] {
            assert_eq!(m.redact(form), "{{secret:visa.number}}", "{form}");
        }
        // The masked display sites show is left alone.
        assert_eq!(m.redact("424242******4242"), "424242******4242");
        assert_eq!(m.redact("•••• 4242"), "•••• 4242");
    }

    #[test]
    fn json_and_bytes_are_masked() {
        let m = masker(&[("github", "password", "hunter22")]);
        let value = json!({"text": "hunter22", "list": ["a hunter22", 3, null], "hunter22": true});
        assert_eq!(
            m.redact_json(value),
            json!({"text": "{{secret:github.password}}", "list": ["a {{secret:github.password}}", 3, null], "{{secret:github.password}}": true})
        );
        assert_eq!(
            m.redact_bytes(b"x hunter22\xff\n"),
            b"x {{secret:github.password}}\xff\n".to_vec()
        );
        assert!(!format!("{m:?}").contains("hunter22"));
    }

    #[test]
    fn vault_masker_covers_every_item_and_tracks_the_version() {
        let e = env();
        let v = init(&e);
        v.add(login("github", "KH-SYNTH-pw-1")).unwrap();
        let mut card = login("visa", "");
        card.kind = ItemKind::Card;
        card.fields = vec![field("number", "4000056655665556"), field("cvc", "123")];
        v.add(card).unwrap();
        let mut draft = login("draft", "KH-SYNTH-draft");
        draft.status = keyharbor_core::ItemStatus::Discarded;
        v.add(draft).unwrap();
        let m = v.masker().unwrap();
        assert_eq!(m.version(), Some(v.version().unwrap()));
        assert_eq!(
            m.redact("KH-SYNTH-pw-1 me@x.com 4000 0566 5566 5556 KH-SYNTH-draft 123"),
            "{{secret:github.password}} {{secret:draft.username}} {{secret:visa.number}} {{secret:draft.password}} 123"
        );
    }
}
