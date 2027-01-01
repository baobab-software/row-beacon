use super::*;
use crate::database::{
    metadata::{FilterOperator, FilterSpec, TableBrowseRequest},
    query::QueryRequest,
    values::DbValue,
};

fn fixture(var: &str) -> Option<(ConnectionConfig, String)> {
    let url = std::env::var(var).ok()?;
    let parsed = crate::features::connections::validation::parse_connection_url(&url)
        .expect("invalid MySQL fixture URL");
    Some((parsed.config, parsed.password.unwrap_or_default()))
}

fn request(sql: &str) -> QueryRequest {
    QueryRequest {
        execution_id: uuid::Uuid::new_v4().to_string(),
        database: None,
        schema: None,
        sql: sql.to_owned(),
        explain: false,
        max_rows: None,
        timeout_ms: None,
    }
}

#[test]
fn mysql_dialect_handles_reserved_names_and_scripts() {
    assert_eq!(
        SqlDialect::Mysql.quote_identifier("order `café`").unwrap(),
        "`order ``café```"
    );
    assert_eq!(
        query::statements(SqlDialect::Mysql, "SELECT 'one;two'; SELECT 2;", false)
            .unwrap()
            .len(),
        2
    );
    for sql in [
        "SELECT 1 /*!80000 INTO OUTFILE '/tmp/result' */",
        "SELECT 1 INTO OUTFILE '/tmp/result'",
        "CREATE TABLE writes (id int)",
        "START TRANSACTION",
        "CALL modify_data()",
    ] {
        assert!(
            query::statements(SqlDialect::Mysql, sql, false).is_err(),
            "{sql}"
        );
    }
    assert!(query::statements(SqlDialect::Mysql, "SELECT 1; SELECT 2", true).is_err());
}

#[test]
fn mysql_numeric_filters_preserve_literal_precision() {
    let decimal_dimensions = |value: &str| metadata::decimal_dimensions(value, 30);

    assert_eq!(decimal_dimensions("18446744073709551615"), Some((20, 0)));
    assert_eq!(decimal_dimensions("-0.500001"), Some((7, 6)));
    assert_eq!(decimal_dimensions("+.5"), Some((1, 1)));
    assert_eq!(decimal_dimensions("1."), Some((1, 0)));
    assert_eq!(
        decimal_dimensions(&format!("{}.{}", "9".repeat(35), "9".repeat(30))),
        Some((65, 30))
    );
    for value in ["", "-", ".", "1.2.3", "1e9", "1 OR 1"] {
        assert_eq!(decimal_dimensions(value), None, "{value}");
    }
    assert_eq!(decimal_dimensions(&"9".repeat(66)), None);
    assert_eq!(decimal_dimensions(&format!(".{}", "9".repeat(31))), None);
}

