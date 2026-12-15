use super::{
    Store, driver,
    model::{Config, Engine, Environment, ProfileInput, Target, TlsMode},
};
use sqlx::{ConnectOptions, sqlite::SqliteConnectOptions};
use std::path::PathBuf;
use zeroize::Zeroizing;

struct TestDirectory(PathBuf);

impl TestDirectory {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("rowbeacon-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for TestDirectory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[tokio::test]
async fn sqlite_profile_runs_queries_previews_objects_and_restores_activity() {
    let directory = TestDirectory::new();
    let database = directory.0.join("fixture.sqlite");
    let mut connection = SqliteConnectOptions::new()
        .filename(&database)
        .create_if_missing(true)
        .connect()
        .await
        .unwrap();
    sqlx::raw_sql(
        r#"CREATE TABLE "sample""records" (id INTEGER, name TEXT, optional TEXT);
                    INSERT INTO "sample""records" VALUES (7, 'RowBeacon test', NULL);"#,
    )
    .execute(&mut connection)
    .await
    .unwrap();
    drop(connection);

    let store = Store::default();
    store.initialize(&directory.0).await.unwrap();
    let profile = store
        .save(ProfileInput {
            id: None,
            name: "SQLite fixture".into(),
            environment: Environment::Testing,
            config: Config {
                engine: Engine::Sqlite,
                host: String::new(),
                port: None,
                username: String::new(),
                database: String::new(),
                file_path: database.to_string_lossy().into(),
                tls: TlsMode::Verify,
            },
            password: None,
            remember_password: false,
        })
        .await
        .unwrap();

    let target = store.target(&profile.id, None).await.unwrap();
    driver::test(&target).await.unwrap();
    let catalog = driver::objects(&target).await.unwrap();
    assert_eq!(catalog.schemas, ["main"]);
    assert_eq!(catalog.objects[0].name, "sample\"records");
    let rows = driver::preview(&target, "main", "sample\"records")
        .await
        .unwrap();
    assert_eq!(rows.columns, ["id", "name", "optional"]);
    assert_eq!(
        rows.rows,
        [vec![Some("7".into()), Some("RowBeacon test".into()), None]]
    );
    let output = driver::execute(&target, "SELECT 42 AS answer", None, 10)
        .await
        .unwrap();
    assert_eq!(output.rows, [vec![Some("42".into())]]);
    store.mark_used(&profile.id, true).await.unwrap();
    drop(store);

    let reopened = Store::default();
    reopened.initialize(&directory.0).await.unwrap();
    let state = reopened.workspace().await.unwrap();
    assert_eq!(state.connections[0].id, profile.id);
    assert!(state.connections[0].last_used_at.is_some());
    assert_eq!(state.query_history.len(), 1);
    reopened.remove(&profile.id).await.unwrap();
    assert!(reopened.workspace().await.unwrap().connections.is_empty());
}

#[tokio::test]
async fn session_password_is_not_written_to_workspace_storage() {
    let directory = TestDirectory::new();
    let store = Store::default();
    store.initialize(&directory.0).await.unwrap();
    let password = "test-only-transient-password";
    let profile = store
        .save(ProfileInput {
            id: None,
            name: "Network fixture".into(),
            environment: Environment::Testing,
            config: Config {
                engine: Engine::Postgresql,
                host: "localhost".into(),
                port: Some(5432),
                username: "example".into(),
                database: "example".into(),
                file_path: String::new(),
                tls: TlsMode::Verify,
            },
            password: Some(password.into()),
            remember_password: false,
        })
        .await
        .unwrap();
    let Target {
        password: stored, ..
    } = store.target(&profile.id, None).await.unwrap();
    assert_eq!(stored, Zeroizing::new(password.into()));
    assert!(!profile.has_saved_password);
    let data = std::fs::read(directory.0.join("workspace.sqlite")).unwrap();
    assert!(
        !data
            .windows(password.len())
            .any(|part| part == password.as_bytes())
    );
    drop(store);

    let reopened = Store::default();
    reopened.initialize(&directory.0).await.unwrap();
    assert!(
        reopened
            .target(&profile.id, None)
            .await
            .unwrap()
            .password
            .is_empty()
    );
}

#[test]
fn explain_rejects_sql_batches_and_preview_quotes_identifiers() {
    assert!(driver::explain(Engine::Postgresql, "SELECT 1; DELETE FROM records").is_err());
    assert!(driver::explain(Engine::Postgresql, "ANALYZE DELETE FROM records").is_err());
    assert!(driver::explain(Engine::Postgresql, "(ANALYZE TRUE) DELETE FROM records").is_err());
    assert_eq!(
        driver::explain(Engine::Sqlite, "SELECT 1;").unwrap(),
        "EXPLAIN QUERY PLAN SELECT 1"
    );
    assert_eq!(
        driver::quote_ident(Engine::Sqlserver, "a]b").unwrap(),
        "[a]]b]"
    );
    assert_eq!(driver::quote_ident(Engine::Mysql, "a`b").unwrap(), "`a``b`");
}
