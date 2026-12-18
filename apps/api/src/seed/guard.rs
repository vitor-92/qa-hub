//! Keeps the seed away from databases that are not obviously local.
//!
//! The seed creates accounts with a published password, so running it against
//! a shared or production database would be a security incident. It runs
//! without questions only when `DATABASE_URL` points at this machine or
//! `QA_HUB_ALLOW_SEED=true` is set, and never when the environment or the
//! database name looks like production. `--force` overrides every check.

/// Everything the decision depends on, read from the environment and the
/// command line by the caller.
#[derive(Debug, Clone, Copy, Default)]
pub struct GuardInput<'a> {
    pub database_url: &'a str,
    /// `APP_ENV`.
    pub app_env: Option<&'a str>,
    /// `QA_HUB_ALLOW_SEED`.
    pub allow_seed: Option<&'a str>,
    /// `--force` was passed.
    pub force: bool,
}

/// `Ok` when the seed may run, otherwise the reason it may not.
pub fn check(input: GuardInput<'_>) -> Result<(), String> {
    if input.force {
        return Ok(());
    }

    if let Some(env) = input.app_env
        && looks_like_production(env)
    {
        return Err(format!("APP_ENV is {env:?}, which looks like production"));
    }

    let target = DatabaseTarget::parse(input.database_url);
    if looks_like_production(&target.database) {
        return Err(format!(
            "the database name {:?} looks like production",
            target.database
        ));
    }

    let allowed = input
        .allow_seed
        .is_some_and(|value| matches!(value.trim().to_ascii_lowercase().as_str(), "true" | "1"));
    if target.is_loopback() || allowed {
        return Ok(());
    }

    Err(format!(
        "DATABASE_URL points at {:?}, which is not this machine; set QA_HUB_ALLOW_SEED=true \
         for a disposable remote database",
        target.host
    ))
}

fn looks_like_production(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.contains("prod") || name == "live"
}

/// Host and database name of a `postgres://` URL. Parsed by hand because the
/// guard only needs these two parts, and a URL it cannot read is treated as
/// remote, which is the safe side.
#[derive(Debug, PartialEq, Eq)]
struct DatabaseTarget {
    host: String,
    database: String,
}

impl DatabaseTarget {
    fn parse(url: &str) -> Self {
        let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
        let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
        let host_port = authority
            .rsplit_once('@')
            .map_or(authority, |(_, host)| host);
        let host = if let Some(bracketed) = host_port.strip_prefix('[') {
            bracketed.split(']').next().unwrap_or_default()
        } else {
            host_port.split(':').next().unwrap_or_default()
        };
        let database = path.split('?').next().unwrap_or_default();

        Self {
            host: host.to_ascii_lowercase(),
            database: database.to_owned(),
        }
    }

    fn is_loopback(&self) -> bool {
        matches!(self.host.as_str(), "127.0.0.1" | "localhost" | "::1")
    }
}

#[cfg(test)]
mod tests {
    use super::{DatabaseTarget, GuardInput, check};

    fn input(database_url: &str) -> GuardInput<'_> {
        GuardInput {
            database_url,
            ..GuardInput::default()
        }
    }

    #[test]
    fn parses_host_and_database_with_credentials_port_and_query() {
        assert_eq!(
            DatabaseTarget::parse("postgres://qahub:p%40ss@127.0.0.1:5442/qahub?sslmode=disable"),
            DatabaseTarget {
                host: "127.0.0.1".into(),
                database: "qahub".into()
            }
        );
        assert_eq!(
            DatabaseTarget::parse("postgresql://u@[::1]:5432/dev").host,
            "::1"
        );
    }

    #[test]
    fn allows_local_databases() {
        for url in [
            "postgres://qahub:qahub@127.0.0.1:5442/qahub",
            "postgres://qahub:qahub@localhost/qahub",
            "postgres://qahub@[::1]:5442/qahub",
        ] {
            assert_eq!(check(input(url)), Ok(()), "{url}");
        }
    }

    #[test]
    fn refuses_a_remote_database_unless_allowed_or_forced() {
        let url = "postgres://qahub:secret@db.internal:5432/qahub";
        assert!(check(input(url)).is_err());
        assert_eq!(
            check(GuardInput {
                allow_seed: Some("true"),
                ..input(url)
            }),
            Ok(())
        );
        assert_eq!(
            check(GuardInput {
                force: true,
                ..input(url)
            }),
            Ok(())
        );
        assert!(
            check(GuardInput {
                allow_seed: Some("no"),
                ..input(url)
            })
            .is_err()
        );
    }

    #[test]
    fn refuses_anything_that_looks_like_production_even_locally() {
        let local = "postgres://qahub:qahub@127.0.0.1:5442/qahub";
        assert!(
            check(GuardInput {
                app_env: Some("production"),
                ..input(local)
            })
            .is_err()
        );
        assert!(check(input("postgres://qahub@127.0.0.1/qahub_prod")).is_err());
        assert!(
            check(GuardInput {
                app_env: Some("production"),
                allow_seed: Some("true"),
                ..input(local)
            })
            .is_err()
        );
        assert_eq!(
            check(GuardInput {
                app_env: Some("production"),
                force: true,
                ..input(local)
            }),
            Ok(())
        );
    }

    #[test]
    fn an_unreadable_url_counts_as_remote() {
        assert!(check(input("not a url")).is_err());
    }
}