#[tokio::test]
async fn mysql_connection_catalog_results_paging_and_transactions() {
    let Some((config, password)) = fixture("ROWBEACON_MYSQL_URL") else {
        return;
    };
    let adapter = MysqlProtocolAdapter::MYSQL;
    let report = adapter.test(&config, &password).await.unwrap();
    assert!(report.success);
    assert_eq!(report.database_name.as_deref(), Some("rowbeacon_test"));
    let bad = adapter
        .test(&config, "incorrect-fixture-password")
        .await
        .unwrap_err();
    assert_eq!(bad.code, ErrorCode::AuthenticationFailed);
    assert!(!bad.message.contains("incorrect-fixture-password"));
    let mut invalid = config.clone();
    invalid.database = "rowbeacon_missing_database".into();
    assert_eq!(
        adapter.test(&invalid, &password).await.unwrap_err().code,
        ErrorCode::DatabaseNotFound
    );

    let connection = adapter.connect(&config, &password).await.unwrap();
    connection.ping().await.unwrap();
    let databases = connection.list_databases().await.unwrap();
    assert!(databases.contains(&config.database));
    let objects = connection
        .list_objects(&config.database, None, true)
        .await
        .unwrap();
    assert!(
        objects
            .iter()
            .any(|object| object.name == "order_totals" && object.kind.as_str() == "view")
    );
    let details = connection
        .describe_table(&config.database, &config.database, "orders")
        .await
        .unwrap();
    assert!(
        details
            .columns
            .iter()
            .any(|column| column.name == "subtotal" && column.is_generated)
    );
    assert!(
        details
            .columns
            .iter()
            .any(|column| column.name == "id" && column.is_identity)
    );
    assert!(
        details
            .relationships
            .iter()
            .any(|edge| edge.source_columns == ["tenant", "customer_id"]
                && edge.target_columns == ["tenant", "id"])
    );
    let graph = connection
        .schema_graph(&config.database, None)
        .await
        .unwrap();
    assert!(
        graph
            .relationships
            .iter()
            .any(|edge| edge.source == edge.target)
    );
    assert!(
        graph
            .relationships
            .iter()
            .any(|edge| edge.target.database == "rowbeacon_reference")
    );
    assert!(
        graph
            .relationships
            .iter()
            .any(|edge| edge.source.name == "orders" && edge.columns.len() == 2)
    );

    let page = connection
        .browse_table(&TableBrowseRequest {
            database: Some(config.database.clone()),
            schema: config.database.clone(),
            table: "paging_fixture".into(),
            offset: Some(1),
            limit: Some(3),
            sort: vec![],
            filters: vec![FilterSpec {
                column: "bucket".into(),
                operator: FilterOperator::Eq,
                value: Some("1".into()),
            }],
        })
        .await
        .unwrap();
    assert_eq!(page.rows.len(), 3);
    assert_eq!(page.rows[0][0], DbValue::integer(11));
    assert!(page.has_more);

    for (table, column, operator, value, expected_ids) in [
        ("orders", "id", FilterOperator::Gt, "1.5", vec![2, 3]),
        (
            "orders",
            "amount",
            FilterOperator::Lt,
            "9007199254740993000000.001231",
            vec![1, 2, 3],
        ),
        ("orders", "amount", FilterOperator::Eq, "0.000001", vec![]),
        (
            "orders",
            "customer_id",
            FilterOperator::Eq,
            "18446744073709551615",
            vec![1, 2, 3],
        ),
    ] {
        let page = connection
            .browse_table(&TableBrowseRequest {
                database: Some(config.database.clone()),
                schema: config.database.clone(),
                table: table.into(),
                offset: None,
                limit: Some(3),
                sort: vec![],
                filters: vec![FilterSpec {
                    column: column.into(),
                    operator,
                    value: Some(value.into()),
                }],
            })
            .await
            .unwrap();
        let ids: Vec<_> = page.rows.into_iter().map(|mut row| row.remove(0)).collect();
        assert_eq!(
            ids,
            expected_ids
                .into_iter()
                .map(DbValue::integer)
                .collect::<Vec<_>>(),
            "{column} compared with {value}"
        );
    }

    let result = connection.execute(request("SELECT customer_id AS x, amount AS x, document, payload, duration, moment FROM orders ORDER BY id")).await.unwrap();
    assert_eq!(
        (&*result.columns[0].name, &*result.columns[1].name),
        ("x", "x")
    );
    assert_eq!(result.rows[0][0], DbValue::integer(u64::MAX));
    assert_eq!(
        result.rows[0][1],
        DbValue::decimal("9007199254740993000000.00123")
    );
    assert!(
        matches!(&result.rows[0][2], DbValue::Json { value } if value.contains("9007199254740993"))
    );
    assert_eq!(
        result.rows[1][2],
        DbValue::Json {
            value: "null".into()
        }
    );
    assert_eq!(result.rows[2][2], DbValue::Null);
    assert!(matches!(
        result.rows[0][3],
        DbValue::Binary { byte_length: 3, .. }
    ));
    assert!(matches!(&result.rows[0][4], DbValue::Time { value } if value == "-35:49:25.123456"));
    assert!(
        matches!(&result.rows[0][5], DbValue::Timestamp { value } if value.ends_with("+00:00"))
    );
    let mut explain = request("SELECT id FROM orders");
    explain.explain = true;
    assert!(
        !connection
            .execute(explain)
            .await
            .unwrap()
            .columns
            .is_empty()
    );
    let script = connection
        .execute(request("SELECT 'a;b'; SELECT 2"))
        .await
        .unwrap();
    assert_eq!(script.statements.len(), 2);

    assert!(connection.begin_transaction(None).await.unwrap().active);
    assert_eq!(
        connection
            .execute(request("INSERT INTO keyless VALUES ('rolled back')"))
            .await
            .unwrap()
            .affected_rows,
        1
    );
    assert!(
        connection
            .execute(request("CREATE TABLE bad (id INT)"))
            .await
            .is_err()
    );
    assert!(connection.transaction_status().await.unwrap().active);
    assert!(!connection.rollback_transaction().await.unwrap().active);
    assert!(
        connection
            .execute(request("SELECT item FROM keyless"))
            .await
            .unwrap()
            .rows
            .is_empty()
    );
    let mut timeout = request("SELECT SLEEP(3)");
    timeout.timeout_ms = Some(1000);
    assert_eq!(
        connection.execute(timeout).await.unwrap_err().code,
        ErrorCode::QueryTimeout
    );
    assert!(connection.ping().await.is_ok());
    connection.close().await.unwrap();
}

