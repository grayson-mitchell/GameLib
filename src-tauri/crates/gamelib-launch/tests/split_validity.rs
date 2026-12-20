//! Pins which launch arguments `split` refuses to the frontend check that flags them while they are
//! typed (`src/frontend/helpers/launchOptionsQuoting.ts`). Both suites read
//! `src/common/__fixtures__/launchOptionsQuotingCases.json`; `split` is the source of truth.

use std::collections::BTreeSet;

use gamelib_launch::builders::wrappers::{split, ShlexError};
use serde_json::Value;

const CASES: &str =
    include_str!("../../../../src/common/__fixtures__/launchOptionsQuotingCases.json");

#[test]
fn split_refuses_exactly_what_the_shared_cases_say() {
    let fixture: Value = serde_json::from_str(CASES).expect("the fixture is JSON");
    let cases = fixture["cases"].as_array().expect("`cases` is an array");
    let mut verdicts = BTreeSet::new();

    for case in cases {
        let name = case["name"].as_str().expect("`name` is a string");
        let input = case["input"].as_str().expect("`input` is a string");
        let verdict = match split(input) {
            Ok(_) => None,
            Err(ShlexError::QuotedEof) => Some("unterminatedQuote"),
            Err(ShlexError::EscapeEof) => Some("loneBackslash"),
        };

        assert_eq!(verdict, case["problem"].as_str(), "case: {name}");
        verdicts.insert(verdict);
    }

    assert_eq!(
        verdicts,
        BTreeSet::from([None, Some("loneBackslash"), Some("unterminatedQuote")]),
        "the fixture needs at least one case of each verdict"
    );
}
