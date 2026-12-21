use serde::{Deserialize, Serialize};

use crate::model::{NodeKind, ShareTargetKind};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskPriority {
    #[default]
    None,
    Low,
    Medium,
    High,
}

impl TaskPriority {
    pub fn as_i64(self) -> i64 {
        match self {
            Self::None => 0,
            Self::Low => 1,
            Self::Medium => 2,
            Self::High => 3,
        }
    }

    pub fn from_i64(v: i64) -> Self {
        match v {
            1 => Self::Low,
            2 => Self::Medium,
            3 => Self::High,
            _ => Self::None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }

    pub fn from_str_opt(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "none" | "0" => Some(Self::None),
            "low" | "1" => Some(Self::Low),
            "medium" | "2" => Some(Self::Medium),
            "high" | "3" => Some(Self::High),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskSharePerm {
    Read,
    Write,
}

impl TaskSharePerm {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Write => "write",
        }
    }

    pub fn from_str_opt(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "read" => Some(Self::Read),
            "write" => Some(Self::Write),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskList {
    pub id: String,
    pub owner_id: String,
    pub name: String,
    pub color: String,
    pub sort_order: i32,
    pub created_at: i64,
    pub updated_at: i64,
    /// Effective permission of the requesting user: "owner" | "write" | "read"
    pub access: String,
    pub open_count: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskListShare {
    pub id: String,
    pub list_id: String,
    pub target_kind: ShareTargetKind,
    pub target_id: String,
    pub target_name: String,
    pub perm: TaskSharePerm,
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskAssigneeOption {
    pub user_id: String,
    pub username: String,
    pub display_name: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskListSharesResponse {
    pub shares: Vec<TaskListShare>,
    pub assignees: Vec<TaskAssigneeOption>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskSmartCounts {
    pub today: u64,
    pub upcoming: u64,
    pub overdue: u64,
    pub assigned: u64,
    pub all: u64,
    pub completed: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskListsOverview {
    pub lists: Vec<TaskList>,
    pub counts: TaskSmartCounts,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskAttachment {
    pub node_id: String,
    /// False if the viewer lacks read access to the Drive node or it was deleted.
    pub accessible: bool,
    pub name: Option<String>,
    pub path: Option<String>,
    pub kind: Option<NodeKind>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskItem {
    pub id: String,
    pub list_id: String,
    pub title: String,
    pub description: String,
    pub priority: TaskPriority,
    /// ISO date "YYYY-MM-DD"
    pub due_date: Option<String>,
    pub completed: bool,
    pub completed_at: Option<i64>,
    pub assignee_id: Option<String>,
    pub assignee_name: Option<String>,
    pub tags: Vec<String>,
    pub attachments: Vec<TaskAttachment>,
    pub created_by: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn priority_roundtrips() {
        for p in [TaskPriority::None, TaskPriority::Low, TaskPriority::Medium, TaskPriority::High] {
            assert_eq!(TaskPriority::from_i64(p.as_i64()), p);
            assert_eq!(TaskPriority::from_str_opt(p.as_str()), Some(p));
        }
    }
}
