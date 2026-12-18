//! Atlassian Document Format (ADF), the JSON rich-text format of Jira
//! descriptions and comments: a small builder and a Markdown converter.
//!
//! ```
//! use qa_hub_atlassian::adf::{self, doc, heading, paragraph, text};
//!
//! let built = doc(vec![
//!     heading(2, vec![text("Result")]),
//!     paragraph(vec![text("Login "), text("fails").strong(), text(" on Safari.")]),
//! ]);
//! let converted = adf::markdown_to_adf("## Result\n\nLogin **fails** on Safari.");
//! assert_eq!(built, converted);
//! ```

use pulldown_cmark::{BlockQuoteKind, CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
use serde::ser::{SerializeMap, Serializer};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

/// A whole ADF document: `{"type": "doc", "version": 1, "content": [...]}`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Adf {
    pub content: Vec<Node>,
}

impl Adf {
    /// An empty document.
    pub fn new() -> Self {
        Self::default()
    }

    /// Converts Markdown; see [`markdown_to_adf`].
    pub fn from_markdown(markdown: &str) -> Self {
        markdown_to_adf(markdown)
    }

    /// Appends a block node.
    pub fn push(&mut self, node: Node) -> &mut Self {
        self.content.push(node);
        self
    }

    /// Whether the document has no blocks.
    pub fn is_empty(&self) -> bool {
        self.content.is_empty()
    }

    /// The document as a JSON value, ready to send.
    pub fn to_value(&self) -> Value {
        json!({ "type": "doc", "version": 1, "content": self.content })
    }
}

impl Serialize for Adf {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(3))?;
        map.serialize_entry("type", "doc")?;
        map.serialize_entry("version", &1)?;
        map.serialize_entry("content", &self.content)?;
        map.end()
    }
}

/// One ADF node. Block and inline nodes share this shape; the builder
/// functions in this module produce the valid combinations.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Node {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attrs: Option<Map<String, Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<Vec<Node>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub marks: Option<Vec<Mark>>,
}

/// A text mark: `strong`, `em`, `code`, `strike`, `link`, ...
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mark {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attrs: Option<Map<String, Value>>,
}

impl Mark {
    fn simple(kind: &str) -> Self {
        Self {
            kind: kind.to_owned(),
            attrs: None,
        }
    }

    fn link(href: &str) -> Self {
        Self {
            kind: "link".into(),
            attrs: Some(attrs([("href", Value::String(href.to_owned()))])),
        }
    }
}

/// The colour of an info panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelType {
    Info,
    Note,
    Success,
    Warning,
    Error,
}

impl PanelType {
    fn as_str(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Note => "note",
            Self::Success => "success",
            Self::Warning => "warning",
            Self::Error => "error",
        }
    }
}

/// The colour of a status lozenge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusColor {
    Neutral,
    Purple,
    Blue,
    Red,
    Yellow,
    Green,
}

impl StatusColor {
    fn as_str(self) -> &'static str {
        match self {
            Self::Neutral => "neutral",
            Self::Purple => "purple",
            Self::Blue => "blue",
            Self::Red => "red",
            Self::Yellow => "yellow",
            Self::Green => "green",
        }
    }
}

impl Node {
    fn block(kind: &str, content: Vec<Node>) -> Self {
        Self {
            kind: kind.to_owned(),
            attrs: None,
            content: Some(content),
            text: None,
            marks: None,
        }
    }

    fn leaf(kind: &str) -> Self {
        Self {
            kind: kind.to_owned(),
            attrs: None,
            content: None,
            text: None,
            marks: None,
        }
    }

    fn with_attrs(mut self, attrs: Map<String, Value>) -> Self {
        self.attrs = Some(attrs);
        self
    }

    /// Adds a mark to a text node. ADF lets `code` combine only with
    /// `link`, so other marks are dropped from code text.
    pub fn with_mark(mut self, mark: Mark) -> Self {
        if self.kind != "text" {
            return self;
        }
        let marks = self.marks.get_or_insert_with(Vec::new);
        let is_code = marks.iter().any(|m| m.kind == "code");
        if mark.kind == "code" {
            marks.retain(|m| m.kind == "link");
        } else if is_code && mark.kind != "link" {
            return self;
        }
        if !marks.iter().any(|m| m.kind == mark.kind) {
            marks.push(mark);
        }
        self
    }

