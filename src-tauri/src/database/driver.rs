use super::model::{Catalog, DatabaseObject, DbResult, Engine, QueryOutput, SslMode, Target};
use futures_util::TryStreamExt;
use sqlx::{
    Column, ConnectOptions, Either, Row, TypeInfo, ValueRef,
    mysql::{MySqlConnectOptions, MySqlConnection, MySqlRow, MySqlSslMode},
    postgres::{PgConnectOptions, PgConnection, PgRow, PgSslMode},
    sqlite::{SqliteConnectOptions, SqliteRow},
};
use std::time::{Duration, Instant};
use tiberius::{AuthMethod, Client, ColumnData, EncryptionLevel, FromSqlOwned, QueryItem};
use tokio::net::TcpStream;
use tokio_util::compat::{Compat, TokioAsyncWriteCompatExt};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(12);
#[allow(dead_code)]
pub const QUERY_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_CELL_BYTES: usize = 16 * 1024;
const MAX_RESULT_BYTES: usize = 4 * 1024 * 1024;
const MAX_RESULT_CELLS: usize = 20_000;

enum Session {
    Postgres(PgConnection),
    Mysql(MySqlConnection),
    Sqlite(sqlx::SqliteConnection),
    SqlServer(Client<Compat<TcpStream>>),
}

async fn connect(target: &Target) -> DbResult<Session> {
    tokio::time::timeout(CONNECT_TIMEOUT, connect_inner(target))
        .await
        .map_err(|_| {
            "The connection timed out. Check the host, port and network access.".to_string()
        })?
}

async fn connect_inner(target: &Target) -> DbResult<Session> {
    let config = &target.config;
    let host = config.host.trim_start_matches('[').trim_end_matches(']');
    match config.engine {
        Engine::Postgresql => {
            let statement_timeout = config.query_timeout_ms.to_string();
            let mut options = PgConnectOptions::new()
                .host(host)
                .port(config.effective_port().unwrap_or(5432))
                .username(&config.username)
                .password(&target.password)
                .ssl_mode(match config.ssl_mode {
                    SslMode::Disable => PgSslMode::Disable,
                    SslMode::Prefer => PgSslMode::Prefer,
                    SslMode::Require => PgSslMode::Require,
                    SslMode::VerifyCa => PgSslMode::VerifyCa,
                    SslMode::VerifyFull => PgSslMode::VerifyFull,
                })
                .options([("statement_timeout", statement_timeout.as_str())])
                .disable_statement_logging();
            if !config.database.is_empty() {
                options = options.database(&config.database);
            }
            options
                .connect()
                .await
                .map(Session::Postgres)
                .map_err(connect_error)
        }
        Engine::Mysql | Engine::Mariadb => {
            let mut options = MySqlConnectOptions::new()
                .host(host)
                .port(config.effective_port().unwrap_or(3306))
                .username(&config.username)
                .password(&target.password)
                .ssl_mode(match config.ssl_mode {
                    SslMode::Disable => MySqlSslMode::Disabled,
                    SslMode::Prefer => MySqlSslMode::Preferred,
                    SslMode::Require => MySqlSslMode::Required,
                    SslMode::VerifyCa | SslMode::VerifyFull => MySqlSslMode::VerifyIdentity,
                })
                .disable_statement_logging();
            if !config.database.is_empty() {
                options = options.database(&config.database);
            }
            options
                .connect()
                .await
                .map(Session::Mysql)
                .map_err(connect_error)
        }
        Engine::Sqlite => SqliteConnectOptions::new()
            .filename(&config.file_path)
            .busy_timeout(Duration::from_secs(5))
            .disable_statement_logging()
            .connect()
            .await
            .map(Session::Sqlite)
            .map_err(|_| {
                "SQLite could not open the database file. Check its path and permissions.".into()
            }),
        Engine::Sqlserver => {
            let mut options = tiberius::Config::new();
            options.host(host);
            options.port(config.effective_port().unwrap_or(1433));
            options.application_name("RowBeacon");
            options.authentication(AuthMethod::sql_server(
                &config.username,
                target.password.as_str(),
            ));
            if !config.database.is_empty() {
                options.database(&config.database);
            }
            match config.ssl_mode {
                SslMode::VerifyFull | SslMode::VerifyCa => {
                    options.encryption(EncryptionLevel::Required)
                }
                SslMode::Prefer | SslMode::Require => {
                    options.encryption(EncryptionLevel::Required);
                    options.trust_cert();
                }
                SslMode::Disable => options.encryption(EncryptionLevel::NotSupported),
            }
            let tcp = TcpStream::connect((host, config.effective_port().unwrap_or(1433)))
                .await
                .map_err(
                    |_| "Could not reach SQL Server. Check the host, port and network access.",
                )?;
            tcp.set_nodelay(true)
                .map_err(|_| "Could not configure the network connection.")?;
            Client::connect(options, tcp.compat_write())
                .await
                .map(Session::SqlServer)
                .map_err(tds_error)
        }
    }
}

