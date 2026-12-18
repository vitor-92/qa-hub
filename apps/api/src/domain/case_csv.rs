//! CSV import and export of test cases, in the layout Zephyr Scale exports.
//!
//! One case starts on a row with a Title (or a Key) and may continue on the
//! rows below it, which fill only the step columns:
//!
//! ```text
//! Key,Folder,Title,…,Step,Test Data,Expected,Links
//! CHK-T1,Payment/Pix,Pay with Pix,…,Open the cart,,Cart is shown,PAY-12
//! ,,,…,Choose Pix,,A QR code is shown,
//! ```
//!
//! - `Folder` is a path from the project root, `/`-separated.
//! - `Labels` are `;`-separated.
//! - `Links` hold one link per line: `[kind:]ref[ | title]`, where a missing
//!   kind is guessed from the reference.
//! - Enum columns accept the API names in any case (`High`, `to automate`).
//!
//! This module only maps text to cases and back. Deciding what an import does
//! to the database is the caller's job.

use super::test_case::{
    Automation, CaseContent, CaseType, Link, LinkKind, Priority, Status, Step, guess_link_kind,
    split_folder_path,
};

/// Columns written by the export, in order.
pub const COLUMNS: [&str; 14] = [
    "Key",
    "Folder",
    "Title",
    "Objective",
    "Precondition",
    "Priority",
    "Status",
    "Type",
    "Automation",
    "Labels",
    "Step",
    "Test Data",
    "Expected",
    "Links",
];

/// Most cases one file may hold.
pub const MAX_CASES: usize = 2_000;
/// Most rows one file may hold, steps included.
pub const MAX_ROWS: usize = 20_000;

const BOM: &str = "\u{feff}";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Column {
    Key,
    Folder,
    Title,
    Objective,
    Precondition,
    Priority,
    Status,
    Type,
    Automation,
    Labels,
    Step,
    TestData,
    Expected,
    Links,
}

impl Column {
    const fn name(self) -> &'static str {
        COLUMNS[self as usize]
    }

    const fn is_step(self) -> bool {
        matches!(self, Self::Step | Self::TestData | Self::Expected)
    }

    fn from_header(header: &str) -> Option<Self> {
        let normalized = header
            .trim()
            .trim_start_matches(BOM)
            .to_ascii_lowercase()
            .replace(['_', '-'], " ");
        Some(match normalized.as_str() {
            "key" | "test case key" => Self::Key,
            "folder" | "folder path" => Self::Folder,
            "title" | "name" => Self::Title,
            "objective" => Self::Objective,
            "precondition" | "preconditions" => Self::Precondition,
            "priority" => Self::Priority,
            "status" => Self::Status,
            "type" => Self::Type,
            "automation" => Self::Automation,
            "labels" => Self::Labels,
            "step" | "action" | "test script (step by step) step" => Self::Step,
            "test data" | "test script (step by step) test data" => Self::TestData,
            "expected" | "expected result" | "test script (step by step) expected result" => {
                Self::Expected
            }
            "links" | "traceability" => Self::Links,
            _ => return None,
        })
    }
}

/// A problem in the file, located the way a spreadsheet shows it: row 1 is
/// the header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowError {
    pub row: usize,
    /// Column name, or `None` for problems with the whole row or file.
    pub column: Option<String>,
    pub message: String,
}

impl RowError {
    fn new(row: usize, column: Option<&str>, message: impl Into<String>) -> Self {
        Self {
            row,
            column: column.map(ToOwned::to_owned),
            message: message.into(),
        }
    }
}

/// One case read from the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedCase {
    /// Row of the case's first line.
    pub row: usize,
    /// The `Key` column, when filled.
    pub key: Option<String>,
    /// Folder names from the root; empty for the root. `None` when the file
    /// has no Folder column.
    pub folder_path: Option<Vec<String>>,
    /// Content as written in the file, already normalized. CSV files carry no
    /// owner or estimate, so those are always `None`.
    pub content: CaseContent,
}

/// What [`parse`] found. When `errors` is not empty the import must not be
/// applied, but `cases` still lists everything that could be read, so a dry
/// run can show both.
#[derive(Debug, Default)]
pub struct ParsedFile {
    pub cases: Vec<ImportedCase>,
    pub errors: Vec<RowError>,
    /// Names of the recognized columns in the header, in [`COLUMNS`] order.
    pub columns: Vec<&'static str>,
}

