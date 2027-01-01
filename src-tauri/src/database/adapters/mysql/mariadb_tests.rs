use super::*;
use crate::database::{
    metadata::{FilterOperator, FilterSpec, TableBrowseRequest},
    query::QueryRequest,
    values::DbValue,
};

fn fixture(var: &str) -> Option<(ConnectionConfig, String)> {
    let url = std::env::var(var).ok()?;
    let parsed = crate::features::connections::validation::parse_connection_url(&url).unwrap();
    assert_eq!(parsed.config.engine, Engine::Mariadb);
    Some((parsed.config, parsed.password.unwrap_or_default()))
}

fn request(sql: &str) -> QueryRequest {
    QueryRequest {
        execution_id: uuid::Uuid::new_v4().to_string(),
        database: None,
        schema: None,
        sql: sql.into(),
        explain: false,
        max_rows: None,
        timeout_ms: None,
    }
}

fn browse(config: &ConnectionConfig, table: &str) -> TableBrowseRequest {
    TableBrowseRequest {
        database: Some(config.database.clone()),
        schema: config.database.clone(),
        table: table.into(),
        offset: None,
        limit: Some(2),
        sort: vec![],
        filters: vec![],
    }
}

#[test]
fn mariadb_has_independent_server_identity_and_sql_review() {
    for version in ["10.11.14-MariaDB-deb12", "5.5.5-11.4.9-MariaDB"] {
        assert!(validate_server_version(Engine::Mariadb, version).is_ok());
        assert!(validate_server_version(Engine::Mysql, version).is_err());
    }
    for version in ["8.4.6", "11.3.1-MariaDB", "11.4.9"] {
        assert!(validate_server_version(Engine::Mariadb, version).is_err());
    }
    assert!(validate_server_version(Engine::Mysql, "8.4.6").is_ok());
    assert_eq!(
        SqlDialect::Mariadb.quote_identifier("a`b").unwrap(),
        "`a``b`"
    );
    for sql in [
        "/*M!100100 SET autocommit=1 */ SELECT 1",
        "ANALYZE SELECT 1",
        "CALL fixture_routine()",
        "CREATE TABLE test (id INT)",
    ] {
        assert!(query::statements(SqlDialect::Mariadb, sql, false).is_err());
    }
}

