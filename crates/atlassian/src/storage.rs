//! Markdown to Confluence storage format, the XHTML dialect Confluence
//! stores pages in.
//!
//! ```
//! use qa_hub_atlassian::storage::markdown_to_storage;
//!
//! assert_eq!(
//!     markdown_to_storage("Hello **QA** & <team>"),
//!     "<p>Hello <strong>QA</strong> &amp; &lt;team&gt;</p>"
//! );
//! ```

use pulldown_cmark::{BlockQuoteKind, CodeBlockKind, Event, Parser, Tag, TagEnd};

use crate::adf::{is_br, markdown_options, safe_href};

/// Converts Markdown to Confluence storage format.
///
/// Supported: headings, paragraphs, emphasis, strong, strikethrough, inline
/// code, links, images (by URL), bullet and ordered lists (nested, with a
/// start number), tables, hard breaks, rules and block quotes. Fenced and
/// indented code blocks become the `code` macro with a `language`
/// parameter and a CDATA body. GitHub alerts become panels: `[!NOTE]` an
/// `info` macro, `[!TIP]` a `tip`, `[!IMPORTANT]` a `note`, `[!WARNING]`
/// and `[!CAUTION]` a `warning`.
///
/// All text is escaped. Raw HTML in the Markdown is escaped too and shows
/// as literal text (except `<br>`), so untrusted Markdown cannot inject
/// markup or macros. Links with schemes other than `http`, `https` and
/// `mailto` keep their text and lose the link. It never panics.
pub fn markdown_to_storage(markdown: &str) -> String {
    let mut writer = StorageWriter::default();
    for event in Parser::new_ext(markdown, markdown_options()) {
        writer.event(event);
    }
    writer.out
}

#[derive(Default)]
struct StorageWriter {
    out: String,
    in_table_head: bool,
    /// Whether each open link produced an `<a>` (refused links do not).
    links: Vec<bool>,
    code: Option<(Option<String>, String)>,
    image: Option<(String, String)>,
    image_depth: usize,
}

impl StorageWriter {
    fn text(&mut self, value: &str) {
        if let Some((_, alt)) = self.image.as_mut() {
            alt.push_str(value);
        } else if let Some((_, code)) = self.code.as_mut() {
            code.push_str(value);
        } else {
            escape_into(&mut self.out, value, false);
        }
    }

