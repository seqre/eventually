//! Components shared by pages. Each has its own stylesheet in `style/components/`.

mod category_select;
pub(crate) mod check_in;
pub(crate) mod closed_line;
mod deadline_field;
mod description;
mod drag;
mod effort_field;
mod gantt;
mod history;
mod icon;
mod install_offer;
mod layout;
mod messages;
mod ordering;
mod pacing;
mod page_head;
mod person;
mod profile;
pub(crate) mod push_offer;
mod quick_add;
mod repeats_field;
mod shell;
mod task_list;
mod task_table;
mod why;

pub(crate) use category_select::CategorySelect;
pub(crate) use closed_line::ClosedLine;
pub(crate) use deadline_field::DeadlineField;
pub(crate) use description::{
    DescriptionField, DescriptionMark, DescriptionSection, tidy as tidy_description,
};
pub(crate) use effort_field::EffortField;
pub(crate) use gantt::Gantt;
pub(crate) use history::{History, Place as HistoryPlace};
pub(crate) use icon::{Icon, IconName};
pub(crate) use install_offer::{InstallNudge, InstallSection};
pub(crate) use layout::{Layout, LayoutSwitch, opens, use_layout};
pub(crate) use messages::{ErrorLine, ServerError};
pub(crate) use pacing::{
    Attention, DueText, Mark, PaceMark, PaceMarks, PaceReason, PacingSection, pace_figures,
};
pub(crate) use page_head::PageHead;
pub(crate) use person::PersonMark;
pub(crate) use profile::Profile;
pub(crate) use push_offer::PushOffer;
pub(crate) use quick_add::QuickAdd;
pub(crate) use repeats_field::{RepeatMark, RepeatsField};
pub(crate) use shell::Shell;
pub(crate) use task_list::{ListView, Ranking, TaskList};
pub(crate) use task_table::TaskTable;
pub(crate) use why::{WhyLine, WhyMath};
