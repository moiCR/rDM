use gpui::{App, Context, Entity, Global};
use rdm_core::task::TaskStatus;

use crate::state::TaskSnapshot;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DownloadStatusFilter {
    #[default]
    All,
    Active,
    Paused,
    Completed,
    Failed,
}

impl DownloadStatusFilter {
    pub const ALL: [Self; 5] = [
        Self::All,
        Self::Active,
        Self::Paused,
        Self::Completed,
        Self::Failed,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Active => "active",
            Self::Paused => "paused",
            Self::Completed => "completed",
            Self::Failed => "failed",
        }
    }

    pub fn from_key(key: &str) -> Self {
        match key {
            "active" => Self::Active,
            "paused" => Self::Paused,
            "completed" => Self::Completed,
            "failed" => Self::Failed,
            _ => Self::All,
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Self::All => "filter.status_all",
            Self::Active => "filter.status_active",
            Self::Paused => "filter.status_paused",
            Self::Completed => "filter.status_completed",
            Self::Failed => "filter.status_failed",
        }
    }

    pub fn matches(self, status: &TaskStatus) -> bool {
        match self {
            Self::All => true,
            Self::Active => matches!(
                status,
                TaskStatus::Downloading
                    | TaskStatus::Connecting
                    | TaskStatus::Pending
                    | TaskStatus::Processing { .. }
                    | TaskStatus::ConversionQueued
            ),
            Self::Paused => matches!(status, TaskStatus::Paused),
            Self::Completed => matches!(status, TaskStatus::Completed),
            Self::Failed => matches!(
                status,
                TaskStatus::Failed(_) | TaskStatus::ConversionFailed(_) | TaskStatus::Cancelled
            ),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DownloadSortOrder {
    #[default]
    NewestFirst,
    OldestFirst,
    NameAsc,
    LargestFirst,
    ProgressDesc,
}

impl DownloadSortOrder {
    pub const ALL: [Self; 5] = [
        Self::NewestFirst,
        Self::OldestFirst,
        Self::NameAsc,
        Self::LargestFirst,
        Self::ProgressDesc,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::NewestFirst => "newest",
            Self::OldestFirst => "oldest",
            Self::NameAsc => "name_asc",
            Self::LargestFirst => "largest",
            Self::ProgressDesc => "progress",
        }
    }

    pub fn from_key(key: &str) -> Self {
        match key {
            "oldest" => Self::OldestFirst,
            "name_asc" => Self::NameAsc,
            "largest" => Self::LargestFirst,
            "progress" => Self::ProgressDesc,
            _ => Self::NewestFirst,
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Self::NewestFirst => "filter.sort_newest",
            Self::OldestFirst => "filter.sort_oldest",
            Self::NameAsc => "filter.sort_name",
            Self::LargestFirst => "filter.sort_largest",
            Self::ProgressDesc => "filter.sort_progress",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DownloadsFilterState {
    pub status: DownloadStatusFilter,
    pub category: Option<String>,
    pub sort: DownloadSortOrder,
}

impl DownloadsFilterState {
    pub fn is_active(&self) -> bool {
        self.status != DownloadStatusFilter::All
            || self.category.is_some()
            || self.sort != DownloadSortOrder::NewestFirst
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn apply(&self, tasks: &[TaskSnapshot]) -> Vec<TaskSnapshot> {
        let mut filtered: Vec<TaskSnapshot> = tasks
            .iter()
            .filter(|task| {
                if !self.status.matches(&task.status) {
                    return false;
                }
                match self.category.as_deref() {
                    None => true,
                    Some("") => task.category_id.is_none(),
                    Some(cat_id) => task.category_id.as_deref() == Some(cat_id),
                }
            })
            .cloned()
            .collect();

        match self.sort {
            DownloadSortOrder::NewestFirst => {
                filtered.sort_by(|a, b| {
                    b.sort_timestamp_ms()
                        .cmp(&a.sort_timestamp_ms())
                        .then_with(|| b.id.cmp(&a.id))
                });
            }
            DownloadSortOrder::OldestFirst => {
                filtered.sort_by(|a, b| {
                    a.sort_timestamp_ms()
                        .cmp(&b.sort_timestamp_ms())
                        .then_with(|| a.id.cmp(&b.id))
                });
            }
            DownloadSortOrder::NameAsc => {
                filtered.sort_by(|a, b| {
                    a.file_name
                        .to_ascii_lowercase()
                        .cmp(&b.file_name.to_ascii_lowercase())
                        .then_with(|| b.id.cmp(&a.id))
                });
            }
            DownloadSortOrder::LargestFirst => {
                filtered.sort_by(|a, b| {
                    let sa = a.total_size.max(a.downloaded_bytes);
                    let sb = b.total_size.max(b.downloaded_bytes);
                    sb.cmp(&sa).then_with(|| b.id.cmp(&a.id))
                });
            }
            DownloadSortOrder::ProgressDesc => {
                filtered.sort_by(|a, b| {
                    b.progress
                        .total_cmp(&a.progress)
                        .then_with(|| b.sort_timestamp_ms().cmp(&a.sort_timestamp_ms()))
                });
            }
        }

        filtered
    }
}

pub struct DownloadsFilterGlobal(pub Entity<DownloadsFilterState>);

impl Global for DownloadsFilterGlobal {}

pub fn downloads_filter(cx: &App) -> Option<Entity<DownloadsFilterState>> {
    cx.try_global::<DownloadsFilterGlobal>()
        .map(|global| global.0.clone())
}

pub fn reset_downloads_filter(cx: &mut App) {
    if let Some(filter) = downloads_filter(cx) {
        filter.update(cx, |state, cx| {
            state.reset();
            cx.notify();
        });
    }
}

pub trait FilterContext {
    fn downloads_filter(&self) -> Option<Entity<DownloadsFilterState>>;
}

impl<T> FilterContext for Context<'_, T> {
    fn downloads_filter(&self) -> Option<Entity<DownloadsFilterState>> {
        downloads_filter(self)
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use uuid::Uuid;

    use super::*;

    fn sample(
        name: &str,
        created_at: u64,
        size: u64,
        progress: f64,
        status: TaskStatus,
        category_id: Option<&str>,
    ) -> TaskSnapshot {
        TaskSnapshot {
            id: Uuid::new_v4(),
            file_name: name.to_string(),
            url: format!("https://example.com/{name}"),
            output_path: PathBuf::from(name),
            total_size: size,
            downloaded_bytes: (size as f64 * progress) as u64,
            speed_bytes_per_sec: 0,
            status,
            progress,
            connections: 4,
            max_speed_bytes_per_sec: 0,
            checksum: None,
            referer: None,
            created_at,
            completed_at: None,
            category_id: category_id.map(str::to_owned),
            segments: Vec::new(),
        }
    }

    #[test]
    fn filters_by_status_category_and_sorts_correctly() {
        let tasks = vec![
            sample("b.mp4", 100, 500, 0.2, TaskStatus::Paused, Some("video")),
            sample(
                "a.zip",
                300,
                1000,
                1.0,
                TaskStatus::Completed,
                Some("archives"),
            ),
            sample("c.bin", 200, 200, 0.5, TaskStatus::Downloading, None),
        ];

        let default_filter = DownloadsFilterState::default();
        assert!(!default_filter.is_active());
        let newest: Vec<String> = default_filter
            .apply(&tasks)
            .into_iter()
            .map(|t| t.file_name)
            .collect();
        assert_eq!(newest, vec!["a.zip", "c.bin", "b.mp4"]);

        let uncategorized = DownloadsFilterState {
            category: Some(String::new()),
            ..Default::default()
        };
        assert!(uncategorized.is_active());
        assert_eq!(uncategorized.apply(&tasks).len(), 1);
        assert_eq!(uncategorized.apply(&tasks)[0].file_name, "c.bin");

        let by_status = DownloadsFilterState {
            status: DownloadStatusFilter::Paused,
            ..Default::default()
        };
        assert_eq!(by_status.apply(&tasks)[0].file_name, "b.mp4");

        let by_name = DownloadsFilterState {
            sort: DownloadSortOrder::NameAsc,
            ..Default::default()
        };
        let names: Vec<String> = by_name
            .apply(&tasks)
            .into_iter()
            .map(|t| t.file_name)
            .collect();
        assert_eq!(names, vec!["a.zip", "b.mp4", "c.bin"]);

        let by_size = DownloadsFilterState {
            sort: DownloadSortOrder::LargestFirst,
            ..Default::default()
        };
        assert_eq!(by_size.apply(&tasks)[0].file_name, "a.zip");
    }
}