    fn event(&mut self, event: Event<'_>) {
        match event {
            Event::Start(tag) => self.start(tag),
            Event::End(tag) => self.end(tag),
            Event::Text(value) => self.text(&value),
            Event::Code(value) => {
                if self.image.is_some() {
                    self.text(&value);
                } else {
                    self.out.push_str("<code>");
                    escape_into(&mut self.out, &value, false);
                    self.out.push_str("</code>");
                }
            }
            Event::SoftBreak => self.text(" "),
            Event::HardBreak => {
                if self.image.is_none() {
                    self.out.push_str("<br />");
                }
            }
            Event::Rule => self.out.push_str("<hr />"),
            Event::TaskListMarker(checked) => self.text(if checked { "☑ " } else { "☐ " }),
            Event::Html(html) => {
                for (index, line) in html.lines().enumerate() {
                    if index > 0 || !self.out.ends_with("<p>") {
                        self.out.push_str("<br />");
                    }
                    self.text(line);
                }
            }
            Event::InlineHtml(html) => {
                if is_br(&html) && self.image.is_none() {
                    self.out.push_str("<br />");
                } else {
                    self.text(&html);
                }
            }
            Event::FootnoteReference(label) => self.text(&format!("[^{label}]")),
            Event::InlineMath(math) | Event::DisplayMath(math) => self.text(&math),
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
            Tag::Paragraph | Tag::HtmlBlock => self.out.push_str("<p>"),
            Tag::Heading { level, .. } => self.out.push_str(&format!("<{level}>")),
            Tag::BlockQuote(None) => self.out.push_str("<blockquote>"),
            Tag::BlockQuote(Some(kind)) => {
                self.out.push_str(&format!(
                    "<ac:structured-macro ac:name=\"{}\"><ac:rich-text-body>",
                    alert_macro(kind)
                ));
            }
            Tag::CodeBlock(kind) => {
                let language = match kind {
                    CodeBlockKind::Fenced(info) => {
                        info.split_whitespace().next().and_then(confluence_language)
                    }
                    CodeBlockKind::Indented => None,
                };
                self.code = Some((language, String::new()));
            }
            Tag::List(None) => self.out.push_str("<ul>"),
            Tag::List(Some(1)) => self.out.push_str("<ol>"),
            Tag::List(Some(start)) => self.out.push_str(&format!("<ol start=\"{start}\">")),
            Tag::Item => self.out.push_str("<li>"),
            Tag::Table(_) => self.out.push_str("<table><tbody>"),
            Tag::TableHead => {
                self.in_table_head = true;
                self.out.push_str("<tr>");
            }
            Tag::TableRow => self.out.push_str("<tr>"),
            Tag::TableCell => self
                .out
                .push_str(if self.in_table_head { "<th>" } else { "<td>" }),
            Tag::Emphasis => self.out.push_str("<em>"),
            Tag::Strong => self.out.push_str("<strong>"),
            Tag::Strikethrough => self
                .out
                .push_str("<span style=\"text-decoration: line-through;\">"),
            Tag::Link { dest_url, .. } => match safe_href(&dest_url) {
                Some(href) => {
                    self.out.push_str("<a href=\"");
                    escape_into(&mut self.out, &href, true);
                    self.out.push_str("\">");
                    self.links.push(true);
                }
                None => self.links.push(false),
            },
            Tag::Image { dest_url, .. } => {
                self.image = Some((dest_url.to_string(), String::new()));
                self.image_depth = 1;
            }
            Tag::Superscript
            | Tag::Subscript
            | Tag::FootnoteDefinition(_)
            | Tag::DefinitionList
            | Tag::DefinitionListTitle
            | Tag::DefinitionListDefinition
            | Tag::MetadataBlock(_) => {}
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
            TagEnd::Paragraph | TagEnd::HtmlBlock => self.out.push_str("</p>"),
            TagEnd::Heading(level) => self.out.push_str(&format!("</{level}>")),
            TagEnd::BlockQuote(None) => self.out.push_str("</blockquote>"),
            TagEnd::BlockQuote(Some(_)) => self
                .out
                .push_str("</ac:rich-text-body></ac:structured-macro>"),
            TagEnd::CodeBlock => self.finish_code(),
            TagEnd::List(false) => self.out.push_str("</ul>"),
            TagEnd::List(true) => self.out.push_str("</ol>"),
            TagEnd::Item => self.out.push_str("</li>"),
            TagEnd::Table => self.out.push_str("</tbody></table>"),
            TagEnd::TableHead => {
                self.in_table_head = false;
                self.out.push_str("</tr>");
            }
            TagEnd::TableRow => self.out.push_str("</tr>"),
            TagEnd::TableCell => {
                self.out
                    .push_str(if self.in_table_head { "</th>" } else { "</td>" })
            }
            TagEnd::Emphasis => self.out.push_str("</em>"),
            TagEnd::Strong => self.out.push_str("</strong>"),
            TagEnd::Strikethrough => self.out.push_str("</span>"),
            TagEnd::Link => {
                if self.links.pop() == Some(true) {
                    self.out.push_str("</a>");
                }
            }
            TagEnd::Image
            | TagEnd::Superscript
            | TagEnd::Subscript
            | TagEnd::FootnoteDefinition
            | TagEnd::DefinitionList
            | TagEnd::DefinitionListTitle
            | TagEnd::DefinitionListDefinition
            | TagEnd::MetadataBlock(_) => {}
        }
    }

    fn finish_code(&mut self) {
        let Some((language, code)) = self.code.take() else {
            return;
        };
        let code = code.strip_suffix('\n').unwrap_or(&code);
        self.out.push_str("<ac:structured-macro ac:name=\"code\">");
        if let Some(language) = language {
            self.out.push_str("<ac:parameter ac:name=\"language\">");
            escape_into(&mut self.out, &language, false);
            self.out.push_str("</ac:parameter>");
        }
        self.out.push_str("<ac:plain-text-body>");
        self.out.push_str(&cdata(code));
        self.out
            .push_str("</ac:plain-text-body></ac:structured-macro>");
    }

