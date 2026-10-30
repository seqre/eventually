//! One module per page.

mod add;
mod admin;
mod categories;
mod category;
mod category_edit;
mod category_notifications;
mod grabs;
mod join;
mod lists;
mod login;
mod not_found;
mod notifications;
mod settings;
mod settings_devices;
mod settings_notifications;
mod settings_pacing;
mod settings_ranking;
mod sharing;
mod task;
mod task_family;

pub(crate) use add::AddPage;
pub(crate) use admin::{AccountsPage, InvitationsPage, RankingPage};
pub(crate) use categories::CategoriesPage;
pub(crate) use category::{CategoryPage, InboxPage};
pub(crate) use category_edit::EditCategoryPage;
pub(crate) use grabs::UpForGrabsPage;
pub(crate) use join::{JoinPage, ResetPasswordPage};
pub(crate) use lists::{NextUpPage, QuickWinsPage, WheneverPage};
pub(crate) use login::LoginPage;
pub(crate) use not_found::NotFoundPage;
pub(crate) use notifications::NotificationsPage;
pub(crate) use settings::SettingsPage;
pub(crate) use sharing::SharingPage;
pub(crate) use task::{NewTaskPage, TaskPage};
