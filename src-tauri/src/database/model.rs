use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

pub type DbResult<T> = Result<T, String>;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Engine {
    Postgresql,
    Mysql,
    Mariadb,
    Sqlite,
    Sqlserver,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum TlsMode {
    #[default]
    Verify,
    Require,
    Disable,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Environment {
    Development,
    Testing,
    Staging,
    Production,
    Other,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    pub engine: Engine,
    #[serde(default)]
    pub host: String,
    pub port: Option<u16>,
    #[serde(default)]
    pub database: String,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub file_path: String,
    #[serde(default)]
    pub tls: TlsMode,
}

impl Config {
    pub fn same_endpoint(&self, previous: &Self) -> bool {
        self.engine == previous.engine
            && self.host == previous.host
            && self.port == previous.port
            && self.username == previous.username
            && self.tls == previous.tls
    }

    pub fn validate(&self) -> DbResult<()> {
        if self.engine == Engine::Sqlite {
            return if self.file_path.trim().is_empty() {
                Err("Choose an existing SQLite database file.".into())
            } else {
                Ok(())
            };
        }
        if self.host.trim().is_empty()
            || self.host.contains(['/', '@', '?', '#', '\\'])
            || self.host.chars().any(char::is_whitespace)
        {
            return Err("Enter a hostname or IP address.".into());
        }
        if self.port == Some(0) || self.username.trim().is_empty() {
            return Err("Enter a valid port and a database username.".into());
        }
        Ok(())
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub environment: Environment,
    pub config: Config,
    pub created_at: String,
    pub last_used_at: Option<String>,
    pub has_saved_password: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileInput {
    pub id: Option<String>,
    pub name: String,
    pub environment: Environment,
    pub config: Config,
    pub password: Option<String>,
    pub remember_password: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TestInput {
    pub id: Option<String>,
    pub config: Config,
    pub password: Option<String>,
}

#[derive(Clone)]
pub struct Target {
    pub config: Config,
    pub password: Zeroizing<String>,
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueryOutput {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<Option<String>>>,
    pub affected_rows: u64,
    pub elapsed_ms: u64,
    pub truncated: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueryInput {
    pub id: String,
    pub operation_id: String,
    pub database: Option<String>,
    pub schema: Option<String>,
    pub sql: String,
    #[serde(default)]
    pub explain: bool,
}

#[derive(Serialize)]
pub struct DatabaseObject {
    pub schema: String,
    pub name: String,
    pub kind: String,
}

#[derive(Serialize)]
pub struct Catalog {
    pub schemas: Vec<String>,
    pub objects: Vec<DatabaseObject>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewInput {
    pub id: String,
    pub database: Option<String>,
    pub schema: String,
    pub table: String,
}