impl ParsedFile {
    #[must_use]
    pub fn has_column(&self, name: &str) -> bool {
        self.columns.contains(&name)
    }

    /// The content an existing case gets from an imported one: the columns
    /// present in the file replace the case's values, everything else (and
    /// the owner and estimate, which CSV files do not carry) is kept. A case
    /// always has a title, so an empty Title cell keeps the current one.
    #[must_use]
    pub fn merge(&self, current: &CaseContent, imported: &CaseContent) -> CaseContent {
        let has = |name| self.has_column(name);
        let mut merged = current.clone();
        if has("Title") && !imported.title.is_empty() {
            merged.title.clone_from(&imported.title);
        }
        if has("Objective") {
            merged.objective.clone_from(&imported.objective);
        }
        if has("Precondition") {
            merged.preconditions.clone_from(&imported.preconditions);
        }
        if has("Priority") {
            merged.priority = imported.priority;
        }
        if has("Status") {
            merged.status = imported.status;
        }
        if has("Type") {
            merged.case_type = imported.case_type;
        }
        if has("Automation") {
            merged.automation = imported.automation;
        }
        if has("Labels") {
            merged.labels.clone_from(&imported.labels);
        }
        if has("Step") || has("Test Data") || has("Expected") {
            merged.steps.clone_from(&imported.steps);
        }
        if has("Links") {
            merged.links.clone_from(&imported.links);
        }
        merged
    }
}

struct Pending {
    case: ImportedCase,
    /// Row of each step, to point content problems at the right line.
    step_rows: Vec<usize>,
    link_row: usize,
}

/// Reads a CSV file. Accepts a UTF-8 byte order mark and `;` as the delimiter
/// (what Excel writes in locales that use a decimal comma).
pub fn parse(input: &[u8]) -> ParsedFile {
    let mut parsed = ParsedFile::default();
    let text = match std::str::from_utf8(input) {
        Ok(text) => text.strip_prefix(BOM).unwrap_or(text),
        Err(_) => {
            parsed
                .errors
                .push(RowError::new(1, None, "the file is not UTF-8 text"));
            return parsed;
        }
    };

    let mut reader = csv::ReaderBuilder::new()
        .delimiter(detect_delimiter(text))
        .has_headers(false)
        .flexible(true)
        .from_reader(text.as_bytes());
    let mut records = reader.records();

    let columns: Vec<Option<Column>> = match records.next() {
        Some(Ok(header)) => header.iter().map(Column::from_header).collect(),
        Some(Err(error)) => {
            parsed.errors.push(RowError::new(
                1,
                None,
                format!("unreadable header: {error}"),
            ));
            return parsed;
        }
        None => {
            parsed
                .errors
                .push(RowError::new(1, None, "the file is empty"));
            return parsed;
        }
    };
    parsed.columns = COLUMNS
        .iter()
        .copied()
        .filter(|name| columns.iter().flatten().any(|c| c.name() == *name))
        .collect();
    if !columns.contains(&Some(Column::Title)) && !columns.contains(&Some(Column::Key)) {
        parsed.errors.push(RowError::new(
            1,
            None,
            "the header has neither a Title nor a Key column; export a file to see the expected columns",
        ));
        return parsed;
    }

    let mut current: Option<Pending> = None;
    for (index, record) in records.enumerate() {
        let row = index + 2;
        if row > MAX_ROWS + 1 {
            parsed.errors.push(RowError::new(
                row,
                None,
                format!("the file has more than {MAX_ROWS} rows"),
            ));
            break;
        }
        let record = match record {
            Ok(record) => record,
            Err(error) => {
                parsed
                    .errors
                    .push(RowError::new(row, None, format!("unreadable row: {error}")));
                continue;
            }
        };

        let cells: Vec<(Column, String)> = columns
            .iter()
            .zip(record.iter())
            .filter_map(|(column, value)| {
                let value = unescape_formula(value.trim());
                column.filter(|_| !value.is_empty()).map(|c| (c, value))
            })
            .collect();
        if cells.is_empty() {
            continue;
        }
        let get = |wanted: Column| {
            cells
                .iter()
                .find(|(column, _)| *column == wanted)
                .map(|(_, value)| value.as_str())
        };

        let starts_case = get(Column::Title).is_some() || get(Column::Key).is_some();
        if starts_case {
            if let Some(done) = current.take() {
                finish(done, &mut parsed);
            }
            if parsed.cases.len() >= MAX_CASES {
                parsed.errors.push(RowError::new(
                    row,
                    None,
                    format!("the file has more than {MAX_CASES} test cases"),
                ));
                return parsed;
            }
            let has_folder = parsed.has_column(Column::Folder.name());
            current = Some(start_case(row, get, has_folder, &mut parsed.errors));
        } else {
            if current.is_none() {
                parsed.errors.push(RowError::new(
                    row,
                    None,
                    "a step row must follow a row with a Title",
                ));
                continue;
            }
            for (column, _) in cells.iter().filter(|(column, _)| !column.is_step()) {
                parsed.errors.push(RowError::new(
                    row,
                    Some(column.name()),
                    "only Step, Test Data and Expected may be filled on a step row (Title is empty)",
                ));
            }
        }

        if let Some(pending) = current.as_mut() {
            let step = Step {
                action: get(Column::Step).unwrap_or_default().to_owned(),
                test_data: get(Column::TestData).unwrap_or_default().to_owned(),
                expected_result: get(Column::Expected).unwrap_or_default().to_owned(),
            };
            if !(step.action.is_empty()
                && step.test_data.is_empty()
                && step.expected_result.is_empty())
            {
                pending.case.content.steps.push(step);
                pending.step_rows.push(row);
            }
        }
    }
    if let Some(done) = current.take() {
        finish(done, &mut parsed);
    }
    parsed
}

