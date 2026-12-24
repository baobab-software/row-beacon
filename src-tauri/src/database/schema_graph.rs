use crate::database::metadata::ObjectRef;
use crate::database::model::Engine;
use serde::{Deserialize, Serialize};

/// Catalog metadata scoped to one database and optionally one schema.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SchemaGraph {
    pub engine: Engine,
    pub database: String,
    pub schema: Option<String>,
    pub captured_at: String,
    pub tables: Vec<SchemaTable>,
    pub relationships: Vec<SchemaRelationship>,
}

/// Object and relationship identities in the graph are scoped to this profile.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SchemaGraphCapture {
    pub connection_id: String,
    #[serde(flatten)]
    pub graph: SchemaGraph,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SchemaTable {
    pub object: ObjectRef,
    pub columns: Vec<SchemaColumn>,
    pub keys: Vec<SchemaKey>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SchemaColumn {
    pub name: String,
    pub data_type: String,
    pub nullable: bool,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SchemaKey {
    pub name: String,
    pub kind: SchemaKeyKind,
    pub columns: Vec<String>,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SchemaKeyKind {
    PrimaryKey,
    Unique,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SchemaRelationship {
    pub name: String,
    pub source: ObjectRef,
    pub target: ObjectRef,
    /// Column pairs are in the order declared by the source constraint.
    pub columns: Vec<SchemaColumnPair>,
    pub origin: RelationshipOrigin,
    pub enforcement: RelationshipEnforcement,
    pub validated: Option<bool>,
    /// Maximum and minimum referenced rows per source row.
    pub cardinality: RelationshipCardinality,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SchemaColumnPair {
    pub source: String,
    pub target: String,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelationshipOrigin {
    Declared,
    Inferred,
    UserDefined,
    Unknown,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelationshipEnforcement {
    /// The database's constraint definition is configured to enforce this relationship.
    Configured,
    NotEnforced,
    Unknown,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelationshipCardinality {
    ExactlyOne,
    ZeroOrOne,
    Unknown,
}