fn connect_error(error: sqlx::Error) -> String {
    match error {
        sqlx::Error::Tls(_) => {
            "TLS verification failed. Check the certificate, hostname and TLS settings.".into()
        }
        sqlx::Error::Database(error) => {
            let code = error.code();
            match code.as_deref() {
                Some("28P01" | "28000") => {
                    "Authentication failed. Check the username and password.".into()
                }
                Some("3D000" | "42000") => {
                    "Could not open the selected database. Check its name and your permissions."
                        .into()
                }
                _ => safe_code("The server rejected the connection", code.as_deref()),
            }
        }
        _ => "Could not reach the database. Check the host, port and network access.".into(),
    }
}

fn safe_code(message: &str, code: Option<&str>) -> String {
    match code.filter(|code| {
        !code.is_empty() && code.len() <= 10 && code.bytes().all(|ch| ch.is_ascii_alphanumeric())
    }) {
        Some(code) => format!("{message} (code {code})."),
        None => format!("{message}."),
    }
}

fn query_error(error: sqlx::Error) -> String {
    match error {
        sqlx::Error::Database(error) => {
            let code = error.code();
            let message = match code.as_deref() {
                Some("42601" | "42000") => "Check the SQL syntax and database permissions",
                Some("42P01" | "42S02") => "The referenced table or view does not exist",
                Some("42501") => "The database account does not have permission",
                Some("57014") => "The database cancelled the query",
                _ => "The database could not execute this statement",
            };
            safe_code(message, code.as_deref())
        }
        _ => "The query could not be completed.".into(),
    }
}

fn tds_error(error: tiberius::error::Error) -> String {
    match error {
        tiberius::error::Error::Tls(_) => {
            "TLS verification failed. Check the certificate, hostname and TLS settings.".into()
        }
        _ => match error.code() {
            Some(18456) => {
                "Authentication failed. Check the SQL Server username and password.".into()
            }
            Some(4060) => {
                "Could not open the selected database. Check its name and your permissions.".into()
            }
            Some(code) => format!("SQL Server rejected the operation (code {code})."),
            None => "SQL Server could not complete the operation.".into(),
        },
    }
}

fn text(value: &str) -> String {
    if value.len() <= MAX_CELL_BYTES {
        return value.to_owned();
    }
    let end = value.floor_char_boundary(MAX_CELL_BYTES);
    format!("{}…", &value[..end])
}

fn bytes(value: &[u8]) -> String {
    format!("[{} bytes]", value.len())
}

fn pg_cell(row: &PgRow, index: usize) -> Option<String> {
    let raw = row.try_get_raw(index).ok()?;
    if raw.is_null() {
        return None;
    }
    Some(
        raw.as_str()
            .map(text)
            .unwrap_or_else(|_| "[unreadable value]".into()),
    )
}

fn mysql_cell(row: &MySqlRow, index: usize) -> Option<String> {
    let value = row.try_get_unchecked::<Option<&[u8]>, _>(index).ok()??;
    Some(
        std::str::from_utf8(value)
            .map(text)
            .unwrap_or_else(|_| bytes(value)),
    )
}