#[tokio::test]
async fn mysql_protected_profiles_require_a_reader_and_block_ad_hoc_sql() {
    let Some((config, password)) = fixture("ROWBEACON_MYSQL_URL") else {
        return;
    };
    let (mut readonly, reader_password) =
        fixture("ROWBEACON_MYSQL_READONLY_URL").expect("set reader fixture URL");
    readonly.read_only = true;
    let mut unsafe_config = config;
    unsafe_config.read_only = true;
    assert_eq!(
        MysqlProtocolAdapter::MYSQL
            .test(&unsafe_config, &password)
            .await
            .unwrap_err()
            .code,
        ErrorCode::ReadOnlyConnection
    );
    let reader = MysqlProtocolAdapter::MYSQL
        .connect(&readonly, &reader_password)
        .await
        .unwrap();
    assert!(reader.begin_transaction(None).await.unwrap().read_only);
    for sql in [
        "INSERT INTO keyless VALUES ('no')",
        "SET SESSION TRANSACTION READ WRITE",
        "SELECT 1",
    ] {
        assert_eq!(
            reader.execute(request(sql)).await.unwrap_err().code,
            ErrorCode::ReadOnlyConnection
        );
    }
    reader.rollback_transaction().await.unwrap();
    let mut browse = TableBrowseRequest {
        database: Some(readonly.database.clone()),
        schema: readonly.database.clone(),
        table: "orders".into(),
        offset: None,
        limit: Some(3),
        sort: vec![],
        filters: vec![],
    };
    assert_eq!(reader.browse_table(&browse).await.unwrap().rows.len(), 3);
    browse.table = "order_totals".into();
    assert_eq!(
        reader.browse_table(&browse).await.unwrap_err().code,
        ErrorCode::ReadOnlyConnection
    );
    reader.close().await.unwrap();
}

#[tokio::test]
async fn mysql_verified_tls_checks_trust_and_hostname() {
    let Some((config, password)) = fixture("ROWBEACON_MYSQL_TLS_URL") else {
        return;
    };
    assert_eq!(config.ssl_mode, SslMode::VerifyFull);
    let report = MysqlProtocolAdapter::MYSQL
        .test(&config, &password)
        .await
        .unwrap();
    assert_eq!(report.ssl_status.as_deref(), Some("encrypted"));
    let mut mismatch = config;
    mismatch.host = "127.0.0.1".to_owned();
    assert_eq!(
        MysqlProtocolAdapter::MYSQL
            .test(&mismatch, &password)
            .await
            .unwrap_err()
            .code,
        ErrorCode::TlsError
    );
}