fn start_case<'a>(
    row: usize,
    get: impl Fn(Column) -> Option<&'a str>,
    has_folder: bool,
    errors: &mut Vec<RowError>,
) -> Pending {
    let mut content = CaseContent::titled(get(Column::Title).unwrap_or_default());
    content.objective = get(Column::Objective).unwrap_or_default().to_owned();
    content.preconditions = get(Column::Precondition).unwrap_or_default().to_owned();

    fn parse_enum<T: Copy>(
        row: usize,
        column: Column,
        value: Option<&str>,
        parse: fn(&str) -> Option<T>,
        names: &[&str],
        errors: &mut Vec<RowError>,
    ) -> Option<T> {
        let value = value?;
        let parsed = parse(value);
        if parsed.is_none() {
            errors.push(RowError::new(
                row,
                Some(column.name()),
                format!("{value:?} is not one of: {}", names.join(", ")),
            ));
        }
        parsed
    }

    let priority = get(Column::Priority);
    if let Some(value) = parse_enum(
        row,
        Column::Priority,
        priority,
        Priority::parse,
        Priority::NAMES,
        errors,
    ) {
        content.priority = value;
    }
    let status = get(Column::Status);
    if let Some(value) = parse_enum(
        row,
        Column::Status,
        status,
        Status::parse,
        Status::NAMES,
        errors,
    ) {
        content.status = value;
    }
    let case_type = get(Column::Type);
    if let Some(value) = parse_enum(
        row,
        Column::Type,
        case_type,
        CaseType::parse,
        CaseType::NAMES,
        errors,
    ) {
        content.case_type = value;
    }
    let automation = get(Column::Automation);
    if let Some(value) = parse_enum(
        row,
        Column::Automation,
        automation,
        Automation::parse,
        Automation::NAMES,
        errors,
    ) {
        content.automation = value;
    }

    content.labels = get(Column::Labels)
        .map(|labels| labels.split(';').map(ToOwned::to_owned).collect())
        .unwrap_or_default();
    content.links = get(Column::Links).map(parse_links).unwrap_or_default();

    let folder_path = match split_folder_path(get(Column::Folder).unwrap_or_default()) {
        Ok(path) => has_folder.then_some(path),
        Err(message) => {
            errors.push(RowError::new(row, Some(Column::Folder.name()), message));
            None
        }
    };

    Pending {
        case: ImportedCase {
            row,
            key: get(Column::Key).map(ToOwned::to_owned),
            folder_path,
            content,
        },
        step_rows: Vec::new(),
        link_row: row,
    }
}