fn sqlite_cell(row: &SqliteRow, index: usize) -> Option<String> {
    let raw = row.try_get_raw(index).ok()?;
    if raw.is_null() {
        return None;
    }
    match raw.type_info().name() {
        "INTEGER" | "BOOLEAN" => row
            .try_get_unchecked::<i64, _>(index)
            .ok()
            .map(|value| value.to_string()),
        "REAL" => row
            .try_get_unchecked::<f64, _>(index)
            .ok()
            .map(|value| value.to_string()),
        "BLOB" => row.try_get_unchecked::<&[u8], _>(index).ok().map(bytes),
        _ => row.try_get_unchecked::<&str, _>(index).ok().map(text),
    }
}

fn tds_cell(cell: ColumnData<'static>) -> Option<String> {
    fn display(value: Option<impl ToString>) -> Option<String> {
        value.map(|value| value.to_string())
    }
    match cell {
        ColumnData::U8(value) => display(value),
        ColumnData::I16(value) => display(value),
        ColumnData::I32(value) => display(value),
        ColumnData::I64(value) => display(value),
        ColumnData::F32(value) => display(value),
        ColumnData::F64(value) => display(value),
        ColumnData::Bit(value) => display(value),
        ColumnData::String(value) => value.map(|value| text(&value)),
        ColumnData::Guid(value) => display(value),
        ColumnData::Binary(value) => value.map(|value| bytes(&value)),
        ColumnData::Numeric(value) => display(value),
        ColumnData::Xml(value) => value.map(|value| text(value.as_ref().as_ref())),
        ColumnData::Date(_) => display(chrono::NaiveDate::from_sql_owned(cell).ok().flatten()),
        ColumnData::Time(_) => display(chrono::NaiveTime::from_sql_owned(cell).ok().flatten()),
        ColumnData::DateTimeOffset(_) => display(
            chrono::DateTime::<chrono::Utc>::from_sql_owned(cell)
                .ok()
                .flatten(),
        ),
        _ => display(chrono::NaiveDateTime::from_sql_owned(cell).ok().flatten()),
    }
}

#[derive(Default)]
struct ResultBuffer {
    output: QueryOutput,
    bytes: usize,
}

impl ResultBuffer {
    fn set_columns(&mut self, columns: Vec<String>) {
        self.output.columns = columns;
        self.output.rows.clear();
        self.output.truncated = false;
        self.bytes = 0;
    }

    fn push(&mut self, max_rows: usize, make_row: impl FnOnce() -> Vec<Option<String>>) {
        let row_limit = max_rows.min((MAX_RESULT_CELLS / self.output.columns.len().max(1)).max(1));
        if self.output.truncated || self.output.rows.len() >= row_limit {
            self.output.truncated = true;
            return;
        }
        let row = make_row();
        self.bytes += row
            .iter()
            .map(|cell| cell.as_ref().map_or(1, |text| text.len() + 1))
            .sum::<usize>();
        if self.bytes > MAX_RESULT_BYTES {
            self.output.truncated = true;
        } else {
            self.output.rows.push(row);
        }
    }
}

macro_rules! fetch_sqlx {
    ($conn:expr, $statement:expr, $max_rows:expr, $cell:ident) => {{
        let mut stream = sqlx::raw_sql($statement).fetch_many($conn);
        let mut result = ResultBuffer::default();
        let mut next_result = true;
        while let Some(item) = stream.try_next().await.map_err(query_error)? {
            match item {
                Either::Left(done) => {
                    result.output.affected_rows += done.rows_affected();
                    next_result = true;
                }
                Either::Right(row) => {
                    if next_result {
                        result.set_columns(
                            row.columns()
                                .iter()
                                .map(|column| column.name().to_owned())
                                .collect(),
                        );
                        next_result = false;
                    }
                    result.push($max_rows, || {
                        (0..row.len()).map(|index| $cell(&row, index)).collect()
                    });
                }
            }
        }
        result.output
    }};
}