    /// Bold.
    pub fn strong(self) -> Self {
        self.with_mark(Mark::simple("strong"))
    }

    /// Italic.
    pub fn em(self) -> Self {
        self.with_mark(Mark::simple("em"))
    }

    /// Inline code.
    pub fn code(self) -> Self {
        self.with_mark(Mark::simple("code"))
    }

    /// Strikethrough.
    pub fn strike(self) -> Self {
        self.with_mark(Mark::simple("strike"))
    }

    /// A link. Unsafe schemes (`javascript:`, `data:`, ...) are ignored.
    pub fn link(self, href: &str) -> Self {
        match safe_href(href) {
            Some(href) => self.with_mark(Mark::link(&href)),
            None => self,
        }
    }

    fn is_text(&self) -> bool {
        self.kind == "text"
    }
}

fn attrs<const N: usize>(pairs: [(&str, Value); N]) -> Map<String, Value> {
    pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
}

/// A document.
pub fn doc(content: Vec<Node>) -> Adf {
    Adf { content }
}

/// A text node. Empty text is dropped by the block builders, since ADF
/// rejects it.
pub fn text(value: impl Into<String>) -> Node {
    Node {
        kind: "text".into(),
        attrs: None,
        content: None,
        text: Some(value.into()),
        marks: None,
    }
}

/// Text that keeps its line breaks: each `\n` becomes a `hardBreak`.
pub fn multiline_text(value: &str) -> Vec<Node> {
    let mut nodes = Vec::new();
    for (index, line) in value.lines().enumerate() {
        if index > 0 {
            nodes.push(hard_break());
        }
        if !line.is_empty() {
            nodes.push(text(line));
        }
    }
    nodes
}

/// A line break inside a paragraph.
pub fn hard_break() -> Node {
    Node::leaf("hardBreak")
}

/// A paragraph. Empty text nodes are removed.
pub fn paragraph(inlines: Vec<Node>) -> Node {
    let content = clean_inlines(inlines);
    if content.is_empty() {
        Node::leaf("paragraph")
    } else {
        Node::block("paragraph", content)
    }
}

/// A heading; the level is clamped to 1..=6.
pub fn heading(level: u8, inlines: Vec<Node>) -> Node {
    let level = level.clamp(1, 6);
    let content = clean_inlines(inlines);
    let mut node = if content.is_empty() {
        Node::leaf("heading")
    } else {
        Node::block("heading", content)
    };
    node.attrs = Some(attrs([("level", json!(level))]));
    node
}

/// A bullet list of [`list_item`]s.
pub fn bullet_list(items: Vec<Node>) -> Node {
    Node::block("bulletList", items)
}

/// An ordered list of [`list_item`]s starting at 1.
pub fn ordered_list(items: Vec<Node>) -> Node {
    Node::block("orderedList", items)
}

/// An ordered list starting at `start`.
pub fn ordered_list_from(start: u64, items: Vec<Node>) -> Node {
    let node = ordered_list(items);
    if start == 1 {
        node
    } else {
        node.with_attrs(attrs([("order", json!(start))]))
    }
}

/// A list item. ADF wants a paragraph (or code block) first, so an empty
/// paragraph is added when the item starts with something else.
pub fn list_item(blocks: Vec<Node>) -> Node {
    let mut blocks = blocks;
    let starts_well = blocks
        .first()
        .is_some_and(|b| matches!(b.kind.as_str(), "paragraph" | "codeBlock" | "mediaSingle"));
    if !starts_well {
        blocks.insert(0, paragraph(Vec::new()));
    }
    Node::block("listItem", blocks)
}

/// A code block; `language` drives highlighting.
pub fn code_block(language: Option<&str>, code: &str) -> Node {
    let content = if code.is_empty() {
        Vec::new()
    } else {
        vec![text(code)]
    };
    let mut node = if content.is_empty() {
        Node::leaf("codeBlock")
    } else {
        Node::block("codeBlock", content)
    };
    if let Some(language) = language.map(str::trim).filter(|l| !l.is_empty()) {
        node.attrs = Some(attrs([("language", json!(language))]));
    }
    node
}

/// A quote.
pub fn blockquote(blocks: Vec<Node>) -> Node {
    Node::block("blockquote", non_empty_blocks(blocks))
}

