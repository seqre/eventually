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
mod statistics_chart;
mod statistics_sections;
mod task_list;
mod task_table;
mod timer;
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
pub(crate) use statistics_sections::{Against, StatisticsOutline, StatisticsSections};
pub(crate) use task_list::{ListView, Ranking, TaskList};
pub(crate) use task_table::TaskTable;
pub(crate) use timer::{TimerActions, TimerMark, TimerPanel, TimerStop};
pub(crate) use why::{WhyLine, WhyMath};

/// An `id` no other element on the page has, starting with `prefix`, for tying a field to the
/// lines that describe it when the component can be on a page more than once.
pub(crate) fn unique_id(prefix: &str) -> String {
    use std::sync::atomic::{AtomicU32, Ordering};
    static NEXT: AtomicU32 = AtomicU32::new(0);
    format!("{prefix}-{}", NEXT.fetch_add(1, Ordering::Relaxed))
}
