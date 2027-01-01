use super::{driver_error, values};
use crate::core::errors::{AppError, AppResult, ErrorCode};
use crate::database::{
    metadata::*,
    model::Engine,
    query::SqlDialect,
    schema_graph::*,
    values::{DEFAULT_BROWSE_ROWS, DbValue, MAX_BROWSE_ROWS, MAX_RESULT_BYTES},
};
use futures_util::TryStreamExt;
use sqlx::{Executor, MySql, MySqlPool, QueryBuilder, Row, mysql::MySqlRow};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    time::Instant,
};

const OBJECTS: usize = 5_000;
const GRAPH_NODES: usize = 500;
const GRAPH_COLUMNS: usize = 20_000;
const GRAPH_KEYS: usize = 5_000;

fn within(count: usize, limit: usize) -> AppResult<()> {
    if count > limit {
        return Err(AppError::validation(
            "The database catalog exceeds RowBeacon's metadata limit. Select a smaller scope.",
        ));
    }
    Ok(())
}

fn object(engine: Engine, database: &str, name: String, kind: ObjectKind) -> ObjectRef {
    ObjectRef {
        engine,
        database: database.to_owned(),
        schema: database.to_owned(),
        name,
        kind,
    }
}

// Catalog text can have binary collation even though its contents are UTF-8.
fn field<'r, T: sqlx::Decode<'r, MySql>>(row: &'r MySqlRow, name: &str) -> AppResult<T> {
    row.try_get_unchecked(name).map_err(driver_error)
}

fn kind(row: &MySqlRow) -> AppResult<ObjectKind> {
    Ok(match field::<&str>(row, "object_type")? {
        "VIEW" => ObjectKind::View,
        "PROCEDURE" => ObjectKind::Procedure,
        "FUNCTION" => ObjectKind::Function,
        _ => ObjectKind::Table,
    })
}

pub(super) async fn databases(pool: &MySqlPool) -> AppResult<Vec<String>> {
    let names = sqlx::query_scalar(
        "SELECT CAST(SCHEMA_NAME AS CHAR CHARACTER SET utf8mb4) FROM INFORMATION_SCHEMA.SCHEMATA
        WHERE SCHEMA_NAME NOT IN ('information_schema', 'mysql', 'performance_schema', 'sys')
        ORDER BY SCHEMA_NAME LIMIT 5001",
    )
    .fetch_all(pool)
    .await
    .map_err(driver_error)?;
    within(names.len(), OBJECTS)?;
    Ok(names)
}

