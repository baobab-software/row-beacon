use crate::core::{
    errors::{AppError, AppResult},
    state::{AppState, Services},
};
use crate::database::{
    adapter::DatabaseConnection,
    metadata::{
        BrowseResult, FilterOperator, FilterSpec, ForeignKeyRelationship, SortSpec,
        TableBrowseRequest, TableStructure,
    },
};
use crate::features::investigations::{
    self, Entry, EntryBody, Investigation, InvestigationInput, KeyPart, RecordRef,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tauri::State;

async fn context(state: &AppState) -> AppResult<(Arc<Services>, String)> {
    let services = state.services()?;
    let workspace = services.active_workspace_id().await?;
    Ok((services, workspace))
}

#[tauri::command]
pub async fn investigation_list(
    state: State<'_, AppState>,
    offset: u32,
) -> AppResult<Vec<Investigation>> {
    let (services, workspace) = context(&state).await?;
    investigations::list(services.storage.pool(), &workspace, offset).await
}

#[tauri::command]
pub async fn investigation_get(state: State<'_, AppState>, id: String) -> AppResult<Investigation> {
    let (services, workspace) = context(&state).await?;
    investigations::get(services.storage.pool(), &workspace, &id).await
}

#[tauri::command]
pub async fn investigation_save(
    state: State<'_, AppState>,
    input: InvestigationInput,
) -> AppResult<Investigation> {
    let (services, workspace) = context(&state).await?;
    investigations::save(services.storage.pool(), &workspace, input).await
}

#[tauri::command]
pub async fn investigation_delete(
    state: State<'_, AppState>,
    id: String,
    confirmed: bool,
) -> AppResult<()> {
    if !confirmed {
        return Err(AppError::validation(
            "Confirm deletion of the investigation.",
        ));
    }
    let (services, workspace) = context(&state).await?;
    investigations::remove(services.storage.pool(), &workspace, &id).await
}

#[tauri::command]
pub async fn investigation_entries(
    state: State<'_, AppState>,
    id: String,
    kind: String,
    offset: u32,
) -> AppResult<Vec<Entry>> {
    let (services, workspace) = context(&state).await?;
    investigations::entries(
        services.storage.pool(),
        &workspace,
        &id,
        &kind,
        offset.min(2000),
    )
    .await
}

#[tauri::command]
pub async fn investigation_save_entry(
    state: State<'_, AppState>,
    case: String,
    id: Option<String>,
    body: EntryBody,
    verify: bool,
) -> AppResult<String> {
    let (services, workspace) = context(&state).await?;
    match &body {
        EntryBody::Activity { .. } | EntryBody::Query { .. } | EntryBody::QueryBookmark { .. } => {
            return Err(AppError::validation(
                "These entries come from application activity.",
            ));
        }
        EntryBody::Bookmark { record, .. } => {
            let (connection, associated_id) = connection(&services, &workspace, &case).await?;
            if associated_id != record.connection_id {
                return Err(AppError::validation(
                    "This record belongs to another connection.",
                ));
            }
            let (result, _) = locate(connection.as_ref(), record).await?;
            if result.rows.len() != 1 {
                return Err(AppError::validation("The record is no longer available."));
            }
        }
        _ => {}
    }
    investigations::save_entry(services.storage.pool(), &workspace, &case, id, body, verify).await
}

#[tauri::command]
pub async fn investigation_bookmark_query(
    state: State<'_, AppState>,
    case: String,
    query_id: String,
) -> AppResult<()> {
    let (services, workspace) = context(&state).await?;
    let stored: Option<String> = sqlx::query_scalar("SELECT e.body FROM investigation_entries e JOIN investigations i ON i.id=e.investigation_id
        WHERE e.id=? AND e.kind='query' AND e.investigation_id=? AND i.workspace_id=?")
        .bind(&query_id).bind(&case).bind(&workspace).fetch_optional(services.storage.pool()).await.map_err(|_| AppError::storage())?;
    let stored = stored.ok_or_else(|| AppError::validation("The execution is unavailable."))?;
    let EntryBody::Query {
        name, execution_id, ..
    } = serde_json::from_str(&stored).map_err(|_| AppError::storage())?
    else {
        return Err(AppError::storage());
    };
    investigations::save_entry(
        services.storage.pool(),
        &workspace,
        &case,
        None,
        EntryBody::QueryBookmark {
            query_id,
            name,
            execution_id,
        },
        false,
    )
    .await?;
    Ok(())
}

#[tauri::command]
pub async fn investigation_delete_entry(
    state: State<'_, AppState>,
    case: String,
    id: String,
) -> AppResult<()> {
    let (services, workspace) = context(&state).await?;
    investigations::delete_entry(services.storage.pool(), &workspace, &case, &id).await
}

pub(super) async fn connection(
    services: &Services,
    workspace: &str,
    case: &str,
) -> AppResult<(Arc<dyn DatabaseConnection>, String)> {
    let investigation = investigations::get(services.storage.pool(), workspace, case).await?;
    if investigation.status == "archived" {
        return Err(AppError::validation(
            "Reopen the archived investigation to access live records.",
        ));
    }
    let id = investigation.connection_id.ok_or_else(|| {
        AppError::validation("Associate a read-only PostgreSQL connection first.")
    })?;
    let profile = services.connections.profile(workspace, &id).await?;
    if !profile.config.read_only {
        return Err(AppError::validation(
            "The investigation requires a read-only connection.",
        ));
    }
    let connection = services.connections.live_connection(workspace, &id).await?;
    if !connection.capabilities().supports_investigations {
        return Err(AppError::validation(
            "Investigations are unavailable for this database engine.",
        ));
    }
    connection.check_investigation_role().await?;
    Ok((connection, id))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordPage {
    data: BrowseResult,
    records: Vec<Option<RecordRef>>,
    relationships: Vec<ForeignKeyRelationship>,
}

fn page(data: BrowseResult, metadata: TableStructure, id: &str) -> RecordPage {
    let positions = investigations::key_columns(&metadata).and_then(|keys| {
        keys.iter()
            .map(|key| {
                data.columns
                    .iter()
                    .position(|column| column.name == *key)
                    .map(|position| (key, position))
            })
            .collect::<Option<Vec<_>>>()
    });
    let records = data
        .rows
        .iter()
        .map(|row| {
            let key = positions
                .as_ref()?
                .iter()
                .map(|(column, position)| {
                    Some(KeyPart {
                        column: (*column).clone(),
                        value: investigations::exact_value(row.get(*position)?)?,
                    })
                })
                .collect::<Option<Vec<_>>>()?;
            if key.is_empty() {
                return None;
            }
            Some(RecordRef {
                connection_id: id.to_owned(),
                database: metadata.object.database.clone(),
                schema: metadata.object.schema.clone(),
                table: metadata.object.name.clone(),
                key,
            })
        })
        .collect();
    RecordPage {
        data,
        records,
        relationships: metadata.relationships,
    }
}

async fn locate(
    connection: &dyn DatabaseConnection,
    record: &RecordRef,
) -> AppResult<(BrowseResult, TableStructure)> {
    let metadata = table(connection, &record.database, &record.schema, &record.table).await?;
    let valid = investigations::key_columns(&metadata).is_some_and(|columns| {
        columns.len() == record.key.len()
            && !columns.is_empty()
            && columns
                .iter()
                .zip(&record.key)
                .all(|(column, value)| column == &value.column)
    });
    if !valid {
        return Err(AppError::validation(
            "The saved key no longer matches a declared record identity.",
        ));
    }
    let filters = record
        .key
        .iter()
        .map(|part| filter(part.column.clone(), part.value.clone()))
        .collect();
    let data = connection
        .browse_table(&TableBrowseRequest {
            database: Some(record.database.clone()),
            schema: record.schema.clone(),
            table: record.table.clone(),
            offset: None,
            limit: Some(2),
            sort: vec![],
            filters,
        })
        .await?;
    if data.rows.len() > 1 {
        return Err(AppError::validation("Multiple rows matched the saved key."));
    }
    Ok((data, metadata))
}

async fn table(
    connection: &dyn DatabaseConnection,
    database: &str,
    schema: &str,
    relation: &str,
) -> AppResult<TableStructure> {
    for (value, kind) in [
        (database, "database"),
        (schema, "schema"),
        (relation, "table"),
    ] {
        crate::database::query::validate_identifier(value, kind)?;
    }
    let metadata = connection
        .describe_table(database, schema, relation)
        .await?;
    if metadata.object.kind != crate::database::metadata::ObjectKind::Table {
        return Err(AppError::validation(
            "Investigation record reads support PostgreSQL tables.",
        ));
    }
    Ok(metadata)
}

fn filter(column: String, value: String) -> FilterSpec {
    FilterSpec {
        column,
        operator: FilterOperator::Eq,
        value: Some(value),
    }
}

#[derive(Deserialize)]
#[serde(
    tag = "action",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum RecordAction {
    Search {
        database: String,
        schema: String,
        table: String,
        column: String,
        value: String,
        text: bool,
        offset: u64,
    },
    Inspect {
        record: RecordRef,
    },
    Related {
        record: RecordRef,
        relationship_id: String,
        incoming: bool,
        offset: u64,
    },
    Timeline {
        database: String,
        schema: String,
        table: String,
        timestamp: String,
        from: Option<String>,
        until: Option<String>,
        descending: bool,
        offset: u64,
    },
}

#[tauri::command]
pub async fn investigation_records(
    state: State<'_, AppState>,
    case: String,
    request: RecordAction,
) -> AppResult<RecordPage> {
    let (services, workspace) = context(&state).await?;
    let (connection, id) = connection(&services, &workspace, &case).await?;
    let operation = async {
        match request {
            RecordAction::Inspect { record } => {
                if record.connection_id != id {
                    return Err(AppError::validation("Record connection mismatch."));
                }
                let (data, metadata) = locate(connection.as_ref(), &record).await?;
                Ok(page(data, metadata, &id))
            }
            RecordAction::Search {
                database,
                schema,
                table: name,
                column,
                value,
                text,
                offset,
            } => {
                if value.is_empty() {
                    return Err(AppError::validation("Enter a value to search for."));
                }
                let metadata = table(connection.as_ref(), &database, &schema, &name).await?;
                let mut predicate = filter(column, value);
                if text {
                    predicate.operator = FilterOperator::Contains;
                }
                let data = connection
                    .browse_table(&TableBrowseRequest {
                        database: Some(database),
                        schema,
                        table: name,
                        offset: Some(offset),
                        limit: Some(25),
                        sort: vec![],
                        filters: vec![predicate],
                    })
                    .await?;
                Ok(page(data, metadata, &id))
            }
            RecordAction::Timeline {
                database,
                schema,
                table: name,
                timestamp,
                from,
                until,
                descending,
                offset,
            } => {
                let metadata = table(connection.as_ref(), &database, &schema, &name).await?;
                if !metadata.columns.iter().any(|column| {
                    column.name == timestamp
                        && matches!(
                            column.udt_name.as_str(),
                            "timestamp" | "timestamptz" | "date"
                        )
                }) {
                    return Err(AppError::validation("Choose a date or timestamp column."));
                }
                let mut filters = vec![FilterSpec {
                    column: timestamp.clone(),
                    operator: FilterOperator::IsNotNull,
                    value: None,
                }];
                for (bound, operator) in [(from, FilterOperator::Gte), (until, FilterOperator::Lt)]
                {
                    if let Some(value) = bound {
                        if value.len() > 48 {
                            return Err(AppError::validation("Enter a valid date or timestamp."));
                        }
                        filters.push(FilterSpec {
                            column: timestamp.clone(),
                            operator,
                            value: Some(value),
                        });
                    }
                }
                let data = connection
                    .browse_table(&TableBrowseRequest {
                        database: Some(database),
                        schema,
                        table: name,
                        offset: Some(offset),
                        limit: Some(25),
                        sort: vec![SortSpec {
                            column: timestamp,
                            descending,
                            nulls_first: Some(false),
                        }],
                        filters,
                    })
                    .await?;
                Ok(page(data, metadata, &id))
            }
            RecordAction::Related {
                record,
                relationship_id,
                incoming,
                offset,
            } => {
                if record.connection_id != id {
                    return Err(AppError::validation("Record connection mismatch."));
                }
                let (source, metadata) = locate(connection.as_ref(), &record).await?;
                let row = source
                    .rows
                    .first()
                    .ok_or_else(|| AppError::validation("The source record has disappeared."))?;
                let edge = metadata
                    .relationships
                    .iter()
                    .find(|edge| edge.id == relationship_id)
                    .ok_or_else(|| {
                        AppError::validation("The database relationship has changed.")
                    })?;
                let (from_schema, from_table, from_keys, to_schema, to_table, to_keys) = if incoming
                {
                    (
                        &edge.target_schema,
                        &edge.target_table,
                        &edge.target_columns,
                        &edge.source_schema,
                        &edge.source_table,
                        &edge.source_columns,
                    )
                } else {
                    (
                        &edge.source_schema,
                        &edge.source_table,
                        &edge.source_columns,
                        &edge.target_schema,
                        &edge.target_table,
                        &edge.target_columns,
                    )
                };
                if from_schema != &record.schema
                    || from_table != &record.table
                    || from_keys.is_empty()
                    || from_keys.len() != to_keys.len()
                {
                    return Err(AppError::validation(
                        "Choose a declared relationship from this record.",
                    ));
                }
                let filters = from_keys
                    .iter()
                    .zip(to_keys)
                    .map(|(from, to)| {
                        let index = source
                            .columns
                            .iter()
                            .position(|column| column.name == *from)?;
                        Some(filter(
                            to.clone(),
                            investigations::exact_value(row.get(index)?)?,
                        ))
                    })
                    .collect::<Option<Vec<_>>>()
                    .ok_or_else(|| {
                        AppError::validation(
                            "This relationship contains NULL or an unsupported key value.",
                        )
                    })?;
                let metadata =
                    table(connection.as_ref(), &record.database, to_schema, to_table).await?;
                let data = connection
                    .browse_table(&TableBrowseRequest {
                        database: Some(record.database),
                        schema: to_schema.clone(),
                        table: to_table.clone(),
                        offset: Some(offset),
                        limit: Some(25),
                        sort: vec![],
                        filters,
                    })
                    .await?;
                Ok(page(data, metadata, &id))
            }
        }
    };
    tokio::time::timeout(std::time::Duration::from_secs(15), operation)
        .await
        .map_err(|_| {
            AppError::validation("The record request timed out. Narrow the search and try again.")
        })?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::{
        adapter::DatabaseAdapter, adapters::postgres::PostgresAdapter, model::SslMode,
        query::QueryRequest,
    };

    #[tokio::test]
    async fn postgres_investigation_follows_composite_identity_and_runs_read_only() {
        let Ok(url) = std::env::var("ROWBEACON_POSTGRES_URL") else {
            return;
        };
        let parsed = crate::features::connections::validation::parse_connection_url(&url).unwrap();
        let mut config = parsed.config;
        config.ssl_mode = SslMode::Disable;
        config.read_only = true;
        let admin = PostgresAdapter
            .connect(&config, &parsed.password.unwrap_or_default())
            .await
            .unwrap();
        assert!(admin.check_investigation_role().await.is_err());
        config.username = "rowbeacon_readonly".to_owned();
        let connection = PostgresAdapter
            .connect(&config, "rowbeacon_readonly")
            .await
            .unwrap();
        connection.check_investigation_role().await.unwrap();
        let query = |sql: &str| QueryRequest {
            sql: sql.to_owned(),
            database: Some(config.database.clone()),
            schema: None,
            explain: false,
            execution_id: uuid::Uuid::new_v4().to_string(),
            max_rows: None,
            timeout_ms: None,
        };
        let started = std::time::Instant::now();
        let duplicate = connection.execute_investigation(query(
            "SELECT pg_catalog.count(*) FROM public.payments WHERE payment_reference = 'SYN-PAY-DUP-001'"
        )).await.unwrap();
        assert!(
            duplicate.rows[0][0]
                .to_plain_text()
                .unwrap()
                .parse::<u64>()
                .unwrap()
                > 1
        );
        eprintln!(
            "investigation duplicate-reference query: {} µs",
            started.elapsed().as_micros()
        );
        let result = connection
            .execute_investigation(query("SELECT pg_catalog.count(*) FROM public.payments"))
            .await
            .unwrap();
        assert_eq!(result.rows.len(), 1);
        assert!(
            connection
                .execute_investigation(query("SELECT public.order_total(1)"))
                .await
                .is_err()
        );
        assert!(
            connection
                .execute_investigation(query("DELETE FROM public.payments"))
                .await
                .is_err()
        );
        assert!(
            connection
                .execute_investigation(query("SELECT 1; SELECT 2"))
                .await
                .is_err()
        );
        let structure = table(
            connection.as_ref(),
            &config.database,
            "investigation_demo",
            "order_items",
        )
        .await
        .unwrap();
        assert_eq!(
            investigations::key_columns(&structure).unwrap(),
            &["order_id", "line_no"]
        );
        let rel = structure
            .relationships
            .iter()
            .find(|relationship| relationship.source_table == "item_reviews")
            .unwrap();
        assert_eq!(rel.target_columns, vec!["order_id", "line_no"]);
        let data = connection
            .browse_table(&TableBrowseRequest {
                database: Some(config.database.clone()),
                schema: "investigation_demo".to_owned(),
                table: "order_items".to_owned(),
                offset: None,
                limit: Some(1),
                sort: vec![],
                filters: vec![],
            })
            .await
            .unwrap();
        let loaded = page(data, structure, "fixture");
        let record = loaded.records[0].as_ref().unwrap();
        assert_eq!(record.key.len(), 2);
        let (found, _) = locate(connection.as_ref(), record).await.unwrap();
        assert_eq!(found.rows.len(), 1);
    }
}
