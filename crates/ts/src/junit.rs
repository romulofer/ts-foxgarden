//! Reading the JUnit-XML report Vitest, Node's test runner, Bun and Playwright write.
//!
//! One `<testcase classname="" name="">` per test, with a nested `<failure>`
//! (a failed assertion), `<error>` (an exception outside the assertions) or
//! `<skipped>` marking anything that is not a plain pass. The runners nest
//! `<testsuite>`s for their groups, but only Node and Bun leave a case's groups
//! to them alone (see [`Suites`]): Vitest and Playwright write them into its
//! name. A failure's message is its attribute; its text is the stack.

use fg_extension::{TestCase, TestOutcome};
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use crate::jest_report::GROUP_SEPARATOR;

/// Parses one report. Pure.
pub(crate) fn parse(xml: &str) -> Result<Vec<TestCase>, String> {
    let mut reader = Reader::from_str(xml);
    let mut cases = Vec::new();
    let mut pending: Option<TestCase> = None;
    let mut reading_detail = false;
    let mut trace = String::new();
    let mut suites = Suites::default();
    loop {
        match reader.read_event().map_err(|e| e.to_string())? {
            Event::Eof => break,
            Event::Empty(e) if e.local_name().as_ref() == b"testcase" => cases.push(suites.name(open_case(&e))),
            Event::Start(e) if e.local_name().as_ref() == b"testcase" => pending = Some(suites.name(open_case(&e))),
            Event::Start(e) if e.local_name().as_ref() == b"testsuites" => suites.writer = Writer::of(&e),
            Event::Start(e) if e.local_name().as_ref() == b"testsuite" => suites.open.push(attribute(&e, b"name").unwrap_or_default()),
            Event::End(e) if e.local_name().as_ref() == b"testsuite" => {
                suites.open.pop();
            }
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

/// Which runner wrote a report, as far as reading it goes.
#[derive(Default, PartialEq)]
enum Writer {
    /// Node: every suite is a group, and a case's `classname` is the innermost
    /// one (always `test` before Node 24, and outside of any group).
    Node,
    /// Bun: the outermost suite is the file, and a case's `classname` lists the
    /// groups from the innermost out.
    Bun,
    #[default]
    Other,
}

impl Writer {
    /// By what it calls the whole report; Node alone gives that no name.
    fn of(testsuites: &BytesStart) -> Self {
        match attribute(testsuites, b"name").as_deref() {
            None => Writer::Node,
            Some("bun test") => Writer::Bun,
            Some(_) => Writer::Other,
        }
    }
}

/// The suites around the case being read, outermost first.
#[derive(Default)]
struct Suites {
    writer: Writer,
    open: Vec<String>,
}

impl Suites {
    /// `case` with the names of its groups, the outermost first, as its
    /// `classname`, where the report tells them by its suites alone.
    fn name(&self, mut case: TestCase) -> TestCase {
        let groups = match self.writer {
            Writer::Node => &self.open[..],
            Writer::Bun => self.open.get(1..).unwrap_or_default(),
            Writer::Other => return case,
        };
        case.classname = groups.join(GROUP_SEPARATOR);
        case
    }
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