    fn finish_image(&mut self) {
        let Some((url, alt)) = self.image.take() else {
            return;
        };
        let is_web = safe_href(&url).is_some_and(|u| {
            let lower = u.to_ascii_lowercase();
            lower.starts_with("https://") || lower.starts_with("http://")
        });
        if is_web {
            self.out.push_str("<ac:image");
            if !alt.is_empty() {
                self.out.push_str(" ac:alt=\"");
                escape_into(&mut self.out, &alt, true);
                self.out.push('"');
            }
            self.out.push_str("><ri:url ri:value=\"");
            escape_into(&mut self.out, &url, true);
            self.out.push_str("\" /></ac:image>");
        } else {
            let label = if alt.is_empty() { url } else { alt };
            escape_into(&mut self.out, &label, false);
        }
    }
}

fn alert_macro(kind: BlockQuoteKind) -> &'static str {
    match kind {
        BlockQuoteKind::Note => "info",
        BlockQuoteKind::Tip => "tip",
        BlockQuoteKind::Important => "note",
        BlockQuoteKind::Warning | BlockQuoteKind::Caution => "warning",
    }
}

/// Maps a fence info word to a name the Confluence code macro knows.
/// Unknown names pass through; characters outside `[a-z0-9+#-]` are
/// dropped.
fn confluence_language(info: &str) -> Option<String> {
    let lower = info.to_ascii_lowercase();
    let mapped = match lower.as_str() {
        "js" | "jsx" | "mjs" | "cjs" => "javascript",
        "ts" | "tsx" => "typescript",
        "sh" | "shell" | "zsh" | "console" => "bash",
        "py" => "python",
        "rb" => "ruby",
        "rs" => "rust",
        "yml" => "yaml",
        "ps1" | "pwsh" => "powershell",
        "cs" | "c#" => "csharp",
        "c++" => "cpp",
        "kt" => "kotlin",
        "md" => "markdown",
        "html" | "xhtml" => "xml",
        other => other,
    };
    let clean: String = mapped
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '#' | '-'))
        .collect();
    (!clean.is_empty()).then_some(clean)
}

/// Wraps code in CDATA. A `]]>` in the code would end the section early, so
/// it is split across two sections.
fn cdata(code: &str) -> String {
    let clean: String = code.chars().filter(|&c| is_xml_char(c)).collect();
    format!("<![CDATA[{}]]>", clean.replace("]]>", "]]]]><![CDATA[>"))
}

/// Escapes text for XHTML content or a double-quoted attribute, dropping
/// characters XML 1.0 does not allow.
pub(crate) fn escape_into(out: &mut String, value: &str, attribute: bool) {
    for c in value.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if attribute => out.push_str("&quot;"),
            c if is_xml_char(c) => out.push(c),
            _ => {}
        }
    }
}

/// Escapes text for XHTML content or a double-quoted attribute value.
pub fn escape_xml(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    escape_into(&mut out, value, true);
    out
}