/// A coloured panel.
pub fn panel(kind: PanelType, blocks: Vec<Node>) -> Node {
    Node::block("panel", non_empty_blocks(blocks))
        .with_attrs(attrs([("panelType", json!(kind.as_str()))]))
}

/// A horizontal rule.
pub fn rule() -> Node {
    Node::leaf("rule")
}

/// A status lozenge, e.g. `FAILED` in red.
pub fn status(label: &str, color: StatusColor) -> Node {
    Node::leaf("status").with_attrs(attrs([
        ("text", json!(label)),
        ("color", json!(color.as_str())),
    ]))
}

/// A table of [`table_row`]s.
pub fn table(rows: Vec<Node>) -> Node {
    Node::block("table", rows).with_attrs(attrs([
        ("isNumberColumnEnabled", json!(false)),
        ("layout", json!("default")),
    ]))
}

/// A table row of [`table_header`]s or [`table_cell`]s.
pub fn table_row(cells: Vec<Node>) -> Node {
    Node::block("tableRow", cells)
}

/// A header cell.
pub fn table_header(blocks: Vec<Node>) -> Node {
    Node::block("tableHeader", non_empty_blocks(blocks))
}

/// A body cell.
pub fn table_cell(blocks: Vec<Node>) -> Node {
    Node::block("tableCell", non_empty_blocks(blocks))
}

fn non_empty_blocks(blocks: Vec<Node>) -> Vec<Node> {
    if blocks.is_empty() {
        vec![paragraph(Vec::new())]
    } else {
        blocks
    }
}

/// Drops empty text nodes and merges neighbours with the same marks.
fn clean_inlines(inlines: Vec<Node>) -> Vec<Node> {
    let mut out: Vec<Node> = Vec::with_capacity(inlines.len());
    for node in inlines {
        push_inline_merged(&mut out, node);
    }
    out
}

fn push_inline_merged(out: &mut Vec<Node>, node: Node) {
    if node.is_text() {
        let Some(value) = node.text.as_deref() else {
            return;
        };
        if value.is_empty() {
            return;
        }
        if let Some(last) = out.last_mut()
            && last.is_text()
            && last.marks == node.marks
            && let Some(existing) = last.text.as_mut()
        {
            existing.push_str(value);
            return;
        }
    }
    out.push(node);
}

/// Allows `http`, `https`, `mailto` and relative links; anything with
/// another scheme (`javascript:`, `data:`, `file:`) is refused.
pub(crate) fn safe_href(href: &str) -> Option<String> {
    let href = href.trim();
    if href.is_empty() {
        return None;
    }
    let scheme_end = href.find(':');
    let first_delimiter = href.find(['/', '?', '#']);
    let has_scheme = match (scheme_end, first_delimiter) {
        (Some(colon), Some(delimiter)) => colon < delimiter,
        (Some(_), None) => true,
        (None, _) => false,
    };
    if !has_scheme {
        return Some(href.to_owned());
    }
    let scheme = href[..scheme_end.unwrap_or(0)].to_ascii_lowercase();
    matches!(scheme.as_str(), "http" | "https" | "mailto").then(|| href.to_owned())
}

/// The Markdown dialect both converters accept: CommonMark plus GitHub
/// tables, strikethrough, task lists and alerts (`> [!NOTE]`).
pub(crate) fn markdown_options() -> Options {
    Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_GFM
}