#[tokio::test]
async fn mariadb_catalog_values_paging_and_transactions() {
    let Some((config, password)) = fixture("ROWBEACON_MARIADB_URL") else {
        return;
    };
    let adapter = MysqlProtocolAdapter::MARIADB;
    let report = adapter.test(&config, &password).await.unwrap();
    assert_eq!(report.engine, Engine::Mariadb);
    assert!(report.server_version.unwrap().contains("MariaDB"));
    assert_eq!(
        adapter
            .test(&config, "incorrect-fixture-password")
            .await
            .unwrap_err()
            .code,
        ErrorCode::AuthenticationFailed
    );
    let mut missing = config.clone();
    missing.database = "rowbeacon_missing_database".into();
    assert_eq!(
        adapter.test(&missing, &password).await.unwrap_err().code,
        ErrorCode::DatabaseNotFound
    );
    let mut mysql = config.clone();
    mysql.engine = Engine::Mysql;
    assert!(
        MysqlProtocolAdapter::MYSQL
            .test(&mysql, &password)
            .await
            .is_err()
    );

    let connection = adapter.connect(&config, &password).await.unwrap();
    assert_eq!(connection.dialect(), SqlDialect::Mariadb);
    assert!(!connection.capabilities().supports_query_cancellation);
    assert!(
        connection
            .list_databases()
            .await
            .unwrap()
            .contains(&config.database)
    );
    let objects = connection
        .list_objects(&config.database, None, false)
        .await
        .unwrap();
    assert!(
        objects
            .iter()
            .any(|object| object.name == "fixture_routine" && object.kind.as_str() == "procedure")
    );
    let structure = connection
        .describe_table(&config.database, &config.database, "order café")
        .await
        .unwrap();
    assert_eq!(structure.object.engine, Engine::Mariadb);
    assert!(
        structure
            .columns
            .iter()
            .any(|column| column.name == "computed" && column.is_generated)
    );
    let graph = connection
        .schema_graph(&config.database, None)
        .await
        .unwrap();
    assert_eq!(graph.engine, Engine::Mariadb);
    assert!(
        graph
            .relationships
            .iter()
            .any(|edge| edge.target.database == "rowbeacon_reference"
                && edge.target.engine == Engine::Mariadb)
    );

    let mut request_page = browse(&config, "order café");
    let page = connection.browse_table(&request_page).await.unwrap();
    assert_eq!(page.rows.len(), 2);
    assert!(page.has_more);
    let first = &page.rows[0];
    assert_eq!(first[0], DbValue::integer(1));
    let exact = "9007199254740993000000.12345678901234567890123456789012345678";
    assert_eq!(first[2], DbValue::decimal(exact));
    assert_eq!(first[3], DbValue::integer(u64::MAX));
    assert_eq!(first[4], DbValue::text(r#"{"large": 9007199254740993}"#));
    assert!(matches!(first[5], DbValue::Binary { byte_length: 3, .. }));
    assert_eq!(page.rows[1][4], DbValue::text("null"));
    let editor = connection
        .execute(request(
            "SELECT CAST(document AS CHAR) COLLATE utf8mb4_general_ci FROM `order café` ORDER BY id",
        ))
        .await
        .unwrap();
    assert_eq!(editor.rows[0][0], first[4]);
    assert_eq!(editor.rows[2][0], DbValue::Null);
    let mut bounded = request("SELECT id FROM `order café` ORDER BY id");
    bounded.max_rows = Some(2);
    let bounded = connection.execute(bounded).await.unwrap();
    assert_eq!(bounded.rows.len(), 2);
    assert!(bounded.statements[0].truncated);
    request_page.offset = Some(2);
    let last = connection.browse_table(&request_page).await.unwrap();
    assert_eq!(last.rows[0][4], DbValue::Null);
    assert!(!last.has_more);
    request_page.offset = None;
    request_page.limit = Some(1000);
    assert_eq!(
        connection.browse_table(&request_page).await.unwrap().limit,
        crate::database::values::MAX_BROWSE_ROWS
    );
    request_page.filters.push(FilterSpec {
        column: "exact_value".into(),
        operator: FilterOperator::Eq,
        value: Some(exact.into()),
    });
    assert_eq!(
        connection
            .browse_table(&request_page)
            .await
            .unwrap()
            .rows
            .len(),
        1
    );

    let mut explain = request("SELECT id FROM `order café`");
    explain.explain = true;
    assert!(
        !connection
            .execute(explain)
            .await
            .unwrap()
            .columns
            .is_empty()
    );
    assert!(connection.begin_transaction(None).await.unwrap().active);
    connection
        .execute(request("INSERT INTO changes VALUES (1)"))
        .await
        .unwrap();
    assert!(
        connection
            .execute(request("TRUNCATE changes"))
            .await
            .is_err()
    );
    assert!(connection.transaction_status().await.unwrap().active);
    connection.rollback_transaction().await.unwrap();
    assert!(
        connection
            .execute(request("SELECT id FROM changes"))
            .await
            .unwrap()
            .rows
            .is_empty()
    );

    assert!(connection.begin_transaction(None).await.unwrap().active);
    connection
        .execute(request("INSERT INTO changes VALUES (2)"))
        .await
        .unwrap();
    connection.commit_transaction().await.unwrap();
    assert_eq!(
        connection
            .execute(request("SELECT id FROM changes"))
            .await
            .unwrap()
            .rows,
        vec![vec![DbValue::integer(2)]]
    );
    connection
        .execute(request("DELETE FROM changes WHERE id = 2"))
        .await
        .unwrap();
    let mut slow = request("SELECT SLEEP(3)");
    slow.timeout_ms = Some(1000);
    assert_eq!(
        connection.execute(slow).await.unwrap_err().code,
        ErrorCode::QueryTimeout
    );
    connection.ping().await.unwrap();
    connection.close().await.unwrap();
}

#[tokio::test]
async fn mariadb_protected_profiles_and_verified_tls() {
    let Some((mut reader, reader_password)) = fixture("ROWBEACON_MARIADB_READONLY_URL") else {
        return;
    };
    let adapter = MysqlProtocolAdapter::MARIADB;
    let (tls, tls_password) = fixture("ROWBEACON_MARIADB_TLS_URL").unwrap();
    assert_eq!(
        adapter
            .test(&tls, &tls_password)
            .await
            .unwrap()
            .ssl_status
            .as_deref(),
        Some("encrypted")
    );
    let mut mismatch = tls;
    mismatch.host = "127.0.0.1".into();
    assert_eq!(
        adapter
            .test(&mismatch, &tls_password)
            .await
            .unwrap_err()
            .code,
        ErrorCode::TlsError
    );

    reader.read_only = true;
    let (mut writer, writer_password) = fixture("ROWBEACON_MARIADB_URL").unwrap();
    writer.read_only = true;
    assert_eq!(
        adapter
            .test(&writer, &writer_password)
            .await
            .unwrap_err()
            .code,
        ErrorCode::ReadOnlyConnection
    );
    let (mut role_reader, role_password) = fixture("ROWBEACON_MARIADB_ROLE_URL").unwrap();
    role_reader.read_only = true;
    assert_eq!(
        adapter
            .test(&role_reader, &role_password)
            .await
            .unwrap_err()
            .code,
        ErrorCode::ReadOnlyConnection
    );

    let connection = adapter.connect(&reader, &reader_password).await.unwrap();
    assert!(connection.begin_transaction(None).await.unwrap().read_only);
    assert_eq!(
        connection
            .execute(request("SELECT 1"))
            .await
            .unwrap_err()
            .code,
        ErrorCode::ReadOnlyConnection
    );
    connection.rollback_transaction().await.unwrap();
    assert_eq!(
        connection
            .browse_table(&browse(&reader, "order café"))
            .await
            .unwrap()
            .rows
            .len(),
        2
    );
    assert_eq!(
        connection
            .browse_table(&browse(&reader, "order_ids"))
            .await
            .unwrap_err()
            .code,
        ErrorCode::ReadOnlyConnection
    );
    use sqlx::{Connection, Executor};
    let root = std::env::var("ROWBEACON_MARIADB_ROOT_URL")
        .unwrap()
        .replacen("mariadb://", "mysql://", 1);
    let mut admin = MySqlConnection::connect(&root).await.unwrap();
    admin
        .execute("GRANT INSERT ON rowbeacon_test.changes TO PUBLIC")
        .await
        .unwrap();
    let result = adapter.test(&reader, &reader_password).await;
    let active_browse = connection
        .browse_table(&browse(&reader, "order café"))
        .await;
    admin
        .execute("REVOKE INSERT ON rowbeacon_test.changes FROM PUBLIC")
        .await
        .unwrap();
    assert_eq!(result.unwrap_err().code, ErrorCode::ReadOnlyConnection);
    assert_eq!(
        active_browse.unwrap_err().code,
        ErrorCode::ReadOnlyConnection
    );
    connection.close().await.unwrap();
}