fn is_xml_char(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\r')
        || matches!(c as u32, 0x20..=0xD7FF | 0xE000..=0xFFFD | 0x10000..=0x10FFFF)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn storage(markdown: &str) -> String {
        markdown_to_storage(markdown)
    }

    #[test]
    fn escapes_text_and_attributes() {
        assert_eq!(
            storage("Tom & Jerry <script>alert(\"x\")</script>"),
            "<p>Tom &amp; Jerry &lt;script&gt;alert(\"x\")&lt;/script&gt;</p>"
        );
        assert_eq!(
            storage("[q](https://e.com/?a=1&b=\"2\")"),
            "<p><a href=\"https://e.com/?a=1&amp;b=&quot;2&quot;\">q</a></p>"
        );
        assert_eq!(escape_xml("a\u{1}b\"c"), "ab&quot;c");
    }

    #[test]
    fn headings_paragraphs_and_inline_styles() {
        assert_eq!(
            storage("# Title\n\nSome *em*, **strong**, ~~old~~ and `a<b`.\nNext line  \nbroken"),
            "<h1>Title</h1><p>Some <em>em</em>, <strong>strong</strong>, \
             <span style=\"text-decoration: line-through;\">old</span> and <code>a&lt;b</code>. \
             Next line<br />broken</p>"
        );
    }

    #[test]
    fn code_blocks_use_the_code_macro() {
        assert_eq!(
            storage("```ts\nconst a = x[y[0]]>1 && b;\n```"),
            "<ac:structured-macro ac:name=\"code\">\
             <ac:parameter ac:name=\"language\">typescript</ac:parameter>\
             <ac:plain-text-body><![CDATA[const a = x[y[0]]]]><![CDATA[>1 && b;]]></ac:plain-text-body>\
             </ac:structured-macro>"
        );
        assert_eq!(
            storage("    plain <code>\n"),
            "<ac:structured-macro ac:name=\"code\">\
             <ac:plain-text-body><![CDATA[plain <code>]]></ac:plain-text-body>\
             </ac:structured-macro>"
        );
        assert_eq!(
            storage("```\"><script>\nx\n```"),
            "<ac:structured-macro ac:name=\"code\">\
             <ac:parameter ac:name=\"language\">script</ac:parameter>\
             <ac:plain-text-body><![CDATA[x]]></ac:plain-text-body>\
             </ac:structured-macro>"
        );
    }

    #[test]
    fn nested_lists_with_start_numbers() {
        assert_eq!(
            storage("- a\n- b\n  1. one\n  2. two\n\n5. five\n6. six"),
            "<ul><li>a</li><li>b<ol><li>one</li><li>two</li></ol></li></ul>\
             <ol start=\"5\"><li>five</li><li>six</li></ol>"
        );
    }

    #[test]
    fn tables() {
        assert_eq!(
            storage("| Step | Result |\n|---|---|\n| Log in | **ok** |\n| Pay | |"),
            "<table><tbody><tr><th>Step</th><th>Result</th></tr>\
             <tr><td>Log in</td><td><strong>ok</strong></td></tr>\
             <tr><td>Pay</td><td></td></tr></tbody></table>"
        );
    }

    #[test]
    fn alerts_become_panels_and_quotes_stay_quotes() {
        assert_eq!(
            storage("> [!NOTE]\n> Read me\n\n> [!WARNING]\n> Careful\n\n> plain quote"),
            "<ac:structured-macro ac:name=\"info\"><ac:rich-text-body><p>Read me</p></ac:rich-text-body></ac:structured-macro>\
             <ac:structured-macro ac:name=\"warning\"><ac:rich-text-body><p>Careful</p></ac:rich-text-body></ac:structured-macro>\
             <blockquote><p>plain quote</p></blockquote>"
        );
    }

    #[test]
    fn links_images_and_unsafe_urls() {
        assert_eq!(
            storage(
                "[ok](https://e.com) [bad](javascript:alert(1)) ![shot](https://e.com/a.png) ![local](a.png)"
            ),
            "<p><a href=\"https://e.com\">ok</a> bad \
             <ac:image ac:alt=\"shot\"><ri:url ri:value=\"https://e.com/a.png\" /></ac:image> local</p>"
        );
    }

    #[test]
    fn rules_tasks_and_raw_html() {
        assert_eq!(
            storage("---\n\n- [ ] todo\n- [x] done\n\n<div>raw</div>\n\na<br>b"),
            "<hr /><ul><li>☐ todo</li><li>☑ done</li></ul>\
             <p>&lt;div&gt;raw&lt;/div&gt;</p><p>a<br />b</p>"
        );
    }

    #[test]
    fn never_panics_on_odd_input() {
        for input in [
            "",
            "*",
            "```",
            "> [!NOTE]",
            "|a|\n|-|",
            "- \n  - \n    - x",
            "[a](",
            "![](x)",
            "\u{0}",
            "~~~\n]]>",
            "<br/>",
            "![a ![b](c)](d)",
        ] {
            let _ = storage(input);
        }
        assert_eq!(storage("```\n]]>\n```").matches("CDATA").count(), 2);
    }
}
