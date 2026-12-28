//! Typed, tolerant parsers for `saber run --json`, `saber check --json`, and
//! `saber test --json` reports.
//!
//! These summaries are pure data: the host/app decides what to display and how
//! to resolve node/pin targets against a canvas graph. Legacy report shapes
//! (missing structured fields) parse into the same models with the structured
//! fields left as `None`.

use crate::canvas::CanvasBlame;
use serde_json::{Map, Value};

fn map_string<'a>(map: &'a Map<String, Value>, keys: &[&str]) -> Option<&'a str> {
    keys.iter().find_map(|key| {
        map.get(*key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
    })
}

fn first_string<'a>(sources: &[&'a Map<String, Value>], keys: &[&str]) -> Option<&'a str> {
    sources.iter().find_map(|source| map_string(source, keys))
}

fn first_non_null<'a>(sources: &[&'a Map<String, Value>], keys: &[&str]) -> Option<&'a Value> {
    sources.iter().find_map(|source| {
        keys.iter()
            .find_map(|key| source.get(*key))
            .filter(|value| !value.is_null())
    })
}

fn first_blame(sources: &[&Map<String, Value>]) -> Option<CanvasBlame> {
    sources.iter().find_map(|source| {
        source
            .get("blame")
            .filter(|value| !value.is_null())
            .and_then(CanvasBlame::from_value)
    })
}

/// Build the lookup chain `[object, structured, error]` for tolerant parsing.
fn nested_sources(obj: &Map<String, Value>) -> Vec<&Map<String, Value>> {
    let mut sources: Vec<&Map<String, Value>> = vec![obj];
    for key in ["structured", "error"] {
        if let Some(nested) = obj.get(key).and_then(Value::as_object) {
            sources.push(nested);
            if let Some(structured) = nested.get("structured").and_then(Value::as_object) {
                sources.push(structured);
            }
        }
    }
    sources
}

/// Structured error attribution shared by report diagnostics, run failures,
/// and node-test results.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReportErrorFields {
    pub category: Option<String>,
    pub code: Option<String>,
    pub error_type: Option<String>,
    pub message: Option<String>,
    pub blame: Option<CanvasBlame>,
    pub details: Option<Value>,
    pub trace: Option<String>,
    pub stack: Option<String>,
}

impl ReportErrorFields {
    fn parse(sources: &[&Map<String, Value>]) -> Self {
        let category = first_string(sources, &["category"]).map(str::to_string);
        let code = first_string(sources, &["code", "errorCode", "error_code"]).map(str::to_string);
        let error_type =
            first_string(sources, &["type", "errorType", "error_type"]).map(str::to_string);
        let message = first_string(sources, &["message", "msg", "description"]).map(str::to_string);
        let blame = first_blame(sources);
        let details = first_non_null(sources, &["details"]).cloned();
        let trace =
            first_string(sources, &["trace", "traceback", "trace_back"]).map(str::to_string);
        let stack = first_string(sources, &["stack", "stackTrace"]).map(str::to_string);
        Self {
            category,
            code,
            error_type,
            message,
            blame,
            details,
            trace,
            stack,
        }
    }

    pub fn is_structured(&self) -> bool {
        self.category.is_some()
            || self.code.is_some()
            || self.blame.is_some()
            || self.details.is_some()
    }

    /// Parse structured error fields from a JSON object, tolerating nested
    /// `structured`/`error` objects. Shared with diagnostic report parsing.
    pub(crate) fn parse_json_fields(value: &Value) -> Option<Self> {
        let obj = value.as_object()?;
        let sources = nested_sources(obj);
        Some(Self::parse(&sources))
    }

    /// Formatted error detail lines (`error:`, `blame:`, `details:`,
    /// `trace:`/`stack:`) shared by test-result output surfaces.
    pub fn detail_lines(&self, details_max_chars: usize) -> Vec<String> {
        error_detail_lines(self, details_max_chars)
    }
}

/// One diagnostic entry in a `saber run --json` / `saber check --json` report.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReportDiagnostic {
    pub code: String,
    pub message: String,
    pub severity: Option<String>,
    pub element_id: Option<String>,
    pub category: Option<String>,
    pub error_type: Option<String>,
    pub blame: Option<CanvasBlame>,
    pub details: Option<Value>,
    pub trace: Option<String>,
    pub stack: Option<String>,
}

fn parse_report_diagnostic(value: &Value) -> Option<ReportDiagnostic> {
    if let Some(text) = value
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
    {
        return Some(ReportDiagnostic {
            message: text.to_string(),
            ..Default::default()
        });
    }
    let obj = value.as_object()?;
    let sources = nested_sources(obj);
    let message = first_string(
        &sources,
        &["message", "msg", "description", "error", "detail"],
    )?;
    let fields = ReportErrorFields::parse(&sources);
    let code = fields
        .code
        .clone()
        .or_else(|| {
            first_string(&sources, &["errorType", "error_type", "type", "kind"]).map(str::to_string)
        })
        .unwrap_or_default();
    let severity = first_string(&sources, &["severity", "level"]).map(str::to_string);
    let element_id = first_string(&sources, &["elementId", "element_id", "wireId", "edgeId"])
        .map(str::to_string);
    Some(ReportDiagnostic {
        code,
        message: message.to_string(),
        severity,
        element_id,
        category: fields.category,
        error_type: fields.error_type,
        blame: fields.blame,
        details: fields.details,
        trace: fields.trace,
        stack: fields.stack,
    })
}