/// Normalizes the finished case and reports its content problems on the rows
/// and columns they came from.
fn finish(pending: Pending, parsed: &mut ParsedFile) {
    let Pending {
        mut case,
        step_rows,
        link_row,
    } = pending;
    // Blank steps were never added, so normalizing keeps step indexes aligned
    // with `step_rows`.
    case.content = case.content.normalized();

    // A row with a key may update an existing case and keep its title; only
    // the caller knows, so a missing title is its check for new cases.
    let may_update = case.key.is_some();
    for problem in case
        .content
        .problems()
        .into_iter()
        .filter(|p| !(may_update && p.field == "title" && case.content.title.is_empty()))
    {
        let (row, column) = locate(&problem.field, case.row, &step_rows, link_row);
        parsed.errors.push(RowError::new(
            row,
            Some(column),
            format!("{} {}", describe_field(&problem.field), problem.message),
        ));
    }
    parsed.cases.push(case);
}

fn locate(
    field: &str,
    case_row: usize,
    step_rows: &[usize],
    link_row: usize,
) -> (usize, &'static str) {
    if let Some(rest) = field.strip_prefix("steps[") {
        let index: Option<usize> = rest.split(']').next().and_then(|i| i.parse().ok());
        let row = index
            .and_then(|i| step_rows.get(i).copied())
            .unwrap_or(case_row);
        let column = if field.ends_with("test_data") {
            Column::TestData
        } else if field.ends_with("expected_result") {
            Column::Expected
        } else {
            Column::Step
        };
        return (row, column.name());
    }
    if field.starts_with("links") {
        return (link_row, Column::Links.name());
    }
    let column = match field {
        "objective" => Column::Objective,
        "preconditions" => Column::Precondition,
        "labels" => Column::Labels,
        "steps" => Column::Step,
        _ => Column::Title,
    };
    (case_row, column.name())
}

fn describe_field(field: &str) -> &'static str {
    if field.starts_with("steps[") {
        "the step"
    } else if field.starts_with("links") {
        "the link"
    } else {
        "the value"
    }
}

/// Parses the Links cell: one link per line, `[kind:]ref[ | title]`.
fn parse_links(cell: &str) -> Vec<Link> {
    cell.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(|line| {
            let (target, title) = line
                .split_once(" | ")
                .map_or((line, ""), |(target, title)| (target.trim(), title.trim()));
            let explicit = target.split_once(':').and_then(|(prefix, rest)| {
                LinkKind::parse(prefix)
                    .filter(|_| !prefix.contains('/'))
                    .map(|kind| (kind, rest.trim()))
            });
            let (kind, reference) = explicit.unwrap_or_else(|| (guess_link_kind(target), target));
            Link {
                kind,
                reference: reference.to_owned(),
                title: title.to_owned(),
            }
        })
        .collect()
}

