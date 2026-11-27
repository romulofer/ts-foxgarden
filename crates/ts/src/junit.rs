//! Reading the JUnit-XML report Vitest, Node's test runner, Bun and Playwright write.
//!
//! One `<testcase classname="" name="">` per test, with a nested `<failure>`
//! (a failed assertion), `<error>` (an exception outside the assertions) or
//! `<skipped>` marking anything that is not a plain pass. The runners nest
//! `<testsuite>`s for their groups, which does not matter here: a case is
//! named by what it carries. A failure's message is its attribute; its text is
//! the stack.

use fg_extension::{TestCase, TestOutcome};
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

/// Parses one report. Pure.
pub(crate) fn parse(xml: &str) -> Result<Vec<TestCase>, String> {
    let mut reader = Reader::from_str(xml);
    let mut cases = Vec::new();
    let mut pending: Option<TestCase> = None;
    let mut reading_detail = false;
    let mut trace = String::new();
    loop {
        match reader.read_event().map_err(|e| e.to_string())? {
            Event::Eof => break,
            Event::Empty(e) if e.local_name().as_ref() == b"testcase" => cases.push(open_case(&e)),
            Event::Start(e) if e.local_name().as_ref() == b"testcase" => pending = Some(open_case(&e)),
            Event::Start(e) if pending.is_some() => reading_detail = mark(pending.as_mut(), &e),
            Event::Empty(e) if pending.is_some() => {
                mark(pending.as_mut(), &e);
            }
            Event::Text(text) if reading_detail => trace.push_str(&text.decode().map_err(|e| e.to_string())?),
            Event::CData(text) if reading_detail => trace.push_str(&text.decode().map_err(|e| e.to_string())?),
            // `&lt;`, `&gt;`, `&amp;`, `&#10;` arrive as events of their own, between the pieces of text.
            Event::GeneralRef(reference) if reading_detail => match reference.resolve_char_ref().map_err(|e| e.to_string())? {
                Some(ch) => trace.push(ch),
                None => match reference.decode().map_err(|e| e.to_string())?.as_ref() {
                    "lt" => trace.push('<'),
                    "gt" => trace.push('>'),
                    "amp" => trace.push('&'),
                    "quot" => trace.push('"'),
                    "apos" => trace.push('\''),
                    _ => {}
                },
            },
            Event::End(e) if matches!(e.local_name().as_ref(), b"failure" | b"error") => {
                reading_detail = false;
                if let Some(detail) = pending.as_mut().and_then(|case| case.detail.as_mut()) {
                    if !detail.is_empty() && !trace.is_empty() {
                        detail.push('\n');
                    }
                    detail.push_str(&trace);
                }
                trace.clear();
            }
            Event::End(e) if e.local_name().as_ref() == b"testcase" => cases.extend(pending.take()),
            _ => {}
        }
    }
    Ok(cases)
}

/// Records the outcome `element` (`<failure>`, `<error>`, `<skipped>`) gives
/// the pending case, if it is one. Whether the element's text is the detail.
fn mark(case: Option<&mut TestCase>, element: &BytesStart) -> bool {
    let outcome = match element.local_name().as_ref() {
        b"failure" => TestOutcome::Failed,
        b"error" => TestOutcome::Errored,
        b"skipped" => TestOutcome::Skipped,
        _ => return false,
    };
    let Some(case) = case else { return false };
    case.outcome = outcome;
    let reports = outcome != TestOutcome::Skipped;
    case.detail = reports.then(|| attribute(element, b"message").unwrap_or_default());
    reports
}

fn open_case(element: &BytesStart) -> TestCase {
    TestCase {
        classname: attribute(element, b"classname").unwrap_or_default(),
        name: attribute(element, b"name").unwrap_or_default(),
        outcome: TestOutcome::Passed,
        detail: None,
    }
}

fn attribute(element: &BytesStart, key: &[u8]) -> Option<String> {
    element.attributes().flatten().find(|attr| attr.key.as_ref() == key).and_then(|attr| attr.unescape_value().ok()).map(|value| value.into_owned())
}

#[cfg(test)]
#[path = "junit_test.rs"]
mod junit_test;
