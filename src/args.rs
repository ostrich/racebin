use clap::Parser;
use std::net::IpAddr;
use std::sync::LazyLock;

pub static ARGS: LazyLock<Args> = LazyLock::new(|| {
    #[cfg(test)]
    {
        Args::parse_from(["racebin"])
    }
    #[cfg(not(test))]
    {
        Args::parse()
    }
});

#[derive(Parser, Debug, Clone)]
#[command(author, version, about, long_about = None)]
pub struct Args {
    #[arg(short, long, env = "RACEBIN_PORT", default_value_t = 7042)]
    pub port: u16,

    #[arg(short, long, env = "RACEBIN_BIND", default_value_t = IpAddr::from([0, 0, 0, 0]))]
    pub bind: IpAddr,

    #[arg(short, long, env = "RACEBIN_THREADS", default_value_t = 2)]
    pub threads: u8,

    #[arg(long, env = "RACEBIN_DATA_DIR", default_value = "racebin_data")]
    pub data_dir: String,

    #[arg(long, env = "RACEBIN_DATABASE_URL")]
    pub database_url: Option<String>,

    #[arg(long, env = "RACEBIN_PUBLIC_URL")]
    pub public_url: Option<url::Url>,

    #[arg(long, env = "RACEBIN_TRUSTED_PROXIES", value_delimiter = ',')]
    pub trusted_proxies: Vec<IpAddr>,

    #[arg(long = "site-name", env = "RACEBIN_SITE_NAME")]
    pub site_name: Option<String>,

    #[arg(long = "plain-home", env = "RACEBIN_PLAIN_HOME")]
    pub plain_home: bool,

    #[arg(
        long = "attachments",
        env = "RACEBIN_ATTACHMENTS",
        default_value_t = true,
        action = clap::ArgAction::Set
    )]
    pub attachments_enabled: bool,

    #[arg(
        long = "max-attachment-size-mb",
        env = "RACEBIN_MAX_ATTACHMENT_SIZE_MB",
        default_value_t = 2048
    )]
    pub max_attachment_size_mb: usize,

    #[arg(long = "qr-codes", env = "RACEBIN_QR_CODES")]
    pub qr_codes: bool,

    #[arg(long, env = "RACEBIN_INSECURE_COOKIE")]
    pub insecure_cookie: bool,
}

impl Args {
    pub fn effective_database_url(&self) -> String {
        self.database_url.clone().unwrap_or_else(|| {
            format!(
                "sqlite://{}?mode=rwc",
                std::path::Path::new(&self.data_dir)
                    .join("database.sqlite")
                    .to_string_lossy()
            )
        })
    }

    pub fn attachment_size_limit_bytes(&self) -> Result<usize, &'static str> {
        let bytes = self
            .max_attachment_size_mb
            .checked_mul(1024 * 1024)
            .ok_or("--max-attachment-size-mb is too large")?;
        i64::try_from(bytes)
            .map(|_| bytes)
            .map_err(|_| "--max-attachment-size-mb exceeds the database size range")
    }
}

#[cfg(test)]
mod tests {
    use super::Args;
    use clap::{CommandFactory, Parser};

    #[test]
    fn setup_options_and_example_configuration_match_clap() {
        let setup = include_str!("../docs/setup.md");
        let config = include_str!("../packaging/racebin.conf.example");
        let mut command = Args::command();
        command.build();
        let mut documented = std::collections::BTreeSet::new();
        for row in setup.lines().filter(|line| line.starts_with("| `--")) {
            let columns: Vec<_> = row.split('|').map(|s| s.trim().trim_matches('`')).collect();
            let flag = columns[1].strip_prefix("--").unwrap();
            let arg = command
                .get_arguments()
                .find(|arg| arg.get_long() == Some(flag))
                .unwrap_or_else(|| panic!("Unknown option in docs/setup.md: --{flag}"));
            assert_eq!(arg.get_env().unwrap(), columns[2], "--{flag}");
            assert!(documented.insert(columns[2]), "Duplicate option --{flag}");
            if let Some(default) = arg.get_default_values().first() {
                assert_eq!(default, columns[3], "Incorrect default for --{flag}");
            } else if flag != "database-url" {
                assert_eq!(columns[3], "unset", "--{flag}");
            }
        }
        for arg in command
            .get_arguments()
            .filter(|arg| arg.get_env().is_some())
        {
            let name = arg.get_env().unwrap().to_str().unwrap();
            if !documented.contains(name) {
                let flag = arg.get_long().unwrap();
                assert!(
                    matches!(
                        flag,
                        "site-name" | "plain-home" | "attachments" | "qr-codes"
                    ) && setup.contains(&format!("`--{flag}`")),
                    "Undocumented option: --{flag}"
                );
            }
        }
        for line in config.lines().chain(setup.lines()) {
            let line = line.trim_start_matches(['#', ' ']);
            if let Some((name, _)) = line.split_once('=') {
                if name.starts_with("RACEBIN_") {
                    assert!(
                        documented.contains(name),
                        "Unknown configuration key: {name}"
                    );
                }
            }
        }
    }

    #[test]
    fn plain_home_is_opt_in() {
        assert!(!Args::parse_from(["racebin"]).plain_home);
        assert!(Args::parse_from(["racebin", "--plain-home"]).plain_home);
    }

    #[test]
    fn attachments_use_a_positive_boolean_option() {
        assert!(Args::parse_from(["racebin"]).attachments_enabled);
        assert!(Args::parse_from(["racebin", "--attachments", "true"]).attachments_enabled);
        assert!(!Args::parse_from(["racebin", "--attachments", "false"]).attachments_enabled);
        assert!(Args::try_parse_from(["racebin", "--disable-attachments"]).is_err());
    }

    #[test]
    fn trusted_proxies_are_explicit() {
        let defaults = Args::parse_from(["racebin"]);
        assert!(defaults.trusted_proxies.is_empty());
        let configured = Args::parse_from(["racebin", "--trusted-proxies", "127.0.0.1,10.0.0.1"]);
        assert_eq!(configured.trusted_proxies.len(), 2);
    }

    #[test]
    fn attachment_limit_must_fit_the_database_representation() {
        let mut arguments = Args::parse_from(["racebin"]);
        assert_eq!(
            arguments.attachment_size_limit_bytes().unwrap(),
            2048 * 1024 * 1024
        );
        arguments.max_attachment_size_mb = usize::MAX;
        assert!(arguments.attachment_size_limit_bytes().is_err());
    }
}
