//! One module per page.

mod categories;
mod category;
mod category_edit;
mod login;
mod not_found;
mod settings;
mod task;

pub(crate) use categories::CategoriesPage;
pub(crate) use category::{CategoryPage, InboxPage};
pub(crate) use category_edit::EditCategoryPage;
pub(crate) use login::LoginPage;
pub(crate) use not_found::NotFoundPage;
pub(crate) use settings::SettingsPage;
pub(crate) use task::{NewTaskPage, TaskPage};