/// Failure block from a `saber run --json` report. Structured fields are
/// optional so legacy reports (only `type`, `nodeName`, `traceback`) parse too.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RunFailure {
    pub phase: Option<String>,
    pub category: Option<String>,
    pub code: Option<String>,
    /// Legacy `type` field (for example a Python exception class name).
    pub error_type: Option<String>,
    pub message: String,
    pub node_id: Option<String>,
    pub node_name: Option<String>,
    /// Runtime traceback (`traceback` field from the CLI report).
    pub traceback: Option<String>,
    pub trace: Option<String>,
    pub stack: Option<String>,
    pub blame: Option<CanvasBlame>,
    pub details: Option<Value>,
}

impl RunFailure {
    /// Whether the report carried structured error data (category/code/blame/
    /// details) beyond the legacy type/message/node fields.
    pub fn is_structured(&self) -> bool {
        self.category.is_some()
            || self.code.is_some()
            || self.blame.is_some()
            || self.details.is_some()
    }

    /// Node label to try first when targeting the canvas: structured blame
    /// node, then legacy `nodeId`/`nodeName`.
    pub fn blamed_node(&self) -> Option<&str> {
        self.blame
            .as_ref()
            .and_then(|blame| blame.node.as_deref())
            .or(self.node_id.as_deref())
            .or(self.node_name.as_deref())
    }

    pub fn blamed_pin(&self) -> Option<&str> {
        self.blame.as_ref().and_then(|blame| blame.pin.as_deref())
    }

    /// Compact one-line label such as `invocation · int.div_zero · node/pin`.
    pub fn summary_line(&self) -> String {
        format_failure_summary(
            self.category.as_deref(),
            self.code.as_deref().or(self.error_type.as_deref()),
            self.blamed_node(),
            self.blamed_pin(),
            &self.message,
        )
    }
}

/// Compact human-readable blame label such as `target add/x` or `operation int.div`.
/// Returns `None` when no blame field is present.
pub fn format_blame(blame: &CanvasBlame) -> Option<String> {
    let clean = |value: Option<&str>| {
        value
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_string)
    };
    let side = clean(blame.side.as_deref());
    let node = clean(blame.node.as_deref());
    let pin = clean(blame.pin.as_deref());
    let mut target = String::new();
    if let Some(node) = node.as_deref() {
        target.push_str(node);
        if let Some(pin) = pin.as_deref() {
            target.push('/');
            target.push_str(pin);
        }
    } else if let Some(pin) = pin.as_deref() {
        target.push_str(pin);
    }
    let mut parts = Vec::new();
    if let Some(side) = side {
        parts.push(side);
    }
    if !target.is_empty() {
        parts.push(target);
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" "))
    }
}

/// Truncate text to at most `max_chars` characters (ellipsis counts as one).
pub fn truncate_summary(text: &str, max_chars: usize) -> String {
    let trimmed = text.trim();
    if max_chars == 0 {
        return String::new();
    }
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    let mut out: String = trimmed.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// Compact JSON summary for metadata/details values, truncated safely on char
/// boundaries. Null, empty objects, and empty arrays return `None`.
pub fn format_value_summary(value: &Value, max_chars: usize) -> Option<String> {
    if value.is_null() {
        return None;
    }
    if matches!(value, Value::Object(map) if map.is_empty())
        || matches!(value, Value::Array(items) if items.is_empty())
    {
        return None;
    }
    let text = serde_json::to_string(value).unwrap_or_else(|_| value.to_string());
    Some(truncate_summary(&text, max_chars))
}

/// Compact details-object summary for diagnostics and test failures.
pub fn format_details_summary(details: &Value, max_chars: usize) -> Option<String> {
    format_value_summary(details, max_chars)
}

pub fn format_failure_summary(
    category: Option<&str>,
    code: Option<&str>,
    node: Option<&str>,
    pin: Option<&str>,
    fallback_message: &str,
) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(category) = category.filter(|text| !text.trim().is_empty()) {
        parts.push(category.trim().to_string());
    }
    if let Some(code) = code.filter(|text| !text.trim().is_empty()) {
        parts.push(code.trim().to_string());
    }
    if let Some(node) = node.filter(|text| !text.trim().is_empty()) {
        let node = node.trim();
        let target = match pin.filter(|text| !text.trim().is_empty()) {
            Some(pin) => format!("{node}/{}", pin.trim()),
            None => node.to_string(),
        };
        parts.push(target);
    }
    if parts.is_empty() {
        fallback_message.trim().to_string()
    } else {
        parts.join(" · ")
    }
}

