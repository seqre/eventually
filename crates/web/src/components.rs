//! Components shared by pages. Each has its own stylesheet in `style/components/`.

mod category_select;
pub(crate) mod check_in;
mod deadline_field;
mod drag;
mod effort_field;
mod gantt;
mod icon;
mod layout;
mod messages;
mod ordering;
mod pacing;
mod page_head;
mod person;
mod profile;
mod quick_add;
mod shell;
mod task_list;
mod task_table;
mod why;

pub(crate) use category_select::CategorySelect;
pub(crate) use deadline_field::DeadlineField;
pub(crate) use effort_field::EffortField;
pub(crate) use gantt::Gantt;
pub(crate) use icon::{Icon, IconName};
pub(crate) use layout::{Layout, LayoutSwitch, opens, use_layout};
pub(crate) use messages::{ErrorLine, ServerError};
pub(crate) use pacing::{Attention, DueText, PaceMarks, PaceReason, PacingSection};
pub(crate) use page_head::PageHead;
pub(crate) use person::PersonMark;
pub(crate) use profile::Profile;
pub(crate) use quick_add::QuickAdd;
pub(crate) use shell::Shell;
pub(crate) use task_list::{ListView, Ranking, TaskList};
pub(crate) use task_table::TaskTable;
pub(crate) use why::{WhyLine, WhyMath};