pub async fn execute(
    target: &Target,
    statement: &str,
    schema: Option<&str>,
    max_rows: usize,
) -> DbResult<QueryOutput> {
    let start = Instant::now();
    let mut session = connect(target).await?;
    let mut output = match &mut session {
        Session::Postgres(conn) => {
            if let Some(schema) = schema.filter(|schema| !schema.is_empty()) {
                let command = format!(
                    "SET search_path = {}",
                    quote_ident(Engine::Postgresql, schema)?
                );
                sqlx::query(&command)
                    .execute(&mut *conn)
                    .await
                    .map_err(query_error)?;
            }
            fetch_sqlx!(conn, statement, max_rows, pg_cell)
        }
        Session::Mysql(conn) => fetch_sqlx!(conn, statement, max_rows, mysql_cell),
        Session::Sqlite(conn) => fetch_sqlx!(conn, statement, max_rows, sqlite_cell),
        Session::SqlServer(client) => {
            let mut stream = client.simple_query(statement).await.map_err(tds_error)?;
            let mut result = ResultBuffer::default();
            while let Some(item) = stream.try_next().await.map_err(tds_error)? {
                match item {
                    QueryItem::Metadata(meta) => result.set_columns(
                        meta.columns()
                            .iter()
                            .map(|column| column.name().to_owned())
                            .collect(),
                    ),
                    QueryItem::Row(row) => {
                        result.push(max_rows, || row.into_iter().map(tds_cell).collect())
                    }
                }
            }
            result.output
        }
    };
    output.elapsed_ms = start.elapsed().as_millis() as u64;
    Ok(output)
}

pub fn quote_ident(engine: Engine, name: &str) -> DbResult<String> {
    if name.is_empty() || name.contains('\0') {
        return Err("The database identifier is invalid.".into());
    }
    Ok(match engine {
        Engine::Mysql | Engine::Mariadb => format!("`{}`", name.replace('`', "``")),
        Engine::Sqlserver => format!("[{}]", name.replace(']', "]]")),
        _ => format!("\"{}\"", name.replace('"', "\"\"")),
    })
}

#[allow(dead_code)]
pub async fn test(target: &Target) -> DbResult<u64> {
    let output = execute(target, "SELECT 1", None, 1).await?;
    Ok(output.elapsed_ms)
}

pub async fn databases(target: &Target) -> DbResult<Vec<String>> {
    let sql = match target.config.engine {
        Engine::Sqlite => return Ok(vec!["main".into()]),
        Engine::Postgresql => {
            "SELECT datname FROM pg_database WHERE datallowconn AND NOT datistemplate AND has_database_privilege(datname, 'CONNECT') ORDER BY datname"
        }
        Engine::Mysql | Engine::Mariadb => "SHOW DATABASES",
        Engine::Sqlserver => {
            "SELECT name FROM sys.databases WHERE HAS_DBACCESS(name) = 1 ORDER BY name"
        }
    };
    Ok(execute(target, sql, None, 500)
        .await?
        .rows
        .into_iter()
        .filter_map(|row| row.into_iter().next().flatten())
        .collect())
}

pub async fn objects(target: &Target) -> DbResult<Catalog> {
    let sql = match target.config.engine {
        Engine::Sqlite => {
            "SELECT 'main', '', '' UNION ALL SELECT 'main', name, type FROM sqlite_schema WHERE type IN ('table', 'view') AND substr(name, 1, 7) <> 'sqlite_' ORDER BY 1, 2"
        }
        Engine::Mysql | Engine::Mariadb => {
            "SELECT DATABASE(), '', '' WHERE DATABASE() IS NOT NULL UNION ALL SELECT TABLE_SCHEMA, TABLE_NAME, TABLE_TYPE FROM information_schema.tables WHERE TABLE_SCHEMA = DATABASE() ORDER BY 1, 2"
        }
        _ => {
            "SELECT schema_name, '', '' FROM information_schema.schemata WHERE schema_name NOT IN ('information_schema', 'INFORMATION_SCHEMA', 'pg_catalog', 'sys') UNION ALL SELECT table_schema, table_name, table_type FROM information_schema.tables WHERE table_schema NOT IN ('information_schema', 'INFORMATION_SCHEMA', 'pg_catalog', 'sys') ORDER BY 1, 2"
        }
    };
    let mut catalog = Catalog {
        schemas: Vec::new(),
        objects: Vec::new(),
    };
    for row in execute(target, sql, None, 5000).await?.rows {
        let mut cells = row.into_iter().flatten();
        if let (Some(schema), Some(name), Some(kind)) = (cells.next(), cells.next(), cells.next()) {
            if catalog.schemas.last() != Some(&schema) {
                catalog.schemas.push(schema.clone());
            }
            if !name.is_empty() {
                catalog.objects.push(DatabaseObject { schema, name, kind });
            }
        }
    }
    Ok(catalog)
}