/// Parse the failure block of a `saber run --json` report. Returns `None` for
/// successful reports (`ok: true` / `error: null`).
pub fn parse_run_error(report: &Value) -> Option<RunFailure> {
    let top = report.as_object()?;
    let error_value = top.get("error").filter(|value| !value.is_null());
    if let Some(error) = error_value {
        if let Some(message) = error
            .as_str()
            .map(str::trim)
            .filter(|text| !text.is_empty())
        {
            let phase = map_string(top, &["phase"]).map(str::to_string);
            return Some(RunFailure {
                phase,
                message: message.to_string(),
                ..Default::default()
            });
        }
        let error_obj = error.as_object()?;
        let raw_sources = vec![error_obj, top];
        let mut sources = nested_sources(error_obj);
        sources.extend(raw_sources.into_iter().skip(1));
        let fields = ReportErrorFields::parse(&sources);
        let message = fields.message.clone().unwrap_or_default();
        let phase = first_string(&sources, &["phase"]).map(str::to_string);
        let node_id = first_string(&sources, &["nodeId", "node_id"]).map(str::to_string);
        let node_name = first_string(&sources, &["nodeName", "node_name"]).map(str::to_string);
        let traceback = first_string(&sources, &["traceback", "trace_back"]).map(str::to_string);
        if message.is_empty()
            && !fields.is_structured()
            && phase.is_none()
            && node_id.is_none()
            && node_name.is_none()
            && traceback.is_none()
        {
            return None;
        }
        return Some(RunFailure {
            phase,
            category: fields.category,
            code: fields.code,
            error_type: fields.error_type,
            message,
            node_id,
            node_name,
            traceback,
            trace: first_string(&sources, &["trace"]).map(str::to_string),
            stack: fields.stack,
            blame: fields.blame,
            details: fields.details,
        });
    }

    // Legacy/top-level shape: no `error` object, but ok is false.
    let ok = top.get("ok").and_then(Value::as_bool).unwrap_or(false);
    if ok {
        return None;
    }
    let sources = nested_sources(top);
    let fields = ReportErrorFields::parse(&sources);
    let has_any = !fields.message.clone().unwrap_or_default().is_empty()
        || fields.is_structured()
        || first_string(
            &sources,
            &[
                "phase",
                "nodeId",
                "node_id",
                "nodeName",
                "node_name",
                "type",
                "traceback",
            ],
        )
        .is_some();
    if !has_any {
        return None;
    }
    Some(RunFailure {
        phase: first_string(&sources, &["phase"]).map(str::to_string),
        category: fields.category,
        code: fields.code,
        error_type: fields.error_type,
        message: fields.message.unwrap_or_default(),
        node_id: first_string(&sources, &["nodeId", "node_id"]).map(str::to_string),
        node_name: first_string(&sources, &["nodeName", "node_name"]).map(str::to_string),
        traceback: first_string(&sources, &["traceback", "trace_back"]).map(str::to_string),
        trace: first_string(&sources, &["trace"]).map(str::to_string),
        stack: fields.stack,
        blame: fields.blame,
        details: fields.details,
    })
}

/// Summary of a `saber run --json` report (success or failure).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RunReportSummary {
    pub ok: bool,
    pub exit_code: Option<i64>,
    pub phase: Option<String>,
    pub message: Option<String>,
    pub outputs: Option<Value>,
    pub stdout: String,
    pub stderr: String,
    pub diagnostics: Vec<ReportDiagnostic>,
    pub records: Vec<Value>,
    pub warnings: Vec<Value>,
    pub failure: Option<RunFailure>,
}

impl RunReportSummary {
    pub fn record_count(&self) -> usize {
        self.records.len()
    }

    pub fn summary_line(&self) -> Option<String> {
        if let Some(failure) = &self.failure {
            return Some(failure.summary_line());
        }
        self.message
            .as_deref()
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_string)
    }
}

/// Parse a `saber run --json` report tolerantly. Missing fields default;
/// legacy reports without category/code/blame/details still produce a
/// `RunFailure` from `type`/`message`/`nodeId`/`nodeName`/`traceback`.
pub fn parse_run_report(report: &Value) -> RunReportSummary {
    let Some(top) = report.as_object() else {
        return RunReportSummary::default();
    };
    let failure = parse_run_error(report);
    let ok = top
        .get("ok")
        .and_then(Value::as_bool)
        .unwrap_or_else(|| failure.is_none());
    let exit_code = top
        .get("exitCode")
        .or_else(|| top.get("exit_code"))
        .and_then(Value::as_i64);
    let outputs = top.get("outputs").filter(|value| !value.is_null()).cloned();
    let stdout = top
        .get("stdout")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let stderr = top
        .get("stderr")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let diagnostics = top
        .get("diagnostics")
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(parse_report_diagnostic).collect())
        .unwrap_or_default();
    let records = top
        .get("records")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let warnings = top
        .get("warnings")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let phase = failure
        .as_ref()
        .and_then(|failure| failure.phase.clone())
        .or_else(|| map_string(top, &["phase"]).map(str::to_string));
    let message = failure
        .as_ref()
        .map(|failure| failure.message.clone())
        .filter(|message| !message.is_empty())
        .or_else(|| map_string(top, &["message"]).map(str::to_string));
    RunReportSummary {
        ok,
        exit_code,
        phase,
        message,
        outputs,
        stdout,
        stderr,
        diagnostics,
        records,
        warnings,
        failure,
    }
}

/// One node's test suite result from `saber test --json` / the internal
/// `__test-worker` report.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NodeTestSuiteResult {
    /// Node name from `node` (or legacy/additive `nodeName`).
    pub node: String,
    pub catalog: Option<String>,
    pub tests_file: Option<String>,
    pub status: String,
    pub duration_ms: f64,
    pub message: Option<String>,
    pub cases: Vec<NodeTestCaseResult>,
    pub stdout: Option<String>,
    pub stderr: Option<String>,
    // Optional structured error fields (additive; absent in current CLI).
    pub category: Option<String>,
    pub code: Option<String>,
    pub error_type: Option<String>,
    pub blame: Option<CanvasBlame>,
    pub details: Option<Value>,
    pub trace: Option<String>,
    pub stack: Option<String>,
}

