pub mod command_palette;
pub mod delete_download;
pub mod download_inspector;
pub mod downloads_filter;
pub mod new_download;
pub mod notification_detail;
pub mod settings;

pub use command_palette::{CommandPaletteModal, CommandPaletteState};
pub use download_inspector::{DownloadInspectorModal, DownloadInspectorModalState};
pub use downloads_filter::DownloadsFilterModal;
pub use new_download::{NewDownloadModal, NewDownloadModalState};
pub use settings::{SettingsModal, SettingsModalState, SettingsTab};
