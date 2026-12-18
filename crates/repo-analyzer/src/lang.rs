//! Language detection by file extension, and rough line counts.

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Language {
    JavaScript,
    TypeScript,
    Python,
    Go,
    Rust,
    Java,
    Kotlin,
    Scala,
    Groovy,
    CSharp,
    FSharp,
    Ruby,
    Php,
    Swift,
    C,
    Cpp,
    Dart,
    Elixir,
    Lua,
    Shell,
    PowerShell,
    Sql,
    Html,
    Css,
    Vue,
    Svelte,
}

/// How a language writes comments, for the code-line count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommentStyle {
    /// `//` and `/* */`.
    CLike,
    /// `#`.
    Hash,
    /// `--`.
    DashDash,
    /// `<!-- -->`, and `//` `/* */` inside scripts and styles.
    Markup,
}

impl Language {
    pub fn from_path(path: &str) -> Option<Self> {
        let name = path.rsplit('/').next().unwrap_or(path);
        if name.ends_with(".d.ts") {
            // Declarations, not code under test.
            return None;
        }
        let ext = name.rsplit_once('.')?.1.to_ascii_lowercase();
        let lang = match ext.as_str() {
            "js" | "mjs" | "cjs" | "jsx" => Self::JavaScript,
            "ts" | "mts" | "cts" | "tsx" => Self::TypeScript,
            "py" => Self::Python,
            "go" => Self::Go,
            "rs" => Self::Rust,
            "java" => Self::Java,
            "kt" | "kts" => Self::Kotlin,
            "scala" | "sc" => Self::Scala,
            "groovy" => Self::Groovy,
            "cs" => Self::CSharp,
            "fs" | "fsx" => Self::FSharp,
            "rb" => Self::Ruby,
            "php" => Self::Php,
            "swift" => Self::Swift,
            "c" | "h" => Self::C,
            "cc" | "cpp" | "cxx" | "hpp" | "hh" | "hxx" => Self::Cpp,
            "dart" => Self::Dart,
            "ex" | "exs" => Self::Elixir,
            "lua" => Self::Lua,
            "sh" | "bash" | "zsh" => Self::Shell,
            "ps1" | "psm1" => Self::PowerShell,
            "sql" => Self::Sql,
            "html" | "htm" => Self::Html,
            "css" | "scss" | "sass" | "less" => Self::Css,
            "vue" => Self::Vue,
            "svelte" => Self::Svelte,
            _ => return None,
        };
        Some(lang)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::JavaScript => "JavaScript",
            Self::TypeScript => "TypeScript",
            Self::Python => "Python",
            Self::Go => "Go",
            Self::Rust => "Rust",
            Self::Java => "Java",
            Self::Kotlin => "Kotlin",
            Self::Scala => "Scala",
            Self::Groovy => "Groovy",
            Self::CSharp => "C#",
            Self::FSharp => "F#",
            Self::Ruby => "Ruby",
            Self::Php => "PHP",
            Self::Swift => "Swift",
            Self::C => "C",
            Self::Cpp => "C++",
            Self::Dart => "Dart",
            Self::Elixir => "Elixir",
            Self::Lua => "Lua",
            Self::Shell => "Shell",
            Self::PowerShell => "PowerShell",
            Self::Sql => "SQL",
            Self::Html => "HTML",
            Self::Css => "CSS",
            Self::Vue => "Vue",
            Self::Svelte => "Svelte",
        }
    }

    pub fn comment_style(self) -> CommentStyle {
        match self {
            Self::Python | Self::Ruby | Self::Shell | Self::PowerShell | Self::Elixir => {
                CommentStyle::Hash
            }
            Self::Sql | Self::Lua => CommentStyle::DashDash,
            Self::Html | Self::Vue | Self::Svelte => CommentStyle::Markup,
            _ => CommentStyle::CLike,
        }
    }

    /// Languages whose modules are worth mapping to tests. Markup, styles,
    /// SQL and shell scripts are counted but not expected to have unit tests.
    pub fn is_testable_source(self) -> bool {
        !matches!(
            self,
            Self::Html | Self::Css | Self::Sql | Self::Shell | Self::PowerShell
        )
    }

    /// JavaScript and TypeScript share conventions and tooling.
    pub fn is_js_family(self) -> bool {
        matches!(self, Self::JavaScript | Self::TypeScript)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LineCount {
    pub lines: usize,
    pub code: usize,
}

/// Counts lines, and lines that hold more than whitespace and comments.
///
/// Block comments are tracked across lines; a comment opener inside a string
/// literal fools it. Python docstrings count as code. That is close enough for
/// a size ranking.
pub fn count_lines(text: &str, style: CommentStyle) -> LineCount {
    let mut count = LineCount::default();
    let mut in_block = false;
    for raw in text.lines() {
        count.lines += 1;
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let has_code = match style {
            CommentStyle::Hash => !line.starts_with('#'),
            CommentStyle::DashDash => !line.starts_with("--"),
            CommentStyle::CLike => block_aware(line, &mut in_block, "/*", "*/", Some("//")),
            CommentStyle::Markup => {
                if line.starts_with("//") {
                    false
                } else {
                    block_aware(line, &mut in_block, "<!--", "-->", None)
                }
            }
        };
        if has_code {
            count.code += 1;
        }
    }
    count
}

/// Returns whether `line` has code outside comments, updating the
/// block-comment state.
fn block_aware(
    mut line: &str,
    in_block: &mut bool,
    open: &str,
    close: &str,
    line_comment: Option<&str>,
) -> bool {
    let mut has_code = false;
    loop {
        if *in_block {
            match line.find(close) {
                Some(end) => {
                    *in_block = false;
                    line = line[end + close.len()..].trim_start();
                }
                None => return has_code,
            }
        }
        if line.is_empty() {
            return has_code;
        }
        if let Some(lc) = line_comment
            && line.starts_with(lc)
        {
            return has_code;
        }
        match line.find(open) {
            Some(0) => {
                *in_block = true;
                line = &line[open.len()..];
            }
            Some(start) => {
                has_code = true;
                *in_block = true;
                line = &line[start + open.len()..];
            }
            None => return true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_by_extension() {
        assert_eq!(
            Language::from_path("src/a.test.ts"),
            Some(Language::TypeScript)
        );
        assert_eq!(Language::from_path("src/A.java"), Some(Language::Java));
        assert_eq!(Language::from_path("types/x.d.ts"), None);
        assert_eq!(Language::from_path("README.md"), None);
        assert_eq!(Language::from_path("Makefile"), None);
    }

    #[test]
    fn counts_code_lines_around_comments() {
        let text = "// header\n/* a\n b */\nlet x = 1; // trailing\n\n/* c */ let y = 2;\n";
        let c = count_lines(text, CommentStyle::CLike);
        assert_eq!(c.lines, 6);
        assert_eq!(c.code, 2);

        let py = "# c\nx = 1\n\n  # indented\ny = 2\n";
        assert_eq!(count_lines(py, CommentStyle::Hash).code, 2);
    }
}