impl NodeTestSuiteResult {
    pub fn passed(&self) -> bool {
        self.status.eq_ignore_ascii_case("passed")
    }

    pub fn error_detail_lines(&self, details_max_chars: usize) -> Vec<String> {
        error_detail_lines(self, details_max_chars)
    }
}

/// One test case result inside a node test suite.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NodeTestCaseResult {
    pub name: String,
    pub status: String,
    pub duration_ms: f64,
    pub message: Option<String>,
    pub expected: Option<Value>,
    pub actual: Option<Value>,
    pub setup_error: bool,
    // Optional structured error fields (additive; absent in current CLI).
    pub category: Option<String>,
    pub code: Option<String>,
    pub error_type: Option<String>,
    pub blame: Option<CanvasBlame>,
    pub details: Option<Value>,
    pub trace: Option<String>,
    pub stack: Option<String>,
}

impl NodeTestCaseResult {
    pub fn passed(&self) -> bool {
        self.status.eq_ignore_ascii_case("passed")
    }

    pub fn error_detail_lines(&self, details_max_chars: usize) -> Vec<String> {
        error_detail_lines(self, details_max_chars)
    }
}

/// Render expected/actual for a failed test case, or `None` when the case
/// passed or carried no expectation data.
pub fn format_test_case_io(case: &NodeTestCaseResult) -> Option<String> {
    if case.passed() || (case.expected.is_none() && case.actual.is_none()) {
        return None;
    }
    Some(format!(
        "expected: {} · actual: {}",
        brief_json(case.expected.as_ref(), 110),
        brief_json(case.actual.as_ref(), 110)
    ))
}

fn brief_json(value: Option<&Value>, max_chars: usize) -> String {
    match value {
        None => "—".into(),
        Some(value) => {
            let text = serde_json::to_string(value).unwrap_or_else(|_| value.to_string());
            truncate_summary(&text, max_chars)
        }
    }
}

/// Shared field access for the structured error payloads carried by report
/// errors, node test suites, and node test cases.
trait ErrorDetailFields {
    fn category(&self) -> Option<&str>;
    fn code(&self) -> Option<&str>;
    fn error_type(&self) -> Option<&str>;
    fn blame(&self) -> Option<&CanvasBlame>;
    fn details(&self) -> Option<&Value>;
    fn trace(&self) -> Option<&str>;
    fn stack(&self) -> Option<&str>;
}

impl ErrorDetailFields for ReportErrorFields {
    fn category(&self) -> Option<&str> {
        self.category.as_deref()
    }
    fn code(&self) -> Option<&str> {
        self.code.as_deref()
    }
    fn error_type(&self) -> Option<&str> {
        self.error_type.as_deref()
    }
    fn blame(&self) -> Option<&CanvasBlame> {
        self.blame.as_ref()
    }
    fn details(&self) -> Option<&Value> {
        self.details.as_ref()
    }
    fn trace(&self) -> Option<&str> {
        self.trace.as_deref()
    }
    fn stack(&self) -> Option<&str> {
        self.stack.as_deref()
    }
}

impl ErrorDetailFields for NodeTestSuiteResult {
    fn category(&self) -> Option<&str> {
        self.category.as_deref()
    }
    fn code(&self) -> Option<&str> {
        self.code.as_deref()
    }
    fn error_type(&self) -> Option<&str> {
        self.error_type.as_deref()
    }
    fn blame(&self) -> Option<&CanvasBlame> {
        self.blame.as_ref()
    }
    fn details(&self) -> Option<&Value> {
        self.details.as_ref()
    }
    fn trace(&self) -> Option<&str> {
        self.trace.as_deref()
    }
    fn stack(&self) -> Option<&str> {
        self.stack.as_deref()
    }
}

impl ErrorDetailFields for NodeTestCaseResult {
    fn category(&self) -> Option<&str> {
        self.category.as_deref()
    }
    fn code(&self) -> Option<&str> {
        self.code.as_deref()
    }
    fn error_type(&self) -> Option<&str> {
        self.error_type.as_deref()
    }
    fn blame(&self) -> Option<&CanvasBlame> {
        self.blame.as_ref()
    }
    fn details(&self) -> Option<&Value> {
        self.details.as_ref()
    }
    fn trace(&self) -> Option<&str> {
        self.trace.as_deref()
    }
    fn stack(&self) -> Option<&str> {
        self.stack.as_deref()
    }
}

fn error_detail_lines(fields: &impl ErrorDetailFields, details_max_chars: usize) -> Vec<String> {
    let clean = |value: Option<&str>| {
        value
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_string)
    };
    let mut lines = Vec::new();
    let category = clean(fields.category());
    let code = clean(fields.code());
    let error_type = clean(fields.error_type());
    let mut label = String::new();
    if let Some(category) = category.as_deref() {
        label.push_str(category);
    }
    if let Some(code) = code.as_deref() {
        if !label.is_empty() {
            label.push_str(" · ");
        }
        label.push_str(code);
    }
    if let Some(error_type) = error_type
        .as_deref()
        .filter(|value| code.as_deref() != Some(*value))
    {
        if !label.is_empty() {
            label.push_str(" · ");
        }
        label.push_str(error_type);
    }
    if !label.is_empty() {
        lines.push(format!("error: {label}"));
    }
    if let Some(blame) = fields.blame().and_then(format_blame) {
        lines.push(format!("blame: {blame}"));
    }
    if let Some(details) = fields
        .details()
        .and_then(|details| format_details_summary(details, details_max_chars))
    {
        lines.push(format!("details: {details}"));
    }
    if let Some(trace) = clean(fields.trace()) {
        lines.push(format!(
            "trace: {}",
            truncate_summary(&trace.replace('\n', " ⏎ "), 240)
        ));
    } else if let Some(stack) = clean(fields.stack()) {
        lines.push(format!(
            "stack: {}",
            truncate_summary(&stack.replace('\n', " ⏎ "), 240)
        ));
    }
    lines
}

