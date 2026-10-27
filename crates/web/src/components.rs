//! Components shared by pages. Each has its own stylesheet in `style/components/`.

mod category_select;
mod icon;
mod messages;
mod page_head;
mod quick_add;
mod shell;
mod task_list;

pub(crate) use category_select::CategorySelect;
pub(crate) use icon::{Icon, IconName};
pub(crate) use messages::{ErrorLine, ServerError};
pub(crate) use page_head::PageHead;
pub(crate) use quick_add::QuickAdd;
pub(crate) use shell::Shell;
pub(crate) use task_list::TaskList;