/// Converts Markdown to ADF.
///
/// Supported: headings, paragraphs, emphasis, strong, strikethrough, inline
/// code, code blocks with a language, links, bullet and ordered lists
/// (nested, with a start number), tables, hard breaks, rules, block quotes
/// and GitHub alerts (`> [!NOTE]` and friends become panels). Everything
/// else degrades to text: images become a link with the alt text, raw HTML
/// is kept as literal text, task markers become ☐/☑. It never panics.
pub fn markdown_to_adf(markdown: &str) -> Adf {
    let mut converter = AdfConverter::new();
    for event in Parser::new_ext(markdown, markdown_options()) {
        converter.event(event);
    }
    converter.finish()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FrameKind {
    Root,
    Paragraph,
    Heading(u8),
    CodeBlock,
    BulletList,
    OrderedList(u64),
    ListItem,
    Blockquote,
    Panel(PanelType),
    Table,
    TableRow,
    TableHeader,
    TableCell,
    /// A container ADF has no place for; its children join the parent.
    Transparent,
}

struct Frame {
    kind: FrameKind,
    children: Vec<Node>,
    /// Opened by the converter for loose inline content, not by an event.
    implicit: bool,
    code: String,
    language: Option<String>,
}

impl Frame {
    fn new(kind: FrameKind) -> Self {
        Self {
            kind,
            children: Vec::new(),
            implicit: false,
            code: String::new(),
            language: None,
        }
    }

    fn into_node(self) -> Vec<Node> {
        let node = match self.kind {
            FrameKind::Root | FrameKind::Transparent => return self.children,
            FrameKind::Paragraph => paragraph(self.children),
            FrameKind::Heading(level) => heading(level, self.children),
            FrameKind::CodeBlock => {
                let code = self.code.strip_suffix('\n').unwrap_or(&self.code);
                code_block(self.language.as_deref(), code)
            }
            FrameKind::BulletList => bullet_list(self.children),
            FrameKind::OrderedList(start) => ordered_list_from(start, self.children),
            FrameKind::ListItem => list_item(self.children),
            FrameKind::Blockquote => blockquote(self.children),
            FrameKind::Panel(kind) => panel(kind, self.children),
            FrameKind::Table => table(self.children),
            FrameKind::TableRow => table_row(self.children),
            FrameKind::TableHeader => table_header(self.children),
            FrameKind::TableCell => table_cell(self.children),
        };
        vec![node]
    }

    fn takes_inline(&self) -> bool {
        matches!(self.kind, FrameKind::Paragraph | FrameKind::Heading(_))
    }
}

struct AdfConverter {
    stack: Vec<Frame>,
    /// One entry per open inline tag; `None` for tags without an ADF mark
    /// (or a refused link), so every end tag pops exactly one entry.
    marks: Vec<Option<Mark>>,
    image: Option<(String, String)>,
    image_depth: usize,
    in_table_head: bool,
    quote_depth: usize,
    heading_as_strong: bool,
}

impl AdfConverter {
    fn new() -> Self {
        Self {
            stack: vec![Frame::new(FrameKind::Root)],
            marks: Vec::new(),
            image: None,
            image_depth: 0,
            in_table_head: false,
            quote_depth: 0,
            heading_as_strong: false,
        }
    }

    fn top(&mut self) -> &mut Frame {
        if self.stack.is_empty() {
            self.stack.push(Frame::new(FrameKind::Root));
        }
        let last = self.stack.len() - 1;
        &mut self.stack[last]
    }

    fn open(&mut self, kind: FrameKind) {
        self.close_implicit();
        self.stack.push(Frame::new(kind));
    }

    fn pop_into_parent(&mut self) {
        if self.stack.len() <= 1 {
            return;
        }
        if let Some(frame) = self.stack.pop() {
            let nodes = frame.into_node();
            let parent = self.top();
            for node in nodes {
                if parent.takes_inline() {
                    push_inline_merged(&mut parent.children, node);
                } else {
                    parent.children.push(node);
                }
            }
        }
    }

    fn close_implicit(&mut self) {
        while self.stack.len() > 1 && self.stack.last().is_some_and(|f| f.implicit) {
            self.pop_into_parent();
        }
    }

    fn close(&mut self) {
        self.close_implicit();
        self.pop_into_parent();
    }

    fn push_block(&mut self, node: Node) {
        self.close_implicit();
        self.top().children.push(node);
    }

    fn push_inline(&mut self, node: Node) {
        if !self.top().takes_inline() {
            let mut frame = Frame::new(FrameKind::Paragraph);
            frame.implicit = true;
            self.stack.push(frame);
        }
        push_inline_merged(&mut self.top().children, node);
    }

    fn styled_text(&self, value: &str) -> Node {
        self.marks
            .iter()
            .flatten()
            .fold(text(value), |node, mark| node.with_mark(mark.clone()))
    }

    fn push_text(&mut self, value: &str) {
        if self.image.is_some() {
            if let Some((_, alt)) = self.image.as_mut() {
                alt.push_str(value);
            }
            return;
        }
        if self.top().kind == FrameKind::CodeBlock {
            self.top().code.push_str(value);
            return;
        }
        let node = self.styled_text(value);
        self.push_inline(node);
    }

    fn event(&mut self, event: Event<'_>) {
        match event {
            Event::Start(tag) => self.start(tag),
            Event::End(tag) => self.end(tag),
            Event::Text(value) => self.push_text(&value),
            Event::Code(value) => {
                if self.image.is_some() {
                    self.push_text(&value);
                } else {
                    let node = self.styled_text(&value).code();
                    self.push_inline(node);
                }
            }
            Event::SoftBreak => self.push_text(" "),
            Event::HardBreak => {
                if self.image.is_none() {
                    self.push_inline(hard_break());
                }
            }
            Event::Rule => self.push_block(rule()),
            Event::TaskListMarker(checked) => self.push_text(if checked { "☑ " } else { "☐ " }),
            Event::Html(html) => {
                for line in html.lines() {
                    if self.top().takes_inline() && !self.top().children.is_empty() {
                        self.push_inline(hard_break());
                    }
                    self.push_text(line);
                }
            }
            Event::InlineHtml(html) => {
                if is_br(&html) {
                    self.push_inline(hard_break());
                } else {
                    self.push_text(&html);
                }
            }
            Event::FootnoteReference(label) => self.push_text(&format!("[^{label}]")),
            Event::InlineMath(math) | Event::DisplayMath(math) => self.push_text(&math),
        }
    }

    fn start(&mut self, tag: Tag<'_>) {
        if self.image.is_some() {
            if matches!(tag, Tag::Image { .. }) {
                self.image_depth += 1;
            }
            return;
        }
        match tag {
            Tag::Paragraph | Tag::HtmlBlock => self.open(FrameKind::Paragraph),
            Tag::Heading { level, .. } => {
                let level = level as u8;
                if self.quote_depth > 0 {
                    // ADF quotes cannot hold headings: use a bold paragraph.
                    self.open(FrameKind::Paragraph);
                    self.marks.push(Some(Mark::simple("strong")));
                    self.heading_as_strong = true;
                } else {
                    self.open(FrameKind::Heading(level));
                }
            }
            Tag::BlockQuote(kind) => {
                let frame = match kind {
                    Some(kind) if self.quote_depth == 0 => FrameKind::Panel(panel_type(kind)),
                    _ if self.quote_depth > 0 => FrameKind::Transparent,
                    _ => FrameKind::Blockquote,
                };
                self.quote_depth += 1;
                self.open(frame);
            }
            Tag::CodeBlock(kind) => {
                self.open(FrameKind::CodeBlock);
                if let CodeBlockKind::Fenced(info) = kind {
                    self.top().language = info.split_whitespace().next().map(str::to_owned);
                }
            }
            Tag::List(None) => self.open(FrameKind::BulletList),
            Tag::List(Some(start)) => self.open(FrameKind::OrderedList(start)),
            Tag::Item => self.open(FrameKind::ListItem),
            Tag::Table(_) => self.open(FrameKind::Table),
            Tag::TableHead => {
                self.in_table_head = true;
                self.open(FrameKind::TableRow);
            }
            Tag::TableRow => self.open(FrameKind::TableRow),
            Tag::TableCell => self.open(if self.in_table_head {
                FrameKind::TableHeader
            } else {
                FrameKind::TableCell
            }),
            Tag::Emphasis => self.marks.push(Some(Mark::simple("em"))),
            Tag::Strong => self.marks.push(Some(Mark::simple("strong"))),
            Tag::Strikethrough => self.marks.push(Some(Mark::simple("strike"))),
            Tag::Link { dest_url, .. } => {
                self.marks
                    .push(safe_href(&dest_url).map(|href| Mark::link(&href)));
            }
            Tag::Image { dest_url, .. } => {
                self.image = Some((dest_url.to_string(), String::new()));
                self.image_depth = 1;
            }
            Tag::Superscript | Tag::Subscript => self.marks.push(None),
            Tag::FootnoteDefinition(_)
            | Tag::DefinitionList
            | Tag::DefinitionListTitle
            | Tag::DefinitionListDefinition
            | Tag::MetadataBlock(_) => self.open(FrameKind::Transparent),
        }
    }

    fn end(&mut self, tag: TagEnd) {
        if self.image.is_some() {
            if matches!(tag, TagEnd::Image) {
                self.image_depth = self.image_depth.saturating_sub(1);
                if self.image_depth == 0 {
                    self.finish_image();
                }
            }
            return;
        }
        match tag {
            TagEnd::Emphasis
            | TagEnd::Strong
            | TagEnd::Strikethrough
            | TagEnd::Link
            | TagEnd::Superscript
            | TagEnd::Subscript => {
                self.marks.pop();
            }
            TagEnd::Image => {}
            TagEnd::Heading(_) => {
                if self.heading_as_strong {
                    self.marks.pop();
                    self.heading_as_strong = false;
                }
                self.close();
            }
            TagEnd::BlockQuote(_) => {
                self.quote_depth = self.quote_depth.saturating_sub(1);
                self.close();
            }
            TagEnd::TableHead => {
                self.in_table_head = false;
                self.close();
            }
            _ => self.close(),
        }
    }

    fn finish_image(&mut self) {
        if let Some((url, alt)) = self.image.take() {
            let label = if alt.trim().is_empty() {
                url.clone()
            } else {
                alt
            };
            let node = self.styled_text(&label).link(&url);
            self.push_inline(node);
        }
    }

    fn finish(mut self) -> Adf {
        if self.image.is_some() {
            self.finish_image();
        }
        while self.stack.len() > 1 {
            self.close();
        }
        Adf {
            content: self.stack.pop().map(|f| f.children).unwrap_or_default(),
        }
    }
}

fn panel_type(kind: BlockQuoteKind) -> PanelType {
    match kind {
        BlockQuoteKind::Note => PanelType::Info,
        BlockQuoteKind::Tip => PanelType::Success,
        BlockQuoteKind::Important => PanelType::Note,
        BlockQuoteKind::Warning => PanelType::Warning,
        BlockQuoteKind::Caution => PanelType::Error,
    }
}

pub(crate) fn is_br(html: &str) -> bool {
    let compact: String = html
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_ascii_lowercase();
    matches!(compact.as_str(), "<br>" | "<br/>")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn adf(markdown: &str) -> Value {
        markdown_to_adf(markdown).to_value()
    }

    fn doc_of(content: Value) -> Value {
        json!({ "type": "doc", "version": 1, "content": content })
    }

    #[test]
    fn empty_input_is_an_empty_doc() {
        assert_eq!(adf(""), doc_of(json!([])));
        assert_eq!(adf("   \n\n"), doc_of(json!([])));
    }

    #[test]
    fn headings_and_paragraphs() {
        assert_eq!(
            adf("# Title\n\nFirst line\nsame paragraph.\n\n###### Small"),
            doc_of(json!([
                { "type": "heading", "attrs": { "level": 1 }, "content": [{ "type": "text", "text": "Title" }] },
                { "type": "paragraph", "content": [{ "type": "text", "text": "First line same paragraph." }] },
                { "type": "heading", "attrs": { "level": 6 }, "content": [{ "type": "text", "text": "Small" }] }
            ]))
        );
    }

    #[test]
    fn emphasis_strong_code_strike_and_nesting() {
        assert_eq!(
            adf("a *em* **strong** `code` ~~gone~~ **bold *both***"),
            doc_of(json!([{ "type": "paragraph", "content": [
                { "type": "text", "text": "a " },
                { "type": "text", "text": "em", "marks": [{ "type": "em" }] },
                { "type": "text", "text": " " },
                { "type": "text", "text": "strong", "marks": [{ "type": "strong" }] },
                { "type": "text", "text": " " },
                { "type": "text", "text": "code", "marks": [{ "type": "code" }] },
                { "type": "text", "text": " " },
                { "type": "text", "text": "gone", "marks": [{ "type": "strike" }] },
                { "type": "text", "text": " " },
                { "type": "text", "text": "bold ", "marks": [{ "type": "strong" }] },
                { "type": "text", "text": "both", "marks": [{ "type": "strong" }, { "type": "em" }] }
            ]}]))
        );
    }

    #[test]
    fn code_inside_bold_keeps_only_code() {
        assert_eq!(
            adf("**run `cargo test`**"),
            doc_of(json!([{ "type": "paragraph", "content": [
                { "type": "text", "text": "run ", "marks": [{ "type": "strong" }] },
                { "type": "text", "text": "cargo test", "marks": [{ "type": "code" }] }
            ]}]))
        );
    }

    #[test]
    fn links_and_unsafe_links() {
        assert_eq!(
            adf(
                "[QA Hub](https://example.com/a?b=1) [`x`](https://e.com) [bad](javascript:alert(1))"
            ),
            doc_of(json!([{ "type": "paragraph", "content": [
                { "type": "text", "text": "QA Hub", "marks": [{ "type": "link", "attrs": { "href": "https://example.com/a?b=1" } }] },
                { "type": "text", "text": " " },
                { "type": "text", "text": "x", "marks": [{ "type": "link", "attrs": { "href": "https://e.com" } }, { "type": "code" }] },
                { "type": "text", "text": " bad" }
            ]}]))
        );
    }

    #[test]
    fn code_blocks_with_and_without_language() {
        assert_eq!(
            adf("```rust title=x\nfn main() {}\n```\n\n    indented\n"),
            doc_of(json!([
                { "type": "codeBlock", "attrs": { "language": "rust" }, "content": [{ "type": "text", "text": "fn main() {}" }] },
                { "type": "codeBlock", "content": [{ "type": "text", "text": "indented" }] }
            ]))
        );
        assert_eq!(adf("```\n```"), doc_of(json!([{ "type": "codeBlock" }])));
    }

    #[test]
    fn nested_bullet_and_ordered_lists() {
        assert_eq!(
            adf("- one\n- two\n  1. a\n  2. b\n\n3. three\n4. four"),
            doc_of(json!([
                { "type": "bulletList", "content": [
                    { "type": "listItem", "content": [
                        { "type": "paragraph", "content": [{ "type": "text", "text": "one" }] }
                    ]},
                    { "type": "listItem", "content": [
                        { "type": "paragraph", "content": [{ "type": "text", "text": "two" }] },
                        { "type": "orderedList", "content": [
                            { "type": "listItem", "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "a" }] }] },
                            { "type": "listItem", "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "b" }] }] }
                        ]}
                    ]}
                ]},
                { "type": "orderedList", "attrs": { "order": 3 }, "content": [
                    { "type": "listItem", "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "three" }] }] },
                    { "type": "listItem", "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "four" }] }] }
                ]}
            ]))
        );
    }

    #[test]
    fn loose_list_items_and_empty_items() {
        assert_eq!(
            adf("- first\n\n  second paragraph\n-\n"),
            doc_of(json!([{ "type": "bulletList", "content": [
                { "type": "listItem", "content": [
                    { "type": "paragraph", "content": [{ "type": "text", "text": "first" }] },
                    { "type": "paragraph", "content": [{ "type": "text", "text": "second paragraph" }] }
                ]},
                { "type": "listItem", "content": [{ "type": "paragraph" }] }
            ]}]))
        );
    }

    #[test]
    fn tables() {
        assert_eq!(
            adf("| Step | Result |\n|---|:-:|\n| Log in | **ok** |\n| Pay | |"),
            doc_of(
                json!([{ "type": "table", "attrs": { "isNumberColumnEnabled": false, "layout": "default" }, "content": [
                    { "type": "tableRow", "content": [
                        { "type": "tableHeader", "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Step" }] }] },
                        { "type": "tableHeader", "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Result" }] }] }
                    ]},
                    { "type": "tableRow", "content": [
                        { "type": "tableCell", "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Log in" }] }] },
                        { "type": "tableCell", "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "ok", "marks": [{ "type": "strong" }] }] }] }
                    ]},
                    { "type": "tableRow", "content": [
                        { "type": "tableCell", "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Pay" }] }] },
                        { "type": "tableCell", "content": [{ "type": "paragraph" }] }
                    ]}
                ]}])
            )
        );
    }

    #[test]
    fn hard_breaks_and_html_breaks() {
        assert_eq!(
            adf("line one  \nline two\\\nthree<br>four"),
            doc_of(json!([{ "type": "paragraph", "content": [
                { "type": "text", "text": "line one" },
                { "type": "hardBreak" },
                { "type": "text", "text": "line two" },
                { "type": "hardBreak" },
                { "type": "text", "text": "three" },
                { "type": "hardBreak" },
                { "type": "text", "text": "four" }
            ]}]))
        );
    }

    #[test]
    fn quotes_alerts_and_rules() {
        assert_eq!(
            adf("> quoted\n> # not a heading\n\n---\n\n> [!WARNING]\n> Flaky on CI"),
            doc_of(json!([
                { "type": "blockquote", "content": [
                    { "type": "paragraph", "content": [{ "type": "text", "text": "quoted" }] },
                    { "type": "paragraph", "content": [{ "type": "text", "text": "not a heading", "marks": [{ "type": "strong" }] }] }
                ]},
                { "type": "rule" },
                { "type": "panel", "attrs": { "panelType": "warning" }, "content": [
                    { "type": "paragraph", "content": [{ "type": "text", "text": "Flaky on CI" }] }
                ]}
            ]))
        );
    }

    #[test]
    fn unsupported_constructs_degrade_to_text() {
        assert_eq!(
            adf(
                "![screenshot](https://e.com/s.png) <span>x</span>\n\n- [x] done\n\n<div>\nraw\n</div>"
            ),
            doc_of(json!([
                { "type": "paragraph", "content": [
                    { "type": "text", "text": "screenshot", "marks": [{ "type": "link", "attrs": { "href": "https://e.com/s.png" } }] },
                    { "type": "text", "text": " <span>x</span>" }
                ]},
                { "type": "bulletList", "content": [
                    { "type": "listItem", "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "☑ done" }] }] }
                ]},
                { "type": "paragraph", "content": [
                    { "type": "text", "text": "<div>" },
                    { "type": "hardBreak" },
                    { "type": "text", "text": "raw" },
                    { "type": "hardBreak" },
                    { "type": "text", "text": "</div>" }
                ]}
            ]))
        );
    }

    #[test]
    fn never_panics_on_odd_input() {
        for input in [
            "*",
            "**",
            "`",
            "```",
            "> ",
            ">>>> deep\n>>>>> deeper",
            "|a|\n|-|",
            "- \n  - \n    - x",
            "[a](",
            "![a](b \"t\") ![](x)",
            "1. \n2.",
            "\u{0}",
            "#######",
            "> [!NOTE]",
            "<br/>",
            "| a | b |\n|---|---|\n| `x|y` | ![i](j) |",
            "~~~\nunterminated",
        ] {
            let value = adf(input);
            assert_eq!(value["type"], "doc", "{input:?}");
        }
    }

    #[test]
    fn builder_matches_the_documented_shape() {
        let built = doc(vec![
            heading(9, vec![text("Big")]),
            paragraph(vec![
                text(""),
                text("a").strong().em(),
                text("b").link("https://e.com"),
            ]),
            code_block(Some("sh"), "echo hi"),
            list_item(vec![bullet_list(vec![])]),
            status("FAILED", StatusColor::Red),
        ]);
        assert_eq!(
            built.to_value(),
            doc_of(json!([
                { "type": "heading", "attrs": { "level": 6 }, "content": [{ "type": "text", "text": "Big" }] },
                { "type": "paragraph", "content": [
                    { "type": "text", "text": "a", "marks": [{ "type": "strong" }, { "type": "em" }] },
                    { "type": "text", "text": "b", "marks": [{ "type": "link", "attrs": { "href": "https://e.com" } }] }
                ]},
                { "type": "codeBlock", "attrs": { "language": "sh" }, "content": [{ "type": "text", "text": "echo hi" }] },
                { "type": "listItem", "content": [{ "type": "paragraph" }, { "type": "bulletList", "content": [] }] },
                { "type": "status", "attrs": { "text": "FAILED", "color": "red" } }
            ]))
        );
        assert_eq!(
            serde_json::to_value(&built).unwrap_or_default(),
            built.to_value()
        );
    }

    #[test]
    fn safe_href_rules() {
        assert_eq!(safe_href("https://e.com").as_deref(), Some("https://e.com"));
        assert_eq!(
            safe_href("mailto:qa@e.com").as_deref(),
            Some("mailto:qa@e.com")
        );
        assert_eq!(
            safe_href("/cases/1?x=a:b").as_deref(),
            Some("/cases/1?x=a:b")
        );
        assert_eq!(safe_href(" JavaScript:alert(1)"), None);
        assert_eq!(safe_href("data:text/html,x"), None);
        assert_eq!(safe_href(""), None);
    }
}
