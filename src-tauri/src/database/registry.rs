use crate::core::errors::{AppError, AppResult};
use crate::database::adapter::DatabaseAdapter;
use crate::database::adapters::postgres::PostgresAdapter;
use crate::database::capabilities::{self, EngineDefinition};
use crate::database::model::Engine;
use std::collections::HashMap;
use std::sync::Arc;

/// Owns the available engine adapters. Adding an engine means registering one
/// adapter here; the frontend and connection management stay unchanged.
pub struct EngineRegistry {
    adapters: HashMap<Engine, Arc<dyn DatabaseAdapter>>,
}

impl Default for EngineRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl EngineRegistry {
    pub fn new() -> Self {
        let mut adapters: HashMap<Engine, Arc<dyn DatabaseAdapter>> = HashMap::new();
        adapters.insert(Engine::Postgresql, Arc::new(PostgresAdapter::new()));
        Self { adapters }
    }

    pub fn is_available(&self, engine: Engine) -> bool {
        self.adapters.contains_key(&engine)
    }

    pub fn adapter(&self, engine: Engine) -> AppResult<Arc<dyn DatabaseAdapter>> {
        self.adapters
            .get(&engine)
            .cloned()
            .ok_or_else(AppError::unsupported_engine)
    }

    pub fn definition(&self, engine: Engine) -> EngineDefinition {
        let available = self.is_available(engine);
        EngineDefinition {
            id: engine,
            label: engine.label().to_owned(),
            default_port: engine.default_port(),
            available,
            coming_soon: !available,
            capabilities: capabilities::capabilities(engine),
        }
    }

    pub fn definitions(&self) -> Vec<EngineDefinition> {
        Engine::ALL
            .into_iter()
            .map(|engine| self.definition(engine))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_postgresql_is_available() {
        let registry = EngineRegistry::new();
        assert!(registry.is_available(Engine::Postgresql));
        for engine in [
            Engine::Mysql,
            Engine::Mariadb,
            Engine::Sqlite,
            Engine::Sqlserver,
        ] {
            assert!(!registry.is_available(engine));
            assert!(registry.adapter(engine).is_err());
        }
        let definitions = registry.definitions();
        assert_eq!(definitions.len(), 5);
        assert!(definitions.iter().filter(|engine| engine.available).count() == 1);
    }

    #[test]
    fn capabilities_are_engine_specific() {
        let registry = EngineRegistry::new();
        let postgres = registry.definition(Engine::Postgresql);
        assert!(postgres.capabilities.supports_ssl);
        assert!(postgres.capabilities.supports_schemas);

        let sqlite = registry.definition(Engine::Sqlite);
        assert!(!sqlite.capabilities.supports_ssl);
        assert!(!sqlite.capabilities.supports_multiple_databases);
    }
}