pub async fn preview(target: &Target, schema: &str, table: &str) -> DbResult<QueryOutput> {
    let engine = target.config.engine;
    let name = format!(
        "{}.{}",
        quote_ident(engine, schema)?,
        quote_ident(engine, table)?
    );
    let sql = if engine == Engine::Sqlserver {
        format!("SELECT TOP (201) * FROM {name}")
    } else {
        format!("SELECT * FROM {name} LIMIT 201")
    };
    execute(target, &sql, None, 200).await
}

pub fn explain(engine: Engine, sql: &str) -> DbResult<String> {
    let statement = sql.trim().trim_end_matches(';').trim_end();
    if statement.contains(';') {
        return Err("Explain accepts one statement at a time.".into());
    }
    let operation = statement
        .split(|character: char| !character.is_ascii_alphabetic())
        .next()
        .unwrap_or_default();
    if !matches!(
        operation.to_ascii_uppercase().as_str(),
        "SELECT"
            | "WITH"
            | "INSERT"
            | "UPDATE"
            | "DELETE"
            | "VALUES"
            | "TABLE"
            | "MERGE"
            | "REPLACE"
    ) {
        return Err("Select a SQL statement to explain that begins with SELECT, WITH, or a data modification keyword.".into());
    }
    let prefix = match engine {
        Engine::Sqlite => "EXPLAIN QUERY PLAN",
        Engine::Sqlserver => return Err("Explain is unavailable for SQL Server.".into()),
        _ => "EXPLAIN",
    };
    Ok(format!("{prefix} {statement}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target() -> Option<Target> {
        let url = std::env::var("ROWBEACON_POSTGRES_URL").ok()?;
        let parsed = crate::features::connections::validation::parse_connection_url(&url).ok()?;
        let mut config = parsed.config;
        if matches!(config.ssl_mode, SslMode::VerifyCa | SslMode::VerifyFull) {
            config.ssl_mode = SslMode::Prefer;
        }
        Some(Target {
            config,
            password: parsed.password.unwrap_or_default().into(),
        })
    }

    #[tokio::test]
    async fn explores_and_queries_a_real_postgresql_database() {
        let Some(target) = target() else {
            eprintln!("skipping: set ROWBEACON_POSTGRES_URL to run PostgreSQL tests");
            return;
        };

        let databases = databases(&target).await.unwrap();
        assert!(databases.iter().any(|name| name == "rowbeacon_test"));

        let catalog = objects(&target).await.unwrap();
        assert!(
            catalog
                .objects
                .iter()
                .any(|object| object.name == "customers")
        );
        assert!(catalog.schemas.iter().any(|schema| schema == "analytics"));

        let output = execute(
            &target,
            "SELECT count(*) AS customer_count FROM public.customers",
            None,
            100,
        )
        .await
        .unwrap();
        assert_eq!(output.columns, vec!["customer_count".to_owned()]);
        assert!(
            output.rows[0][0]
                .as_deref()
                .unwrap_or("0")
                .parse::<u64>()
                .unwrap()
                >= 3
        );

        let preview = preview(&target, "public", "orders").await.unwrap();
        assert!(preview.columns.iter().any(|column| column == "status"));
    }
}
