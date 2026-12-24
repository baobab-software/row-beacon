use super::{connection::PostgresConnection, errors, values::decode_row};
use crate::core::errors::{AppError, AppResult, ErrorCode};
use crate::database::{metadata::*, model::Engine, query::SqlDialect, values::*};
use futures_util::TryStreamExt;
use sqlx::{Column, Executor, Postgres, QueryBuilder, Row, TypeInfo, postgres::PgRow};
use std::time::Instant;

const USER_SCHEMA: &str = "n.nspname NOT LIKE 'pg\\_%' AND n.nspname <> 'information_schema'";
const RELATION_KIND: &str = "CASE c.relkind WHEN 'v' THEN 'view' WHEN 'm' THEN 'materialized_view'
    WHEN 'S' THEN 'sequence' WHEN 'f' THEN 'foreign_table' ELSE 'table' END";

pub(super) async fn list_databases(connection: &PostgresConnection) -> AppResult<Vec<String>> {
    let pool = connection.pool_for(None).await?;
    sqlx::query_scalar("SELECT datname::text FROM pg_catalog.pg_database
        WHERE datallowconn AND NOT datistemplate AND has_database_privilege(oid, 'CONNECT') ORDER BY datname")
        .fetch_all(&pool).await.map_err(errors::query)
}

pub(super) async fn list_schemas(
    connection: &PostgresConnection,
    database: &str,
) -> AppResult<Vec<String>> {
    let pool = connection.pool_for(Some(database)).await?;
    sqlx::query_scalar(&format!(
        "SELECT nspname::text FROM pg_catalog.pg_namespace n
        WHERE {USER_SCHEMA} AND has_schema_privilege(n.oid, 'USAGE') ORDER BY nspname"
    ))
    .fetch_all(&pool)
    .await
    .map_err(errors::query)
}

pub(super) async fn list_objects(
    connection: &PostgresConnection,
    database: &str,
    schema: Option<&str>,
    relations_only: bool,
) -> AppResult<Vec<ObjectSummary>> {
    let pool = connection.pool_for(Some(database)).await?;
    let rows = sqlx::query(&format!(
        "SELECT current_database()::text AS db, n.nspname::text AS schema, c.relname::text AS name,
                {RELATION_KIND} AS kind, NULL::text AS detail, left(obj_description(c.oid, 'pg_class'), 1024) AS comment
         FROM pg_catalog.pg_class c JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
         WHERE c.relkind IN ('r','p','f','v','m','S') AND (NOT $2 OR c.relkind <> 'S') AND ($1 = n.nspname OR ($1 IS NULL AND {USER_SCHEMA}))
           AND has_schema_privilege(n.oid, 'USAGE')
         UNION ALL
         SELECT current_database()::text, n.nspname::text, p.proname::text,
                CASE p.prokind WHEN 'p' THEN 'procedure' ELSE 'function' END,
                pg_get_function_identity_arguments(p.oid), left(obj_description(p.oid, 'pg_proc'), 1024)
         FROM pg_catalog.pg_proc p JOIN pg_catalog.pg_namespace n ON n.oid = p.pronamespace
         WHERE NOT $2 AND p.prokind IN ('f','p') AND ($1 = n.nspname OR ($1 IS NULL AND {USER_SCHEMA}))
           AND has_schema_privilege(n.oid, 'USAGE')
         ORDER BY schema, kind, name, detail LIMIT 5000"))
        .bind(schema).bind(relations_only).fetch_all(&pool).await.map_err(errors::query)?;
    rows.into_iter()
        .map(|row| {
            let kind: &str = row.get("kind");
            let kind = ObjectKind::from_str(kind).ok_or_else(AppError::internal)?;
            let mut object = ObjectSummary {
                id: String::new(),
                database: row.get("db"),
                schema: row.get("schema"),
                name: row.get("name"),
                kind,
                detail: row.get("detail"),
                comment: row.get("comment"),
            };
            object.id = object.reference(Engine::Postgresql).stable_id();
            if let Some(detail) = &object.detail {
                object.id.push('/');
                object.id.push_str(
                    &url::form_urlencoded::byte_serialize(detail.as_bytes()).collect::<String>(),
                );
            }
            Ok(object)
        })
        .collect()
}

const CONSTRAINTS: &str = "SELECT con.conname::text AS name, con.contype::text AS kind,
    src.nspname::text AS source_schema, c.relname::text AS source_table,
    dst.nspname::text AS target_schema, d.relname::text AS target_table,
    ARRAY(SELECT a.attname::text FROM unnest(con.conkey) WITH ORDINALITY AS k(num, pos)
      JOIN pg_catalog.pg_attribute a ON a.attrelid = con.conrelid AND a.attnum = k.num ORDER BY k.pos) AS columns,
    ARRAY(SELECT a.attname::text FROM unnest(con.confkey) WITH ORDINALITY AS k(num, pos)
      JOIN pg_catalog.pg_attribute a ON a.attrelid = con.confrelid AND a.attnum = k.num ORDER BY k.pos) AS target_columns,
    pg_get_constraintdef(con.oid, true) AS definition,
    con.confupdtype::text AS update_action, con.confdeltype::text AS delete_action
    FROM pg_catalog.pg_constraint con
    JOIN pg_catalog.pg_class c ON c.oid = con.conrelid
    JOIN pg_catalog.pg_namespace src ON src.oid = c.relnamespace
    LEFT JOIN pg_catalog.pg_class d ON d.oid = con.confrelid
    LEFT JOIN pg_catalog.pg_namespace dst ON dst.oid = d.relnamespace";

fn action(code: &str) -> Option<String> {
    Some(
        match code {
            "a" => "NO ACTION",
            "r" => "RESTRICT",
            "c" => "CASCADE",
            "n" => "SET NULL",
            "d" => "SET DEFAULT",
            _ => return None,
        }
        .to_owned(),
    )
}

fn relationship(row: &PgRow) -> ForeignKeyRelationship {
    let source_schema: String = row.get("source_schema");
    let source_table: String = row.get("source_table");
    let constraint_name: String = row.get("name");
    let id = [&source_schema, &source_table, &constraint_name]
        .map(|part| url::form_urlencoded::byte_serialize(part.as_bytes()).collect::<String>())
        .join("/");
    ForeignKeyRelationship {
        id,
        constraint_name,
        source_schema,
        source_table,
        source_columns: row.get("columns"),
        target_schema: row.get("target_schema"),
        target_table: row.get("target_table"),
        target_columns: row.get("target_columns"),
        on_update: action(row.get("update_action")),
        on_delete: action(row.get("delete_action")),
    }
}

pub(super) async fn list_relationships(
    connection: &PostgresConnection,
    database: &str,
    schema: Option<&str>,
) -> AppResult<Vec<ForeignKeyRelationship>> {
    let pool = connection.pool_for(Some(database)).await?;
    let rows = sqlx::query(&format!("{CONSTRAINTS} WHERE con.contype = 'f' AND ($1::text IS NULL OR src.nspname = $1)
        AND has_schema_privilege(src.oid, 'USAGE') ORDER BY src.nspname, c.relname, con.conname LIMIT 5000"))
        .bind(schema).fetch_all(&pool).await.map_err(errors::query)?;
    Ok(rows.iter().map(relationship).collect())
}

pub(super) async fn describe_table(
    connection: &PostgresConnection,
    database: &str,
    schema: &str,
    table: &str,
) -> AppResult<TableStructure> {
    let pool = connection.pool_for(Some(database)).await?;
    let info = sqlx::query(&format!("SELECT c.oid, current_database()::text AS db, {RELATION_KIND} AS kind,
        CASE WHEN c.reltuples >= 0 THEN c.reltuples::bigint END AS estimate,
        CASE WHEN c.relkind IN ('r','p','m') THEN pg_total_relation_size(c.oid) END AS total_bytes,
        CASE WHEN c.relkind IN ('r','p','m') THEN pg_table_size(c.oid) END AS table_bytes,
        CASE WHEN c.relkind IN ('r','p','m') THEN pg_indexes_size(c.oid) END AS index_bytes,
        CASE WHEN c.relkind IN ('v','m') THEN pg_get_viewdef(c.oid, true) END AS definition,
        s.n_live_tup, s.n_dead_tup, s.last_vacuum::text, s.last_analyze::text, s.last_autoanalyze::text
      FROM pg_catalog.pg_class c JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
      LEFT JOIN pg_catalog.pg_stat_all_tables s ON s.relid = c.oid
      WHERE n.nspname = $1 AND c.relname = $2 AND c.relkind IN ('r','p','f','v','m')
      AND has_schema_privilege(n.oid, 'USAGE')"))
        .bind(schema).bind(table).fetch_optional(&pool).await.map_err(errors::query)?
        .ok_or_else(|| AppError::new(ErrorCode::DatabaseObjectNotFound, "The table or view is unavailable. Refresh the schema."))?;
    let oid: sqlx::postgres::types::Oid = info.get("oid");
    let columns = sqlx::query("SELECT a.attname::text AS name, a.attnum::int AS ordinal, format_type(a.atttypid, a.atttypmod) AS datatype,
        t.typname::text AS udt, NOT (a.attnotnull OR t.typnotnull) AS nullable, pg_get_expr(d.adbin, d.adrelid) AS default_value,
        a.attidentity <> '' AS identity, a.attgenerated <> '' AS generated,
        EXISTS (SELECT FROM pg_catalog.pg_constraint ck WHERE ck.conrelid = a.attrelid
            AND ck.contype = 'p' AND a.attnum = ANY(ck.conkey)) AS primary,
        information_schema._pg_char_max_length(a.atttypid, a.atttypmod)::bigint AS character_limit,
        information_schema._pg_numeric_precision(a.atttypid, a.atttypmod) AS precision,
        information_schema._pg_numeric_scale(a.atttypid, a.atttypmod) AS scale,
        col_description(a.attrelid, a.attnum) AS comment
      FROM pg_catalog.pg_attribute a JOIN pg_catalog.pg_type t ON t.oid = a.atttypid
      LEFT JOIN pg_catalog.pg_attrdef d ON d.adrelid = a.attrelid AND d.adnum = a.attnum
      WHERE a.attrelid = $1 AND a.attnum > 0 AND NOT a.attisdropped ORDER BY a.attnum")
        .bind(oid).fetch_all(&pool).await.map_err(errors::query)?
        .iter().map(|r| ColumnInfo {
            name: r.get("name"), ordinal: r.get("ordinal"), data_type: r.get("datatype"),
            udt_name: r.get("udt"), nullable: r.get("nullable"), default_value: r.get("default_value"),
            is_identity: r.get("identity"), is_generated: r.get("generated"), is_primary_key: r.get("primary"),
            character_maximum_length: r.get("character_limit"), numeric_precision: r.get("precision"),
            numeric_scale: r.get("scale"), comment: r.get("comment"),
        }).collect();
    let constraint_rows = sqlx::query(&format!(
        "{CONSTRAINTS} WHERE con.conrelid = $1 OR con.confrelid = $1 ORDER BY con.conname"
    ))
    .bind(oid)
    .fetch_all(&pool)
    .await
    .map_err(errors::query)?;
    let constraints = constraint_rows
        .iter()
        .filter(|r| {
            r.get::<&str, _>("source_schema") == schema && r.get::<&str, _>("source_table") == table
        })
        .map(|r| ConstraintInfo {
            name: r.get("name"),
            kind: match r.get::<&str, _>("kind") {
                "p" => ConstraintKind::PrimaryKey,
                "f" => ConstraintKind::ForeignKey,
                "u" => ConstraintKind::Unique,
                "c" => ConstraintKind::Check,
                "x" => ConstraintKind::Exclusion,
                _ => ConstraintKind::Other,
            },
            columns: r.get("columns"),
            definition: r.get("definition"),
            referenced_schema: r.get("target_schema"),
            referenced_table: r.get("target_table"),
            referenced_columns: r.get("target_columns"),
            on_update: action(r.get("update_action")),
            on_delete: action(r.get("delete_action")),
        })
        .collect();
    let indexes = sqlx::query("SELECT c.relname::text AS name, i.indisunique, i.indisprimary, am.amname::text AS method,
        pg_get_indexdef(i.indexrelid) AS definition,
        ARRAY(SELECT pg_get_indexdef(i.indexrelid, k, true) FROM generate_series(1, i.indnatts) AS k) AS columns
      FROM pg_catalog.pg_index i JOIN pg_catalog.pg_class c ON c.oid = i.indexrelid
      JOIN pg_catalog.pg_am am ON am.oid = c.relam WHERE i.indrelid = $1 ORDER BY c.relname")
        .bind(oid).fetch_all(&pool).await.map_err(errors::query)?
        .iter().map(|r| IndexInfo {
            name: r.get("name"), unique: r.get("indisunique"), primary: r.get("indisprimary"),
            method: r.get("method"), definition: r.get("definition"), columns: r.get("columns"),
        }).collect();
    Ok(TableStructure {
        object: ObjectRef {
            engine: Engine::Postgresql,
            database: info.get("db"),
            schema: schema.to_owned(),
            name: table.to_owned(),
            kind: ObjectKind::from_str(info.get("kind")).ok_or_else(AppError::internal)?,
        },
        columns,
        indexes,
        constraints,
        relationships: constraint_rows
            .iter()
            .filter(|r| r.get::<&str, _>("kind") == "f")
            .map(relationship)
            .collect(),
        statistics: TableStatistics {
            estimated_rows: info.get("estimate"),
            total_bytes: info.get("total_bytes"),
            table_bytes: info.get("table_bytes"),
            index_bytes: info.get("index_bytes"),
            live_rows: info.get("n_live_tup"),
            dead_rows: info.get("n_dead_tup"),
            last_vacuum: info.get("last_vacuum"),
            last_analyze: info.get("last_analyze"),
            last_autoanalyze: info.get("last_autoanalyze"),
        },
        definition: info.get("definition"),
    })
}

// Only known builtin type names enter generated casts. User input remains a
// bound text parameter and PostgreSQL performs conversion and comparison.
fn comparison_type(type_name: &str) -> Option<&'static str> {
    Some(match type_name {
        "INT2" => "int2",
        "INT4" => "int4",
        "INT8" => "int8",
        "FLOAT4" => "float4",
        "FLOAT8" => "float8",
        "NUMERIC" => "numeric",
        "DATE" => "date",
        "TIME" => "time",
        "TIMESTAMP" => "timestamp",
        "TIMESTAMPTZ" => "timestamptz",
        "UUID" => "uuid",
        "BOOL" => "bool",
        "TEXT" => "text",
        _ => return None,
    })
}

pub(super) async fn browse_table(
    connection: &PostgresConnection,
    request: &TableBrowseRequest,
) -> AppResult<BrowseResult> {
    let started = Instant::now();
    let schema = SqlDialect::Postgresql.quote_identifier(&request.schema)?;
    let table = SqlDialect::Postgresql.quote_identifier(&request.table)?;
    let offset = request.offset.unwrap_or_default();
    let limit = request
        .limit
        .unwrap_or(DEFAULT_BROWSE_ROWS)
        .clamp(1, MAX_BROWSE_ROWS);
    if offset > 100_000_000 || request.sort.len() > 8 || request.filters.len() > 16 {
        return Err(AppError::validation(
            "The table browse request exceeds the pagination, sort or filter limit.",
        ));
    }
    let pool = connection.pool_for(request.database.as_deref()).await?;
    let mut db = pool.begin().await.map_err(errors::connect)?;
    sqlx::query("SET TRANSACTION READ ONLY")
        .execute(&mut *db)
        .await
        .map_err(errors::query)?;
    let source = format!("SELECT * FROM {schema}.{table}");
    let columns: Vec<ColumnMeta> = db
        .describe(&source)
        .await
        .map_err(errors::query)?
        .columns()
        .iter()
        .map(|column| ColumnMeta {
            name: column.name().to_owned(),
            type_name: column.type_info().name().to_owned(),
        })
        .collect();
    let attribute = |name: &str| {
        columns
            .iter()
            .find(|column| column.name == name)
            .ok_or_else(|| {
                AppError::validation("The filter or sort column is unavailable. Refresh the table.")
            })
    };
    let mut query = QueryBuilder::<Postgres>::new(source);

    for (index, filter) in request.filters.iter().enumerate() {
        let field = attribute(&filter.column)?;
        let column = SqlDialect::Postgresql.quote_identifier(&field.name)?;
        query
            .push(if index == 0 { " WHERE " } else { " AND " })
            .push(column);
        match filter.operator {
            FilterOperator::IsNull => {
                query.push(" IS NULL");
            }
            FilterOperator::IsNotNull => {
                query.push(" IS NOT NULL");
            }
            operator => {
                let value = filter
                    .value
                    .as_deref()
                    .filter(|v| v.len() <= 4096 && !v.contains('\0'))
                    .ok_or_else(|| {
                        AppError::validation("Enter a filter value of up to 4096 bytes.")
                    })?;
                match operator {
                    FilterOperator::Contains
                    | FilterOperator::StartsWith
                    | FilterOperator::EndsWith => {
                        let escaped = value
                            .replace('\\', "\\\\")
                            .replace('%', "\\%")
                            .replace('_', "\\_");
                        let pattern = match operator {
                            FilterOperator::Contains => format!("%{escaped}%"),
                            FilterOperator::StartsWith => format!("{escaped}%"),
                            _ => format!("%{escaped}"),
                        };
                        query.push("::text ILIKE ").push_bind(pattern);
                    }
                    _ => {
                        let operation = match operator {
                            FilterOperator::Eq => " = ",
                            FilterOperator::Neq => " <> ",
                            FilterOperator::Lt => " < ",
                            FilterOperator::Lte => " <= ",
                            FilterOperator::Gt => " > ",
                            FilterOperator::Gte => " >= ",
                            _ => unreachable!(),
                        };
                        if let Some(data_type) = comparison_type(&field.type_name) {
                            query
                                .push(operation)
                                .push_bind(value)
                                .push("::text::pg_catalog.")
                                .push(data_type);
                        } else {
                            query.push("::text").push(operation).push_bind(value);
                        }
                    }
                }
            }
        }
    }
    let mut order = Vec::new();
    for sort in &request.sort {
        let column = SqlDialect::Postgresql.quote_identifier(&attribute(&sort.column)?.name)?;
        let direction = if sort.descending { "DESC" } else { "ASC" };
        let nulls = match sort.nulls_first {
            Some(true) => " NULLS FIRST",
            Some(false) => " NULLS LAST",
            None => "",
        };
        order.push(format!("{column} {direction}{nulls}"));
    }
    let stable_keys: Vec<String> = sqlx::query_scalar("SELECT a.attname::text FROM pg_catalog.pg_index i
        JOIN pg_catalog.pg_class c ON c.oid = i.indrelid JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
        JOIN unnest(i.indkey) WITH ORDINALITY k(num, pos) ON true
        JOIN pg_catalog.pg_attribute a ON a.attrelid = c.oid AND a.attnum = k.num
        WHERE i.indisprimary AND k.pos <= i.indnkeyatts AND n.nspname = $1 AND c.relname = $2 ORDER BY k.pos")
        .bind(&request.schema).bind(&request.table).fetch_all(&mut *db).await.map_err(errors::query)?;
    for key in stable_keys {
        if !request.sort.iter().any(|sort| sort.column == key) {
            order.push(SqlDialect::Postgresql.quote_identifier(&key)?);
        }
    }
    if !order.is_empty() {
        query.push(" ORDER BY ").push(order.join(", "));
    }
    query
        .push(" LIMIT ")
        .push_bind(i64::from(limit) + 1)
        .push(" OFFSET ")
        .push_bind(offset as i64);
    let mut rows = Vec::new();
    let mut bytes = 0;
    let mut has_more = false;
    let mut stream = query.build().fetch(&mut *db);
    while let Some(row) = stream.try_next().await.map_err(errors::query)? {
        if rows.len() == limit as usize {
            has_more = true;
            break;
        }
        let values = decode_row(&row);
        bytes += values.iter().map(DbValue::estimated_bytes).sum::<usize>();
        if bytes > MAX_RESULT_BYTES {
            if rows.is_empty() {
                return Err(AppError::validation(
                    "One row exceeds the preview size limit.",
                ));
            }
            has_more = true;
            break;
        }
        rows.push(values);
    }
    drop(stream);
    db.rollback().await.map_err(errors::query)?;
    Ok(BrowseResult {
        columns,
        rows,
        offset,
        limit,
        has_more,
        estimated_total_rows: None,
        elapsed_ms: started.elapsed().as_millis() as u64,
    })
}
