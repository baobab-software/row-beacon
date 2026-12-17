pub mod anomalies;
pub mod connections;
pub mod export;
pub mod investigations;
pub mod preferences;
pub mod query;
pub mod startup;
pub mod verification;
pub mod workspaces;

use crate::core::errors::AppResult;
use crate::core::state::AppState;

pub(crate) async fn resolve_workspace(
    state: &AppState,
    requested: Option<String>,
) -> AppResult<String> {
    let services = state.services()?;
    match requested {
        Some(id) => {
            services.workspaces.get(&id).await?;
            Ok(id)
        }
        None => services.active_workspace_id().await,
    }
}
