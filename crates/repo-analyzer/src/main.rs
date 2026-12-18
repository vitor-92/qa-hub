//! `qa-analyze`: a thin command line over the library.
//!
//! Exit codes: 0 success, 1 analysis failure, 2 usage error.

use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

use qa_hub_repo_analyzer::{CoverageFormat, Options, analyze, render_summary};

const USAGE: &str = "\
Usage: qa-analyze <dir> [options]

Static inventory of a repository's tests. Reads files only; never runs
anything from the repository.

Options:
  --json                     Print one JSON document (schemaVersion 1)
  --compact                  With --json, print it on one line
  --coverage <file>          Parse this coverage report too (repeatable)
  --coverage-format <fmt>    Format of the preceding --coverage: lcov,
                             cobertura, jacoco, go, istanbul-summary,
                             istanbul-final (default: guessed)
  --no-coverage-discovery    Do not look for coverage reports in the tree
  --max-untested <n>         Longest list of likely untested modules (50)
  --max-file-size <bytes>    Skip larger files (1048576)
  -h, --help                 Show this help
  -V, --version              Show the version
";

struct Args {
    root: PathBuf,
    json: bool,
    compact: bool,
    options: Options,
}

enum Parsed {
    Run(Box<Args>),
    Exit(String),
}

fn parse_args(mut args: impl Iterator<Item = String>) -> Result<Parsed, String> {
    let mut root: Option<PathBuf> = None;
    let mut json = false;
    let mut compact = false;
    let mut options = Options::default();

    while let Some(arg) = args.next() {
        let mut value = |name: &str| args.next().ok_or_else(|| format!("{name} needs a value"));
        match arg.as_str() {
            "-h" | "--help" => return Ok(Parsed::Exit(USAGE.to_string())),
            "-V" | "--version" => {
                return Ok(Parsed::Exit(format!(
                    "qa-analyze {}\n",
                    env!("CARGO_PKG_VERSION")
                )));
            }
            "--json" => json = true,
            "--compact" => compact = true,
            "--no-coverage-discovery" => options.discover_coverage = false,
            "--coverage" => options
                .coverage_files
                .push((PathBuf::from(value("--coverage")?), None)),
            "--coverage-format" => {
                let name = value("--coverage-format")?;
                let format = CoverageFormat::from_name(&name)
                    .ok_or_else(|| format!("unknown coverage format: {name}"))?;
                let last = options
                    .coverage_files
                    .last_mut()
                    .ok_or("--coverage-format must follow --coverage")?;
                last.1 = Some(format);
            }
            "--max-untested" => {
                let raw = value("--max-untested")?;
                options.max_untested = raw
                    .parse()
                    .map_err(|_| format!("--max-untested: not a number: {raw}"))?;
            }
            "--max-file-size" => {
                let raw = value("--max-file-size")?;
                options.max_file_size = raw
                    .parse()
                    .map_err(|_| format!("--max-file-size: not a number: {raw}"))?;
            }
            flag if flag.starts_with('-') && flag != "-" => {
                return Err(format!("unknown option: {flag}"));
            }
            path => {
                if root.is_some() {
                    return Err(format!("unexpected argument: {path}"));
                }
                root = Some(PathBuf::from(path));
            }
        }
    }
    let root = root.ok_or("missing <dir>")?;
    Ok(Parsed::Run(Box::new(Args {
        root,
        json,
        compact,
        options,
    })))
}

fn main() -> ExitCode {
    let args = match parse_args(std::env::args().skip(1)) {
        Ok(Parsed::Run(args)) => args,
        Ok(Parsed::Exit(text)) => {
            print!("{text}");
            return ExitCode::SUCCESS;
        }
        Err(message) => {
            eprintln!("qa-analyze: {message}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };

    let report = match analyze(&args.root, &args.options) {
        Ok(report) => report,
        Err(err) => {
            eprintln!("qa-analyze: {err}");
            return ExitCode::from(1);
        }
    };

    let output = if args.json {
        let rendered = if args.compact {
            serde_json::to_string(&report)
        } else {
            serde_json::to_string_pretty(&report)
        };
        match rendered {
            Ok(text) => text + "\n",
            Err(err) => {
                eprintln!("qa-analyze: {err}");
                return ExitCode::from(1);
            }
        }
    } else {
        render_summary(&report)
    };

    let mut stdout = std::io::stdout().lock();
    match stdout
        .write_all(output.as_bytes())
        .and_then(|()| stdout.flush())
    {
        Ok(()) => ExitCode::SUCCESS,
        // A closed pipe (`| head`) is not a failure of the analysis.
        Err(err) if err.kind() == std::io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("qa-analyze: {err}");
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Parsed, String> {
        parse_args(args.iter().map(|s| s.to_string()))
    }

    #[test]
    fn parses_options() {
        let Ok(Parsed::Run(args)) = parse(&[
            "repo",
            "--json",
            "--coverage",
            "c.xml",
            "--coverage-format",
            "jacoco",
        ]) else {
            panic!("expected a run");
        };
        assert!(args.json);
        assert_eq!(
            args.options.coverage_files[0].1,
            Some(CoverageFormat::Jacoco)
        );
    }

    #[test]
    fn rejects_bad_usage() {
        assert!(parse(&[]).is_err());
        assert!(parse(&["a", "b"]).is_err());
        assert!(parse(&["a", "--nope"]).is_err());
        assert!(parse(&["a", "--coverage-format", "lcov"]).is_err());
        assert!(parse(&["a", "--max-untested"]).is_err());
    }
}