fn format_links(links: &[Link]) -> String {
    links
        .iter()
        .map(|link| {
            let target = if guess_link_kind(&link.reference) == link.kind {
                link.reference.clone()
            } else {
                format!("{}:{}", link.kind.as_str(), link.reference)
            };
            if link.title.is_empty() {
                target
            } else {
                format!("{target} | {}", link.title)
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn detect_delimiter(text: &str) -> u8 {
    let header = text.lines().next().unwrap_or_default();
    let commas = header.matches(',').count();
    let semicolons = header.matches(';').count();
    if semicolons > commas { b';' } else { b',' }
}

/// Spreadsheets run cells that start with `=`, `+`, `-` or `@` as formulas,
/// which a crafted test case could abuse (CSV injection). The export prefixes
/// such cells with `'`, which spreadsheets hide, and the import removes it.
fn escape_formula(value: &str) -> String {
    if value.starts_with(['=', '+', '-', '@']) {
        format!("'{value}")
    } else {
        value.to_owned()
    }
}

fn unescape_formula(value: &str) -> String {
    match value.strip_prefix('\'') {
        Some(rest) if rest.starts_with(['=', '+', '-', '@']) => rest.to_owned(),
        _ => value.to_owned(),
    }
}

/// One case to export.
#[derive(Debug, Clone, Copy)]
pub struct ExportCase<'a> {
    pub key: &'a str,
    /// `/`-separated path, empty for the root.
    pub folder_path: &'a str,
    pub content: &'a CaseContent,
}

/// Writes cases as CSV, with a byte order mark so spreadsheets read accents
/// correctly. A case with several steps takes one row per step.
pub fn write(cases: &[ExportCase<'_>]) -> Result<Vec<u8>, csv::Error> {
    let mut writer = csv::WriterBuilder::new().from_writer(BOM.as_bytes().to_vec());
    writer.write_record(COLUMNS)?;

    for case in cases {
        let content = case.content;
        let labels = content.labels.join(";");
        let links = format_links(&content.links);
        let first_step = content.steps.first();
        let step_cells = |step: Option<&Step>| {
            step.map_or_else(
                || [String::new(), String::new(), String::new()],
                |step| {
                    [
                        escape_formula(&step.action),
                        escape_formula(&step.test_data),
                        escape_formula(&step.expected_result),
                    ]
                },
            )
        };
        let [action, data, expected] = step_cells(first_step);
        writer.write_record([
            case.key.to_owned(),
            escape_formula(case.folder_path),
            escape_formula(&content.title),
            escape_formula(&content.objective),
            escape_formula(&content.preconditions),
            content.priority.as_str().to_owned(),
            content.status.as_str().to_owned(),
            content.case_type.as_str().to_owned(),
            content.automation.as_str().to_owned(),
            escape_formula(&labels),
            action,
            data,
            expected,
            escape_formula(&links),
        ])?;
        for step in content.steps.iter().skip(1) {
            let [action, data, expected] = step_cells(Some(step));
            let mut record = vec![String::new(); COLUMNS.len()];
            record[Column::Step as usize] = action;
            record[Column::TestData as usize] = data;
            record[Column::Expected as usize] = expected;
            writer.write_record(record)?;
        }
    }

    writer.flush()?;
    writer
        .into_inner()
        .map_err(|error| csv::Error::from(std::io::Error::other(error.to_string())))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str = "Key,Folder,Title,Objective,Precondition,Priority,Status,Type,Automation,Labels,Step,Test Data,Expected,Links";

    fn csv(rows: &[&str]) -> Vec<u8> {
        let mut text = String::from(HEADER);
        for row in rows {
            text.push('\n');
            text.push_str(row);
        }
        text.into_bytes()
    }

    fn step(action: &str, data: &str, expected: &str) -> Step {
        Step {
            action: action.into(),
            test_data: data.into(),
            expected_result: expected.into(),
        }
    }

    #[test]
    fn reads_a_case_with_steps_on_following_rows() {
        let parsed = parse(&csv(&[
            ",Payment/Pix,Pay with Pix,Buyer pays by QR,Cart has 1 item,High,Ready,E2E,To automate,pix;smoke,Open the cart,,Cart is shown,PAY-12 | Pix story",
            ",,,,,,,,,,Choose Pix,,A QR code is shown,",
            ",,,,,,,,,,Wait 30 minutes,,The QR code expires,",
        ]));

        assert_eq!(parsed.errors, []);
        let [case] = parsed.cases.as_slice() else {
            panic!("expected one case, got {:?}", parsed.cases)
        };
        assert_eq!(case.row, 2);
        assert_eq!(case.key, None);
        assert_eq!(
            case.folder_path,
            Some(vec!["Payment".to_owned(), "Pix".to_owned()])
        );
        let content = &case.content;
        assert_eq!(content.title, "Pay with Pix");
        assert_eq!(content.objective, "Buyer pays by QR");
        assert_eq!(content.preconditions, "Cart has 1 item");
        assert_eq!(content.priority, Priority::High);
        assert_eq!(content.status, Status::Ready);
        assert_eq!(content.case_type, CaseType::E2e);
        assert_eq!(content.automation, Automation::ToAutomate);
        assert_eq!(content.labels, ["pix", "smoke"]);
        assert_eq!(
            content.steps,
            [
                step("Open the cart", "", "Cart is shown"),
                step("Choose Pix", "", "A QR code is shown"),
                step("Wait 30 minutes", "", "The QR code expires"),
            ]
        );
        assert_eq!(
            content.links,
            [Link {
                kind: LinkKind::JiraIssue,
                reference: "PAY-12".into(),
                title: "Pix story".into()
            }]
        );
    }

    #[test]
    fn blank_enum_cells_use_the_defaults() {
        let parsed = parse(&csv(&[",,Login,,,,,,,,,,,"]));
        assert_eq!(parsed.errors, []);
        assert_eq!(parsed.cases[0].content, CaseContent::titled("Login"));
        assert_eq!(parsed.cases[0].folder_path, Some(Vec::new()));
    }

    #[test]
    fn reports_every_problem_with_its_row_and_column() {
        let parsed = parse(&csv(&[
            ",,Good case,,,High,,,,,,,,",
            ",,Bad case,,,Urgent,Approved,,,,,data only,,",
            ",,,,,,,,,,,,Shown,",
            ",A//B,Third,,,,,,,has space,,,,ftp://nope",
        ]));

        let found: Vec<(usize, Option<&str>)> = parsed
            .errors
            .iter()
            .map(|e| (e.row, e.column.as_deref()))
            .collect();
        assert_eq!(
            found,
            [
                (3, Some("Priority")),
                (3, Some("Status")),
                (3, Some("Step")),
                (4, Some("Step")),
                (5, Some("Folder")),
                (5, Some("Labels")),
                (5, Some("Links")),
            ]
        );
        assert_eq!(parsed.cases.len(), 3, "readable cases are still listed");
    }

    #[test]
    fn a_step_row_cannot_fill_case_columns_or_come_first() {
        let parsed = parse(&csv(&[
            ",,,,,,,,,,Orphan step,,Shown,",
            ",,Case,,,,,,,,First,,Ok,",
            ",,,,,High,,,,,Second,,Ok,",
        ]));
        let found: Vec<(usize, Option<&str>)> = parsed
            .errors
            .iter()
            .map(|e| (e.row, e.column.as_deref()))
            .collect();
        assert_eq!(found, [(2, None), (4, Some("Priority"))]);
    }

    #[test]
    fn a_key_without_a_title_may_be_an_update() {
        let parsed = parse(&csv(&["CHK-T9,,,,,,,,,,,,,"]));
        assert_eq!(parsed.errors, []);
        assert_eq!(parsed.cases[0].key.as_deref(), Some("CHK-T9"));
        assert_eq!(parsed.cases[0].content.title, "");
    }

    #[test]
    fn a_header_without_title_or_key_is_rejected() {
        let parsed = parse(b"Folder,Name2\nA,B");
        assert_eq!(parsed.errors.len(), 1);
        assert_eq!(parsed.errors[0].row, 1);
    }

    #[test]
    fn empty_and_non_utf8_files_are_rejected() {
        assert_eq!(parse(b"").errors[0].message, "the file is empty");
        assert_eq!(
            parse(&[0xff, 0xfe, 0x00]).errors[0].message,
            "the file is not UTF-8 text"
        );
    }

    #[test]
    fn columns_may_come_in_any_order_and_unknown_ones_are_ignored() {
        let parsed =
            parse(b"Expected Result,Comments,title,Action\nIt works,whatever,Smoke,Do it\n");
        assert_eq!(parsed.errors, []);
        assert_eq!(parsed.columns, ["Title", "Step", "Expected"]);
        assert_eq!(parsed.cases[0].folder_path, None, "no Folder column");
        assert_eq!(parsed.cases[0].content.title, "Smoke");
        assert_eq!(
            parsed.cases[0].content.steps,
            [step("Do it", "", "It works")]
        );
    }

    #[test]
    fn semicolon_delimited_files_with_a_bom_are_read() {
        let parsed = parse("\u{feff}Title;Priority;Labels\nLogin;Low;a;b\n".as_bytes());
        assert_eq!(parsed.errors, []);
        assert_eq!(parsed.cases[0].content.priority, Priority::Low);
        // With `;` as the delimiter, a second label lands in an unnamed column.
        assert_eq!(parsed.cases[0].content.labels, ["a"]);
    }

    #[test]
    fn link_lines_take_an_optional_kind_and_title() {
        assert_eq!(
            parse_links(
                "PAY-1\nurl:https://x.dev/a | Spec\nconfluence_page:123\n\nhttps://acme.atlassian.net/wiki/x"
            ),
            [
                Link {
                    kind: LinkKind::JiraIssue,
                    reference: "PAY-1".into(),
                    title: String::new()
                },
                Link {
                    kind: LinkKind::Url,
                    reference: "https://x.dev/a".into(),
                    title: "Spec".into()
                },
                Link {
                    kind: LinkKind::ConfluencePage,
                    reference: "123".into(),
                    title: String::new()
                },
                Link {
                    kind: LinkKind::ConfluencePage,
                    reference: "https://acme.atlassian.net/wiki/x".into(),
                    title: String::new()
                },
            ]
        );
    }

    #[test]
    fn too_many_cases_stop_the_import() {
        let mut text = String::from("Title\n");
        for i in 0..=MAX_CASES {
            text.push_str(&format!("Case {i}\n"));
        }
        let parsed = parse(text.as_bytes());
        assert_eq!(parsed.cases.len(), MAX_CASES);
        assert!(parsed.errors[0].message.contains("more than"));
    }

    #[test]
    fn export_then_import_gives_back_the_same_cases() {
        let mut pix = CaseContent::titled("Pay with Pix, \"instant\"");
        pix.objective = "Line one\nline two".into();
        pix.priority = Priority::Critical;
        pix.status = Status::Ready;
        pix.case_type = CaseType::E2e;
        pix.automation = Automation::ToAutomate;
        pix.labels = vec!["pix".into(), "payments".into()];
        pix.steps = vec![
            step("Open the cart", "", "Cart is shown"),
            step("=HYPERLINK(\"evil\")", "-5", "@ sign"),
        ];
        pix.links = vec![
            Link {
                kind: LinkKind::JiraIssue,
                reference: "PAY-7".into(),
                title: "Story".into(),
            },
            Link {
                kind: LinkKind::ConfluencePage,
                reference: "https://example.com/spec".into(),
                title: String::new(),
            },
            Link {
                kind: LinkKind::ConfluencePage,
                reference: "987".into(),
                title: String::new(),
            },
        ];
        let login = CaseContent::titled("Login");

        let bytes = write(&[
            ExportCase {
                key: "CHK-T1",
                folder_path: "Payment/Pix",
                content: &pix,
            },
            ExportCase {
                key: "CHK-T2",
                folder_path: "",
                content: &login,
            },
        ])
        .unwrap();
        let text = String::from_utf8(bytes.clone()).unwrap();
        assert!(text.starts_with('\u{feff}'));
        assert!(text.contains("'=HYPERLINK"), "formulas are escaped: {text}");

        let parsed = parse(&bytes);
        assert_eq!(parsed.errors, []);
        assert_eq!(parsed.cases.len(), 2);
        assert_eq!(parsed.cases[0].key.as_deref(), Some("CHK-T1"));
        assert_eq!(
            parsed.cases[0].folder_path,
            Some(vec!["Payment".to_owned(), "Pix".to_owned()])
        );
        assert_eq!(parsed.cases[0].content, pix);
        assert_eq!(parsed.cases[1].content, login);
        assert_eq!(
            parsed.cases[1].row, 4,
            "the second case starts after the step row"
        );
    }

    #[test]
    fn merging_replaces_only_the_columns_in_the_file() {
        let parsed = parse(b"Key,Priority,Step,Title\nCHK-T1,Critical,New step,\n");
        assert_eq!(parsed.errors, []);
        let mut current = CaseContent::titled("Login");
        current.objective = "Keep me".into();
        current.priority = Priority::Low;
        current.estimated_minutes = Some(5);
        current.steps = vec![step("Old step", "", "")];

        let merged = parsed.merge(&current, &parsed.cases[0].content);

        assert_eq!(merged.title, "Login", "empty Title cell, title kept");
        assert_eq!(merged.objective, "Keep me");
        assert_eq!(merged.priority, Priority::Critical);
        assert_eq!(merged.estimated_minutes, Some(5));
        assert_eq!(merged.steps, [step("New step", "", "")]);
    }
}