/// Summary of a `saber test --json` report.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TestReportSummary {
    pub ok: bool,
    pub root: Option<String>,
    pub errors: Vec<String>,
    pub nodes: Vec<NodeTestSuiteResult>,
}

impl TestReportSummary {
    pub fn failed_suites(&self) -> impl Iterator<Item = &NodeTestSuiteResult> {
        self.nodes.iter().filter(|suite| !suite.passed())
    }
}

fn value_duration_ms(obj: &Map<String, Value>) -> f64 {
    obj.get("durationMs")
        .or_else(|| obj.get("duration_ms"))
        .and_then(Value::as_f64)
        .unwrap_or(0.0)
}

fn parse_test_case(value: &Value) -> Option<NodeTestCaseResult> {
    let obj = value.as_object()?;
    let sources = nested_sources(obj);
    let fields = ReportErrorFields::parse(&sources);
    let name = first_string(&sources, &["name"])?.to_string();
    let status = first_string(&sources, &["status"])
        .unwrap_or("failed")
        .to_string();
    let message = fields.message.clone();
    let expected = first_non_null(&sources, &["expected"]).cloned();
    let actual = first_non_null(&sources, &["actual"]).cloned();
    let setup_error = obj
        .get("setupError")
        .or_else(|| obj.get("setup_error"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    Some(NodeTestCaseResult {
        name,
        status,
        duration_ms: value_duration_ms(obj),
        message,
        expected,
        actual,
        setup_error,
        category: fields.category,
        code: fields.code,
        error_type: fields.error_type,
        blame: fields.blame,
        details: fields.details,
        trace: fields.trace,
        stack: fields.stack,
    })
}

fn parse_test_suite(value: &Value) -> Option<NodeTestSuiteResult> {
    let obj = value.as_object()?;
    let sources = nested_sources(obj);
    let fields = ReportErrorFields::parse(&sources);
    let node = first_string(&sources, &["node", "nodeName", "node_name"])?.to_string();
    let status = first_string(&sources, &["status"])
        .unwrap_or("failed")
        .to_string();
    let cases = obj
        .get("cases")
        .and_then(Value::as_array)
        .map(|cases| cases.iter().filter_map(parse_test_case).collect())
        .unwrap_or_default();
    Some(NodeTestSuiteResult {
        node,
        catalog: first_string(&sources, &["catalog"]).map(str::to_string),
        tests_file: first_string(&sources, &["testsFile", "tests_file"]).map(str::to_string),
        status,
        duration_ms: value_duration_ms(obj),
        message: fields.message.clone(),
        cases,
        stdout: obj
            .get("stdout")
            .and_then(Value::as_str)
            .map(str::to_string),
        stderr: obj
            .get("stderr")
            .and_then(Value::as_str)
            .map(str::to_string),
        category: fields.category,
        code: fields.code,
        error_type: fields.error_type,
        blame: fields.blame,
        details: fields.details,
        trace: fields.trace,
        stack: fields.stack,
    })
}

fn parse_test_error(value: &Value) -> Option<String> {
    if let Some(text) = value
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
    {
        return Some(text.to_string());
    }
    let obj = value.as_object()?;
    if let Some(message) = map_string(obj, &["message", "msg", "error", "detail"]) {
        return Some(message.to_string());
    }
    Some(value.to_string())
}

/// Parse a `saber test --json` report (or a single suite result) tolerantly.
pub fn parse_test_report(report: &Value) -> TestReportSummary {
    let Some(top) = report.as_object() else {
        return TestReportSummary::default();
    };
    let errors: Vec<String> = top
        .get("errors")
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(parse_test_error).collect())
        .unwrap_or_default();
    let nodes = if let Some(nodes) = top.get("nodes").and_then(Value::as_array) {
        nodes.iter().filter_map(parse_test_suite).collect()
    } else if top.contains_key("status") && (top.contains_key("cases") || top.contains_key("node"))
    {
        parse_test_suite(report).into_iter().collect()
    } else {
        Vec::new()
    };
    let ok = top
        .get("ok")
        .and_then(Value::as_bool)
        .unwrap_or_else(|| errors.is_empty() && nodes.iter().all(NodeTestSuiteResult::passed));
    TestReportSummary {
        ok,
        root: top.get("root").and_then(Value::as_str).map(str::to_string),
        errors,
        nodes,
    }
}

/// Parse a single node test suite result (for example the internal worker
/// `--result-file` JSON).
pub fn parse_node_test_suite(report: &Value) -> Option<NodeTestSuiteResult> {
    parse_test_suite(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn formats_blame_and_compact_value_summaries() {
        let blame = CanvasBlame {
            side: Some("target".into()),
            node: Some("add".into()),
            pin: Some("x".into()),
        };
        assert_eq!(format_blame(&blame).as_deref(), Some("target add/x"));
        let blame_no_side = CanvasBlame {
            side: None,
            node: Some("node-a".into()),
            pin: None,
        };
        assert_eq!(format_blame(&blame_no_side).as_deref(), Some("node-a"));
        let blame_pin_only = CanvasBlame {
            side: Some("worker".into()),
            node: None,
            pin: Some("value".into()),
        };
        assert_eq!(
            format_blame(&blame_pin_only).as_deref(),
            Some("worker value")
        );
        assert_eq!(
            format_blame(&CanvasBlame {
                side: None,
                node: None,
                pin: None
            }),
            None
        );

        assert_eq!(
            format_details_summary(&json!({ "pin": "x", "expected": "int" }), 120).as_deref(),
            Some("{\"pin\":\"x\",\"expected\":\"int\"}")
        );
        assert!(format_details_summary(&json!(null), 120).is_none());
        assert!(format_details_summary(&json!({}), 120).is_none());
        assert!(format_details_summary(&json!([]), 120).is_none());
        let truncated =
            format_details_summary(&json!({ "text": "abcdefghijklmnopqrstuvwxyz" }), 10)
                .expect("summary");
        assert_eq!(truncated.chars().count(), 10);
        assert!(truncated.ends_with('…'));
        // Truncation counts chars, not bytes.
        assert_eq!(truncate_summary("éééééé", 4).chars().count(), 4);
    }

    #[test]
    fn parses_python_exception_run_failure() {
        let report = json!({
            "ok": false,
            "exitCode": 2,
            "phase": "runtime",
            "message": "ValueError: kaput",
            "outputs": null,
            "stdout": "before\n",
            "stderr": "",
            "diagnostics": [],
            "records": [
                { "nodeId": "start", "nodeName": "start", "status": "ok" },
                { "nodeId": "boom", "nodeName": "boom", "status": "failed" }
            ],
            "warnings": [],
            "error": {
                "phase": "runtime",
                "message": "ValueError: kaput",
                "nodeId": "boom",
                "nodeName": "boom",
                "type": "ValueError",
                "traceback": "Traceback ...\nValueError: kaput\n",
                "category": "invocation",
                "code": "node.exception",
                "blame": { "side": "worker", "node": "boom" },
                "details": { "exception": "ValueError" }
            }
        });
        let summary = parse_run_report(&report);
        assert!(!summary.ok);
        assert_eq!(summary.exit_code, Some(2));
        assert_eq!(summary.phase.as_deref(), Some("runtime"));
        assert_eq!(summary.stdout, "before\n");
        assert_eq!(summary.record_count(), 2);
        assert!(summary.outputs.is_none());
        let failure = summary.failure.as_ref().expect("failure");
        assert!(failure.is_structured());
        assert_eq!(failure.category.as_deref(), Some("invocation"));
        assert_eq!(failure.code.as_deref(), Some("node.exception"));
        assert_eq!(failure.error_type.as_deref(), Some("ValueError"));
        assert_eq!(failure.node_id.as_deref(), Some("boom"));
        assert_eq!(failure.node_name.as_deref(), Some("boom"));
        assert!(failure.traceback.as_deref().unwrap().contains("kaput"));
        assert_eq!(
            failure.blame.as_ref().and_then(|b| b.side.as_deref()),
            Some("worker")
        );
        assert_eq!(
            failure.details.as_ref().and_then(|d| d.get("exception")),
            Some(&json!("ValueError"))
        );
        assert_eq!(failure.summary_line(), "invocation · node.exception · boom");
        assert_eq!(
            summary.summary_line().as_deref(),
            Some("invocation · node.exception · boom")
        );
        assert_eq!(parse_run_error(&report).as_ref(), Some(failure));
    }

    #[test]
    fn parses_primitive_operation_blame_run_failure() {
        let report = json!({
            "ok": false,
            "exitCode": 2,
            "phase": "runtime",
            "error": {
                "phase": "runtime",
                "message": "integer division by zero",
                "nodeId": "node-div",
                "nodeName": "divide",
                "type": "ZeroDivisionError",
                "traceback": null,
                "category": "invocation",
                "code": "int.div_zero",
                "blame": { "side": "operation", "node": "int.div" },
                "details": { "intrinsic": "int.div", "pin": "b" }
            }
        });
        let failure = parse_run_error(&report).expect("failure");
        assert_eq!(failure.category.as_deref(), Some("invocation"));
        assert_eq!(failure.code.as_deref(), Some("int.div_zero"));
        assert_eq!(failure.blamed_node(), Some("int.div"));
        assert_eq!(failure.blamed_pin(), None);
        assert_eq!(failure.node_name.as_deref(), Some("divide"));
        assert_eq!(
            failure.details.as_ref().and_then(|d| d.get("intrinsic")),
            Some(&json!("int.div"))
        );
        assert_eq!(
            failure.summary_line(),
            "invocation · int.div_zero · int.div"
        );
    }

    #[test]
    fn parses_boundary_output_mismatch_failure_with_pin() {
        let report = json!({
            "ok": false,
            "exitCode": 2,
            "error": {
                "phase": "runtime",
                "message": "expected int, got string",
                "nodeId": "node-a",
                "nodeName": "alpha",
                "type": "TypeError",
                "category": "boundary",
                "code": "output.type_mismatch",
                "blame": { "side": "source", "node": "node-a", "pin": "out" },
                "details": { "expected": "int", "actual": "string" }
            }
        });
        let summary = parse_run_report(&report);
        let failure = summary.failure.expect("failure");
        assert_eq!(failure.category.as_deref(), Some("boundary"));
        assert_eq!(failure.code.as_deref(), Some("output.type_mismatch"));
        assert_eq!(failure.blamed_node(), Some("node-a"));
        assert_eq!(failure.blamed_pin(), Some("out"));
        assert_eq!(
            failure.summary_line(),
            "boundary · output.type_mismatch · node-a/out"
        );
    }

    #[test]
    fn parses_timeout_and_cancelled_failures() {
        let timeout = json!({
            "ok": false,
            "exitCode": 2,
            "phase": "runtime",
            "error": {
                "phase": "runtime",
                "message": "run exceeded timeout",
                "nodeId": "slow",
                "nodeName": "slow",
                "type": "TimeoutError",
                "category": "timeout",
                "code": "timeout",
                "blame": { "side": "worker", "node": "slow" }
            }
        });
        let failure = parse_run_error(&timeout).expect("timeout");
        assert_eq!(failure.category.as_deref(), Some("timeout"));
        assert_eq!(failure.code.as_deref(), Some("timeout"));
        assert_eq!(failure.error_type.as_deref(), Some("TimeoutError"));
        assert!(failure.is_structured());
        assert_eq!(failure.summary_line(), "timeout · timeout · slow");

        let cancelled = json!({
            "ok": false,
            "exitCode": 2,
            "error": {
                "phase": "runtime",
                "message": "run cancelled",
                "nodeId": "loop",
                "nodeName": "loop",
                "type": "CancelledError",
                "category": "cancelled",
                "code": "cancelled",
                "blame": { "side": "node", "node": "loop" }
            }
        });
        let failure = parse_run_error(&cancelled).expect("cancelled");
        assert_eq!(failure.category.as_deref(), Some("cancelled"));
        assert_eq!(failure.code.as_deref(), Some("cancelled"));
        assert_eq!(failure.summary_line(), "cancelled · cancelled · loop");
    }

    #[test]
    fn parses_legacy_run_failure_without_structured_fields() {
        let report = json!({
            "ok": false,
            "exitCode": 2,
            "phase": "runtime",
            "message": "ValueError: kaput",
            "outputs": null,
            "stdout": "",
            "stderr": "",
            "diagnostics": [],
            "error": {
                "phase": "runtime",
                "message": "ValueError: kaput",
                "nodeId": "boom",
                "nodeName": "boom",
                "type": "ValueError",
                "traceback": "Traceback ...\nValueError: kaput\n"
            },
            "records": []
        });
        let summary = parse_run_report(&report);
        assert!(!summary.ok);
        let failure = summary.failure.expect("failure");
        assert!(!failure.is_structured());
        assert_eq!(failure.category, None);
        assert_eq!(failure.code, None);
        assert_eq!(failure.blame, None);
        assert_eq!(failure.details, None);
        assert_eq!(failure.error_type.as_deref(), Some("ValueError"));
        assert_eq!(failure.node_id.as_deref(), Some("boom"));
        assert!(failure.traceback.is_some());
        assert_eq!(failure.summary_line(), "ValueError · boom");
    }

    #[test]
    fn parses_successful_run_report_and_missing_fields() {
        let report = json!({
            "ok": true,
            "exitCode": 0,
            "outputs": { "result": 41 },
            "stdout": "42\n",
            "stderr": "",
            "diagnostics": [
                { "severity": "warning", "code": "unused-pin", "message": "pin not wired", "elementId": "pin-1" }
            ],
            "error": null,
            "records": [{ "nodeName": "start" }],
            "warnings": []
        });
        let summary = parse_run_report(&report);
        assert!(summary.ok);
        assert_eq!(summary.outputs, Some(json!({ "result": 41 })));
        assert_eq!(summary.record_count(), 1);
        assert!(summary.failure.is_none());
        assert_eq!(summary.summary_line(), None);
        assert_eq!(summary.diagnostics.len(), 1);
        assert_eq!(summary.diagnostics[0].code, "unused-pin");
        assert_eq!(summary.diagnostics[0].element_id.as_deref(), Some("pin-1"));
        assert_eq!(parse_run_error(&report), None);

        // Tolerant of legacy/top-level error and string error values.
        let legacy = json!({
            "ok": false,
            "message": "boom",
            "type": "RuntimeError",
            "nodeName": "n1"
        });
        let summary = parse_run_report(&legacy);
        assert!(!summary.ok);
        let failure = summary.failure.expect("failure");
        assert_eq!(failure.message, "boom");
        assert_eq!(failure.node_name.as_deref(), Some("n1"));
        assert_eq!(failure.summary_line(), "RuntimeError · n1");

        let string_error = json!({ "ok": false, "phase": "input", "error": "bad input" });
        let failure = parse_run_error(&string_error).expect("failure");
        assert_eq!(failure.phase.as_deref(), Some("input"));
        assert_eq!(failure.message, "bad input");
        assert_eq!(parse_run_error(&json!({})), None);
    }

    #[test]
    fn parses_node_test_report_with_cases_and_future_structured_fields() {
        let report = json!({
            "ok": false,
            "root": "/tmp/project",
            "errors": ["no tests found for node 'missing'"],
            "nodes": [
                {
                    "node": "add",
                    "catalog": "/tmp/project/.saber",
                    "testsFile": "/tmp/project/.tests",
                    "status": "failed",
                    "durationMs": 12.5,
                    "message": null,
                    "stdout": "",
                    "stderr": "",
                    "cases": [
                        {
                            "name": "adds ints",
                            "status": "passed",
                            "expected": { "sum": 3 },
                            "actual": { "sum": 3 },
                            "message": null,
                            "durationMs": 0.4
                        },
                        {
                            "name": "rejects string input",
                            "status": "failed",
                            "expected": null,
                            "actual": null,
                            "message": "expected TypeError, got result {\"sum\": 4}",
                            "durationMs": 1.25,
                            "error": "TypeError: expected int, got str",
                            "category": "boundary",
                            "code": "input.type_mismatch",
                            "blame": { "side": "target", "node": "add", "pin": "x" },
                            "details": { "pin": "x", "expected": "int" }
                        }
                    ]
                },
                {
                    "nodeName": "legacyNode",
                    "status": "passed",
                    "durationMs": 2,
                    "cases": []
                }
            ]
        });
        let summary = parse_test_report(&report);
        assert!(!summary.ok);
        assert_eq!(summary.root.as_deref(), Some("/tmp/project"));
        assert_eq!(summary.errors, vec!["no tests found for node 'missing'"]);
        assert_eq!(summary.nodes.len(), 2);
        let first = &summary.nodes[0];
        assert_eq!(first.node, "add");
        assert_eq!(first.catalog.as_deref(), Some("/tmp/project/.saber"));
        assert_eq!(first.tests_file.as_deref(), Some("/tmp/project/.tests"));
        assert_eq!(first.status, "failed");
        assert!(!first.passed());
        assert_eq!(first.duration_ms, 12.5);
        assert_eq!(first.cases.len(), 2);
        assert!(first.cases[0].passed());
        assert_eq!(first.cases[0].expected, Some(json!({ "sum": 3 })));
        let failed_case = &first.cases[1];
        assert!(!failed_case.passed());
        assert_eq!(
            failed_case.message.as_deref(),
            Some("expected TypeError, got result {\"sum\": 4}")
        );
        assert_eq!(failed_case.category.as_deref(), Some("boundary"));
        assert_eq!(failed_case.code.as_deref(), Some("input.type_mismatch"));
        assert_eq!(
            failed_case.blame.as_ref().and_then(|b| b.pin.as_deref()),
            Some("x")
        );
        assert_eq!(
            failed_case.details.as_ref().and_then(|d| d.get("expected")),
            Some(&json!("int"))
        );
        let second = &summary.nodes[1];
        assert_eq!(second.node, "legacyNode");
        assert!(second.passed());
        assert_eq!(summary.failed_suites().count(), 1);
    }

    #[test]
    fn parses_passing_test_report_and_single_suite() {
        let report = json!({
            "ok": true,
            "root": "/tmp/project",
            "errors": [],
            "nodes": [{
                "node": "add",
                "status": "passed",
                "durationMs": 3.0,
                "cases": [{
                    "name": "adds",
                    "status": "passed",
                    "durationMs": 1.0
                }]
            }]
        });
        let summary = parse_test_report(&report);
        assert!(summary.ok);
        assert_eq!(summary.nodes.len(), 1);
        assert!(summary.nodes[0].passed());
        assert!(summary.nodes[0].cases[0].passed());

        let suite_report = json!({
            "node": "add",
            "catalog": ".saber",
            "testsFile": ".tests",
            "status": "failed",
            "durationMs": 1.5,
            "message": "node 'add' is not defined in this catalog",
            "cases": []
        });
        let suite = parse_node_test_suite(&suite_report).expect("suite");
        assert_eq!(suite.node, "add");
        assert_eq!(suite.status, "failed");
        assert_eq!(
            suite.message.as_deref(),
            Some("node 'add' is not defined in this catalog")
        );
        let summary = parse_test_report(&suite_report);
        assert!(!summary.ok);
        assert_eq!(summary.nodes.len(), 1);
    }

    #[test]
    fn formats_structured_error_detail_lines_and_case_io() {
        let fields = ReportErrorFields {
            category: Some("compile".into()),
            code: Some("generic-constraint".into()),
            error_type: Some("TypeError".into()),
            stack: Some("stack line".into()),
            ..Default::default()
        };
        assert_eq!(
            fields.detail_lines(200),
            vec![
                "error: compile · generic-constraint · TypeError".to_string(),
                "stack: stack line".to_string()
            ]
        );

        let failed = NodeTestCaseResult {
            name: "adds".into(),
            status: "failed".into(),
            expected: Some(json!({"sum": 3})),
            actual: Some(json!({"sum": 4})),
            ..Default::default()
        };
        assert_eq!(
            format_test_case_io(&failed).as_deref(),
            Some("expected: {\"sum\":3} · actual: {\"sum\":4}")
        );
        let passed = NodeTestCaseResult {
            status: "passed".into(),
            expected: Some(json!(1)),
            actual: Some(json!(1)),
            ..Default::default()
        };
        assert!(format_test_case_io(&passed).is_none());
    }
}