pub(super) async fn objects(
    engine: Engine,
    pool: &MySqlPool,
    database: &str,
    relations_only: bool,
) -> AppResult<Vec<ObjectSummary>> {
    let rows = sqlx::query("SELECT TABLE_NAME AS name, TABLE_TYPE AS object_type,
            CONCAT_WS(' · ', ENGINE, TABLE_COLLATION) AS detail, LEFT(TABLE_COMMENT, 1024) AS comment
        FROM INFORMATION_SCHEMA.TABLES WHERE TABLE_TYPE IN ('BASE TABLE', 'VIEW', 'SYSTEM VERSIONED') AND BINARY TABLE_SCHEMA = BINARY ?
        UNION ALL
        SELECT ROUTINE_NAME, ROUTINE_TYPE, NULL, LEFT(ROUTINE_COMMENT, 1024)
        FROM INFORMATION_SCHEMA.ROUTINES WHERE NOT ? AND BINARY ROUTINE_SCHEMA = BINARY ?
        ORDER BY object_type, name LIMIT 5001")
        .bind(database).bind(relations_only).bind(database).fetch_all(pool).await.map_err(driver_error)?;
    within(rows.len(), OBJECTS)?;
    rows.iter()
        .map(|row| {
            let object = object(engine, database, field(row, "name")?, kind(row)?);
            Ok(ObjectSummary {
                id: object.stable_id(),
                database: object.database,
                schema: object.schema,
                name: object.name,
                kind: object.kind,
                detail: field(row, "detail")?,
                comment: field(row, "comment")?,
            })
        })
        .collect()
}

async fn column_rows(
    pool: &MySqlPool,
    database: &str,
    table: Option<&str>,
) -> AppResult<Vec<MySqlRow>> {
    sqlx::query("SELECT TABLE_NAME AS table_name, COLUMN_NAME AS name, COLUMN_TYPE AS datatype,
            DATA_TYPE AS udt, IS_NULLABLE AS nullable, CAST(ORDINAL_POSITION AS SIGNED) AS ordinal,
            LEFT(COLUMN_DEFAULT, 4096) AS default_value, EXTRA AS extra,
            CAST(COALESCE(GENERATION_EXPRESSION <> '', FALSE) AS SIGNED) AS is_generated, COLUMN_KEY AS key_type,
            CAST(CHARACTER_MAXIMUM_LENGTH AS SIGNED) AS character_limit,
            CAST(NUMERIC_PRECISION AS SIGNED) AS numeric_precision, CAST(NUMERIC_SCALE AS SIGNED) AS numeric_scale,
            LEFT(COLUMN_COMMENT, 1024) AS comment
        FROM INFORMATION_SCHEMA.COLUMNS
        WHERE BINARY TABLE_SCHEMA = BINARY ? AND (? IS NULL OR BINARY TABLE_NAME = BINARY ?)
        ORDER BY BINARY TABLE_NAME, ORDINAL_POSITION LIMIT 20001")
        .bind(database).bind(table).bind(table).fetch_all(pool).await.map_err(driver_error)
}

fn column(row: &MySqlRow) -> AppResult<ColumnInfo> {
    let extra: &str = field(row, "extra")?;
    Ok(ColumnInfo {
        name: field(row, "name")?,
        ordinal: field::<i64>(row, "ordinal")? as i32,
        data_type: field(row, "datatype")?,
        udt_name: field(row, "udt")?,
        nullable: field::<&str>(row, "nullable")? == "YES",
        default_value: field(row, "default_value")?,
        is_identity: extra.contains("auto_increment"),
        is_generated: field::<i64>(row, "is_generated")? != 0,
        is_primary_key: field::<&str>(row, "key_type")? == "PRI",
        character_maximum_length: field(row, "character_limit")?,
        numeric_precision: field::<Option<i64>>(row, "numeric_precision")?.map(|n| n as i32),
        numeric_scale: field::<Option<i64>>(row, "numeric_scale")?.map(|n| n as i32),
        comment: field(row, "comment")?,
    })
}

type Constraint = (ObjectRef, ConstraintInfo);
type ConstraintId = (String, String, String, String);

async fn constraints(
    engine: Engine,
    pool: &MySqlPool,
    database: &str,
    table: Option<&str>,
) -> AppResult<Vec<Constraint>> {
    let rows = sqlx::query("SELECT c.TABLE_SCHEMA AS catalog, c.TABLE_NAME AS table_name,
            c.CONSTRAINT_NAME AS name, c.CONSTRAINT_TYPE AS key_type,
            k.COLUMN_NAME AS column_name, k.REFERENCED_TABLE_SCHEMA AS target_catalog,
            k.REFERENCED_TABLE_NAME AS target_table, k.REFERENCED_COLUMN_NAME AS target_column,
            r.UPDATE_RULE AS update_rule, r.DELETE_RULE AS delete_rule
        FROM INFORMATION_SCHEMA.TABLE_CONSTRAINTS c
        JOIN INFORMATION_SCHEMA.KEY_COLUMN_USAGE k ON BINARY c.CONSTRAINT_SCHEMA = BINARY k.CONSTRAINT_SCHEMA
            AND BINARY c.TABLE_NAME = BINARY k.TABLE_NAME AND BINARY c.CONSTRAINT_NAME = BINARY k.CONSTRAINT_NAME
        LEFT JOIN INFORMATION_SCHEMA.REFERENTIAL_CONSTRAINTS r ON c.CONSTRAINT_TYPE = 'FOREIGN KEY'
            AND BINARY r.CONSTRAINT_SCHEMA = BINARY c.CONSTRAINT_SCHEMA AND BINARY r.CONSTRAINT_NAME = BINARY c.CONSTRAINT_NAME
        WHERE c.CONSTRAINT_TYPE IN ('PRIMARY KEY','UNIQUE','FOREIGN KEY')
            AND ((BINARY c.TABLE_SCHEMA = BINARY ? AND (? IS NULL OR BINARY c.TABLE_NAME = BINARY ?))
            OR (BINARY k.REFERENCED_TABLE_SCHEMA = BINARY ? AND (? IS NULL OR BINARY k.REFERENCED_TABLE_NAME = BINARY ?)))
        ORDER BY BINARY c.TABLE_SCHEMA, BINARY c.TABLE_NAME, BINARY c.CONSTRAINT_NAME, k.ORDINAL_POSITION LIMIT 20001")
        .bind(database).bind(table).bind(table).bind(database).bind(table).bind(table)
        .fetch_all(pool).await.map_err(driver_error)?;
    within(rows.len(), GRAPH_COLUMNS)?;
    let mut grouped = BTreeMap::<ConstraintId, ConstraintInfo>::new();
    for row in &rows {
        let key_type: &str = field(row, "key_type")?;
        let kind = match key_type {
            "PRIMARY KEY" => ConstraintKind::PrimaryKey,
            "UNIQUE" => ConstraintKind::Unique,
            _ => ConstraintKind::ForeignKey,
        };
        let name: String = field(row, "name")?;
        let key = grouped
            .entry((
                field(row, "catalog")?,
                field(row, "table_name")?,
                name.clone(),
                key_type.to_owned(),
            ))
            .or_insert(ConstraintInfo {
                name,
                kind,
                columns: Vec::new(),
                definition: key_type.to_owned(),
                referenced_schema: field(row, "target_catalog")?,
                referenced_table: field(row, "target_table")?,
                referenced_columns: Vec::new(),
                on_update: field(row, "update_rule")?,
                on_delete: field(row, "delete_rule")?,
            });
        key.columns.push(field(row, "column_name")?);
        if let Some(target_column) = field::<Option<String>>(row, "target_column")? {
            key.referenced_columns.push(target_column);
        }
    }
    within(grouped.len(), GRAPH_KEYS)?;
    Ok(grouped
        .into_iter()
        .map(|((catalog, table, _, _), key)| {
            (object(engine, &catalog, table, ObjectKind::Table), key)
        })
        .collect())
}

fn relationship(source: &ObjectRef, key: &ConstraintInfo) -> Option<ForeignKeyRelationship> {
    Some(ForeignKeyRelationship {
        id: format!(
            "{}/{}",
            source.stable_id(),
            url::form_urlencoded::byte_serialize(key.name.as_bytes()).collect::<String>()
        ),
        constraint_name: key.name.clone(),
        source_schema: source.schema.clone(),
        source_table: source.name.clone(),
        source_columns: key.columns.clone(),
        target_schema: key.referenced_schema.clone()?,
        target_table: key.referenced_table.clone()?,
        target_columns: key.referenced_columns.clone(),
        on_update: key.on_update.clone(),
        on_delete: key.on_delete.clone(),
    })
}

pub(super) async fn relationships(
    engine: Engine,
    pool: &MySqlPool,
    database: &str,
) -> AppResult<Vec<ForeignKeyRelationship>> {
    Ok(constraints(engine, pool, database, None)
        .await?
        .iter()
        .filter_map(|(source, key)| relationship(source, key))
        .collect())
}

async fn relation(pool: &MySqlPool, database: &str, table: &str) -> AppResult<MySqlRow> {
    SqlDialect::Mysql.quote_identifier(table)?;
    sqlx::query("SELECT TABLE_TYPE AS object_type, ENGINE AS engine,
            CAST(TABLE_ROWS AS SIGNED) AS estimated_rows, CAST(DATA_LENGTH AS SIGNED) AS table_bytes,
            CAST(INDEX_LENGTH AS SIGNED) AS index_bytes
        FROM INFORMATION_SCHEMA.TABLES WHERE TABLE_TYPE IN ('BASE TABLE', 'VIEW', 'SYSTEM VERSIONED') AND BINARY TABLE_SCHEMA = BINARY ? AND BINARY TABLE_NAME = BINARY ?")
        .bind(database).bind(table).fetch_optional(pool).await.map_err(driver_error)?
        .ok_or_else(|| AppError::new(ErrorCode::DatabaseObjectNotFound, "The table or view is unavailable. Refresh the catalog."))
}

async fn indexes(pool: &MySqlPool, database: &str, table: &str) -> AppResult<Vec<IndexInfo>> {
    let rows = sqlx::query("SELECT INDEX_NAME AS name, CAST(NON_UNIQUE AS SIGNED) AS non_unique,
            COLUMN_NAME AS column_name, INDEX_TYPE AS method
        FROM INFORMATION_SCHEMA.STATISTICS WHERE BINARY TABLE_SCHEMA = BINARY ? AND BINARY TABLE_NAME = BINARY ?
        ORDER BY BINARY INDEX_NAME, SEQ_IN_INDEX LIMIT 5001")
        .bind(database).bind(table).fetch_all(pool).await.map_err(driver_error)?;
    within(rows.len(), OBJECTS)?;
    let mut indexes = BTreeMap::<String, IndexInfo>::new();
    for row in &rows {
        let name: String = field(row, "name")?;
        let entry = indexes.entry(name.clone()).or_insert(IndexInfo {
            primary: name == "PRIMARY",
            unique: field::<i64>(row, "non_unique")? == 0,
            method: field(row, "method")?,
            definition: String::new(),
            name,
            columns: Vec::new(),
        });
        entry.columns.push(
            field::<Option<String>>(row, "column_name")?
                .unwrap_or_else(|| "(expression)".to_owned()),
        );
    }
    Ok(indexes
        .into_values()
        .map(|mut index| {
            index.definition = format!("{} ({})", index.method, index.columns.join(", "));
            index
        })
        .collect())
}

pub(super) async fn describe(
    engine: Engine,
    pool: &MySqlPool,
    database: &str,
    table: &str,
) -> AppResult<TableStructure> {
    let row = relation(pool, database, table).await?;
    let (rows, keys, indexes) = tokio::try_join!(
        column_rows(pool, database, Some(table)),
        constraints(engine, pool, database, Some(table)),
        indexes(pool, database, table)
    )?;
    within(rows.len(), GRAPH_COLUMNS)?;
    let table_bytes = field::<Option<i64>>(&row, "table_bytes")?;
    let index_bytes = field::<Option<i64>>(&row, "index_bytes")?;
    Ok(TableStructure {
        object: object(engine, database, table.to_owned(), kind(&row)?),
        columns: rows.iter().map(column).collect::<AppResult<_>>()?,
        relationships: keys
            .iter()
            .filter_map(|(source, key)| relationship(source, key))
            .collect(),
        constraints: keys
            .into_iter()
            .filter_map(|(source, key)| {
                (source.database == database && source.name == table).then_some(key)
            })
            .collect(),
        indexes,
        statistics: TableStatistics {
            estimated_rows: field(&row, "estimated_rows")?,
            table_bytes,
            index_bytes,
            total_bytes: table_bytes
                .zip(index_bytes)
                .and_then(|(a, b)| a.checked_add(b)),
            live_rows: None,
            dead_rows: None,
            last_vacuum: None,
            last_analyze: None,
            last_autoanalyze: None,
        },
        definition: None,
    })
}

pub(super) async fn graph(
    engine: Engine,
    pool: &MySqlPool,
    database: &str,
) -> AppResult<SchemaGraph> {
    let (objects, columns, keys) = tokio::try_join!(
        objects(engine, pool, database, true),
        column_rows(pool, database, None),
        constraints(engine, pool, database, None)
    )?;
    let mut tables: BTreeMap<_, _> = objects
        .into_iter()
        .filter(|summary| summary.kind == ObjectKind::Table)
        .map(|table| {
            (
                table.name.clone(),
                SchemaTable {
                    object: table.reference(engine),
                    columns: Vec::new(),
                    keys: Vec::new(),
                },
            )
        })
        .collect();
    within(tables.len(), GRAPH_NODES)?;
    within(columns.len(), GRAPH_COLUMNS)?;
    for row in &columns {
        if let Some(table) = tables.get_mut(field::<&str>(row, "table_name")?) {
            table.columns.push(SchemaColumn {
                name: field(row, "name")?,
                data_type: field(row, "datatype")?,
                nullable: field::<&str>(row, "nullable")? == "YES",
            });
        }
    }
    let mut endpoints = HashSet::new();
    let mut relationships = Vec::new();
    for (source, key) in keys {
        match key.kind {
            ConstraintKind::PrimaryKey | ConstraintKind::Unique if source.database == database => {
                if let Some(table) = tables.get_mut(&source.name) {
                    let kind = if key.kind == ConstraintKind::PrimaryKey {
                        SchemaKeyKind::PrimaryKey
                    } else {
                        SchemaKeyKind::Unique
                    };
                    table.keys.push(SchemaKey {
                        name: key.name,
                        kind,
                        columns: key.columns,
                    });
                }
            }
            ConstraintKind::ForeignKey => {
                let Some(edge) = relationship(&source, &key) else {
                    continue;
                };
                if edge.source_columns.len() != edge.target_columns.len() {
                    return Err(AppError::internal());
                }
                let target = object(
                    engine,
                    &edge.target_schema,
                    edge.target_table,
                    ObjectKind::Table,
                );
                for node in [&source, &target] {
                    if node.database != database || !tables.contains_key(&node.name) {
                        endpoints.insert(node.clone());
                    }
                }
                relationships.push(SchemaRelationship {
                    name: key.name,
                    source,
                    target,
                    columns: edge
                        .source_columns
                        .into_iter()
                        .zip(edge.target_columns)
                        .map(|(source, target)| SchemaColumnPair { source, target })
                        .collect(),
                    origin: RelationshipOrigin::Declared,
                    // MySQL may have accepted historical rows with FOREIGN_KEY_CHECKS off.
                    enforcement: RelationshipEnforcement::Configured,
                    validated: None,
                    cardinality: RelationshipCardinality::Unknown,
                });
            }
            _ => {}
        }
    }
    within(tables.len() + endpoints.len(), GRAPH_NODES)?;
    Ok(SchemaGraph {
        engine,
        database: database.to_owned(),
        schema: None,
        captured_at: chrono::Utc::now().to_rfc3339(),
        tables: tables.into_values().collect(),
        relationships,
    })
}

pub(super) async fn browse(
    dialect: SqlDialect,
    pool: &MySqlPool,
    database: &str,
    request: &TableBrowseRequest,
    protected: bool,
) -> AppResult<BrowseResult> {
    let start = Instant::now();
    let offset = request.offset.unwrap_or(0);
    let limit = request
        .limit
        .unwrap_or(DEFAULT_BROWSE_ROWS)
        .clamp(1, MAX_BROWSE_ROWS);
    if offset > 100_000_000 || request.sort.len() > 8 || request.filters.len() > 16 {
        return Err(AppError::validation(
            "The table browse request exceeds the pagination, sort or filter limit.",
        ));
    }
    let row = relation(pool, database, &request.table).await?;
    if protected
        && (field::<Option<&str>>(&row, "engine")? != Some("InnoDB")
            || field::<&str>(&row, "object_type")? != "BASE TABLE")
    {
        return Err(AppError::new(
            ErrorCode::ReadOnlyConnection,
            "Protected profiles can browse base InnoDB tables only.",
        ));
    }
    let (rows, indexes) = tokio::try_join!(
        column_rows(pool, database, Some(&request.table)),
        indexes(pool, database, &request.table)
    )?;
    let attributes: HashMap<_, _> = rows
        .iter()
        .map(|row| {
            let column = column(row)?;
            Ok((column.name.clone(), column))
        })
        .collect::<AppResult<_>>()?;
    let attribute = |name: &str| {
        attributes
            .get(name)
            .ok_or_else(|| AppError::validation("Choose an existing column."))
    };
    let database = dialect.quote_identifier(database)?;
    let table = dialect.quote_identifier(&request.table)?;
    let mut sql = QueryBuilder::<MySql>::new(format!("SELECT * FROM {database}.{table}"));
    for (index, filter) in request.filters.iter().enumerate() {
        let info = attribute(&filter.column)?;
        let field = dialect.quote_identifier(&filter.column)?;
        sql.push(if index == 0 { " WHERE " } else { " AND " });
        let value = filter.value.as_deref().unwrap_or("");
        if value.len() > 65_536 {
            return Err(AppError::validation("The filter value is too long."));
        }
        match filter.operator {
            FilterOperator::IsNull => {
                sql.push(&field).push(" IS NULL");
            }
            FilterOperator::IsNotNull => {
                sql.push(&field).push(" IS NOT NULL");
            }
            FilterOperator::Contains => {
                sql.push("LOCATE(")
                    .push_bind(value)
                    .push(", CAST(")
                    .push(&field)
                    .push(" AS CHAR)) > 0");
            }
            FilterOperator::StartsWith => {
                sql.push("LOCATE(")
                    .push_bind(value)
                    .push(", CAST(")
                    .push(&field)
                    .push(" AS CHAR)) = 1");
            }
            FilterOperator::EndsWith => {
                sql.push("RIGHT(CAST(")
                    .push(&field)
                    .push(" AS CHAR), CHAR_LENGTH(")
                    .push_bind(value)
                    .push(")) = ")
                    .push_bind(value);
            }
            operator => {
                let operator = match operator {
                    FilterOperator::Eq => " = ",
                    FilterOperator::Neq => " <> ",
                    FilterOperator::Lt => " < ",
                    FilterOperator::Lte => " <= ",
                    FilterOperator::Gt => " > ",
                    FilterOperator::Gte => " >= ",
                    _ => unreachable!(),
                };
                sql.push(&field).push(operator);
                if matches!(
                    info.udt_name.as_str(),
                    "tinyint" | "smallint" | "mediumint" | "int" | "bigint" | "year" | "decimal"
                ) {
                    // Use the literal's precision and scale so MySQL compares the
                    // exact bound value without rounding it to the column's scale.
                    let max_scale = if dialect == SqlDialect::Mariadb {
                        38
                    } else {
                        30
                    };
                    let (precision, scale) = decimal_dimensions(value, max_scale).ok_or_else(|| {
                        AppError::validation(format!(
                            "Enter a decimal filter value with up to 65 digits and {max_scale} decimal places."
                        ))
                    })?;
                    sql.push("CAST(")
                        .push_bind(value)
                        .push(format!(" AS DECIMAL({precision},{scale}))"));
                } else {
                    sql.push_bind(value);
                }
            }
        }
    }
    let mut order = Vec::new();
    let mut used = HashSet::new();
    for sort in &request.sort {
        attribute(&sort.column)?;
        used.insert(sort.column.as_str());
        let name = dialect.quote_identifier(&sort.column)?;
        if let Some(first) = sort.nulls_first {
            order.push(format!(
                "{name} IS NULL {}",
                if first { "DESC" } else { "ASC" }
            ));
        }
        order.push(format!(
            "{name} {}",
            if sort.descending { "DESC" } else { "ASC" }
        ));
    }
    let identity = indexes.iter().find(|index| index.primary).or_else(|| {
        indexes.iter().find(|index| {
            index.unique
                && index
                    .columns
                    .iter()
                    .all(|name| attribute(name).is_ok_and(|column| !column.nullable))
        })
    });
    if let Some(identity) = identity {
        for name in &identity.columns {
            if used.insert(name) {
                order.push(dialect.quote_identifier(name)?);
            }
        }
    }
    if !order.is_empty() {
        sql.push(" ORDER BY ").push(order.join(", "));
    }
    sql.push(" LIMIT ")
        .push_bind(u64::from(limit) + 1)
        .push(" OFFSET ")
        .push_bind(offset);

    let mut connection = pool.acquire().await.map_err(driver_error)?;
    // A timeout drops the physical connection rather than returning a busy stream.
    connection.close_on_drop();
    if protected {
        if dialect == SqlDialect::Mariadb {
            super::connection::verify_read_only_grants(&mut connection, Engine::Mariadb).await?;
        }
        connection
            .execute("START TRANSACTION READ ONLY")
            .await
            .map_err(driver_error)?;
    }
    let mut columns = values::columns(
        connection
            .describe(sql.sql())
            .await
            .map_err(driver_error)?
            .columns(),
    );
    if dialect == SqlDialect::Mariadb {
        // SQLx reports binary-collated text as binary. The browse query selects
        // known table columns, so distinguish text (including JSON) using the catalog.
        for column in &mut columns {
            let Some(info) = attributes.get(&column.name) else {
                continue;
            };
            if !matches!(
                column.type_name.as_str(),
                "BINARY" | "VARBINARY" | "TINYBLOB" | "BLOB" | "MEDIUMBLOB" | "LONGBLOB"
            ) {
                continue;
            }
            let text_kind = match info.udt_name.as_str() {
                "char" => "CHAR",
                "varchar" => "VARCHAR",
                "tinytext" => "TINYTEXT",
                "text" => "TEXT",
                "mediumtext" => "MEDIUMTEXT",
                "longtext" => "LONGTEXT",
                _ => continue,
            };
            column.type_name = text_kind.to_owned();
        }
    }
    let mut stream = sql.build().fetch(&mut *connection);
    let mut rows = Vec::new();
    let mut bytes = 0;
    let mut has_more = false;
    while let Some(row) = stream.try_next().await.map_err(driver_error)? {
        let cells = values::decode(&row, Some(&columns));
        bytes += cells.iter().map(DbValue::estimated_bytes).sum::<usize>();
        if rows.len() >= limit as usize || bytes > MAX_RESULT_BYTES {
            has_more = true;
            break;
        }
        rows.push(cells);
    }
    Ok(BrowseResult {
        columns,
        rows,
        offset,
        limit,
        has_more,
        estimated_total_rows: field(&row, "estimated_rows")?,
        elapsed_ms: start.elapsed().as_millis() as u64,
    })
}

pub(super) fn decimal_dimensions(value: &str, max_scale: usize) -> Option<(usize, usize)> {
    let value = value.strip_prefix(['+', '-']).unwrap_or(value);
    let (whole, fraction) = value.split_once('.').unwrap_or((value, ""));
    let precision = whole.len() + fraction.len();
    let scale = fraction.len();
    ((1..=65).contains(&precision)
        && scale <= max_scale
        && whole
            .bytes()
            .chain(fraction.bytes())
            .all(|byte| byte.is_ascii_digit()))
    .then_some((precision, scale))
}
