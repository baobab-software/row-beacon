use crate::core::errors::{AppError, AppResult};
use crate::database::adapter::DatabaseAdapter;
use crate::database::adapters::mysql::MysqlProtocolAdapter;
use crate::database::adapters::postgres::PostgresAdapter;
use crate::database::capabilities::EngineDefinition;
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
        let postgres = PostgresAdapter::new();
        adapters.insert(postgres.engine(), Arc::new(postgres));
        for adapter in [MysqlProtocolAdapter::MYSQL, MysqlProtocolAdapter::MARIADB] {
            adapters.insert(adapter.engine(), Arc::new(adapter));
        }
        Self { adapters }
    }

    pub fn adapter(&self, engine: Engine) -> AppResult<Arc<dyn DatabaseAdapter>> {
        self.adapters
            .get(&engine)
            .cloned()
            .ok_or_else(AppError::unsupported_engine)
    }

    pub fn definition(&self, engine: Engine) -> EngineDefinition {
        let adapter = self.adapters.get(&engine);
        let available = adapter.is_some();
        EngineDefinition {
            id: engine,
            label: engine.label().to_owned(),
            default_port: engine.default_port(),
            available,
            coming_soon: !available,
            capabilities: adapter
                .map(|adapter| adapter.capabilities())
                .unwrap_or_default(),
            dialect: adapter.map(|adapter| adapter.dialect()),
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
    fn supported_engines_are_available() {
        let registry = EngineRegistry::new();
        assert!(registry.adapter(Engine::Postgresql).is_ok());
        assert!(registry.adapter(Engine::Mysql).is_ok());
        assert_eq!(
            registry.adapter(Engine::Mariadb).unwrap().dialect(),
            crate::database::query::SqlDialect::Mariadb
        );
        for engine in [Engine::Sqlite, Engine::Sqlserver] {
            assert!(registry.adapter(engine).is_err());
        }
        let definitions = registry.definitions();
        assert_eq!(definitions.len(), 5);
        assert!(definitions.iter().filter(|engine| engine.available).count() == 3);
    }

    #[test]
    fn capabilities_are_engine_specific() {
        let registry = EngineRegistry::new();
        let postgres = registry.definition(Engine::Postgresql);
        assert!(postgres.capabilities.supports_ssl);
        assert!(postgres.capabilities.supports_schemas);

        assert_eq!(
            postgres.dialect,
            Some(crate::database::query::SqlDialect::Postgresql)
        );
        for definition in registry
            .definitions()
            .into_iter()
            .filter(|engine| !engine.available)
        {
            assert_eq!(definition.capabilities, Default::default());
            assert_eq!(definition.dialect, None);
        }
    }
}
