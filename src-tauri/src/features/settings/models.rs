use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SettingScope {
    Application,
    Workspace,
}

impl SettingScope {
    pub fn as_str(self) -> &'static str {
        match self {
            SettingScope::Application => "application",
            SettingScope::Workspace => "workspace",
        }
    }
}

pub const ACTIVE_WORKSPACE_KEY: &str = "active_workspace_id";
