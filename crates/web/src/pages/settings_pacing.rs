//! The settings for pacing (F5) and the personal safety margin (M2, M6): the margin's table and
//! its switch for soft deadlines, and when Next up says a task needs attention. The margin's
//! per-category switches are on each category's edit page. Styles:
//! `style/components/free-time.css`.

use eventually_api::{Margin, MarginRange, PacingLimits, UpdateProfile};
use leptos::prelude::*;

use crate::api::{self, ApiError};
use crate::autosave::{Autosave, AutosaveForm};
use crate::components::{ErrorLine, Icon, IconName};
use crate::effort;
use crate::i18n::{t, t_string, use_i18n};
use crate::state::use_app;
use crate::words;

/// One row of the margin table as typed: its key in the list, the hours it starts at and its
/// percentage.
#[derive(Debug, Clone, Copy)]
struct RangeRow {
    key: u64,
    from: RwSignal<String>,
    percent: RwSignal<String>,
}

/// What's wrong with the table as typed.
#[derive(Debug, Clone, PartialEq)]
enum TableProblem {
    /// A box doesn't hold hours from 0 or a percentage from 0 to 100.
    Unreadable,
    /// Two rows start at the same effort, given in hours.
    Duplicate(f64),
}

/// Hours typed in a box, with a comma or a point, from 0.
pub(crate) fn parse_from(text: &str) -> Option<f64> {
    let hours: f64 = text.trim().replace(',', ".").parse().ok()?;
    (hours.is_finite() && hours >= 0.0).then_some(hours)
}

/// A percentage typed in a box, from 0 to 100.
fn parse_percent(text: &str) -> Option<u32> {
    text.trim()
        .trim_end_matches('%')
        .trim()
        .parse()
        .ok()
        .filter(|percent| *percent <= 100)
}

/// The margin table as typed, or what's wrong with it.
fn table(rows: &[(String, String)]) -> Result<Vec<MarginRange>, TableProblem> {
    let mut ranges = Vec::with_capacity(rows.len());
    for (from, percent) in rows {
        let (Some(from), Some(percent)) = (parse_from(from), parse_percent(percent)) else {
            return Err(TableProblem::Unreadable);
        };
        if let Some(same) = ranges
            .iter()
            .find(|range: &&MarginRange| effort::minutes(range.from) == effort::minutes(from))
        {
            return Err(TableProblem::Duplicate(same.from));
        }
        ranges.push(MarginRange { from, percent });
    }
    ranges.sort_by(|a, b| a.from.total_cmp(&b.from));
    Ok(ranges)
}

/// Hours as a box shows them: "20", "2.5".
pub(crate) fn box_text(hours: f64) -> String {
    let text = format!("{hours:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// The safety margin: a table of ranges of remaining effort and the share of it kept free before
/// the deadline, and whether soft deadlines get it too (M2, M3, M6).
#[component]
fn SafetyMarginSection() -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let loaded = LocalResource::new(api::margin);
    let free_time = LocalResource::new(api::free_time);
    let rows = RwSignal::new(Vec::<RangeRow>::new());
    let next_key = StoredValue::new(0_u64);
    let soft = RwSignal::new(false);
    let recurring = RwSignal::new(false);
    // the categories it is switched for, which are edited on their own pages and sent back as
    // they are
    let categories = StoredValue::new(Vec::new());
    let error = RwSignal::new(None::<ApiError>);
    let saved = RwSignal::new(false);
    let tried = RwSignal::new(false);

    let row = move |from: String, percent: String| {
        next_key.update_value(|key| *key += 1);
        RangeRow {
            key: next_key.get_value(),
            from: RwSignal::new(from),
            percent: RwSignal::new(percent),
        }
    };
    let fill = move |margin: Margin| {
        rows.set(
            margin
                .ranges
                .iter()
                .map(|range| row(box_text(range.from), range.percent.to_string()))
                .collect(),
        );
        soft.set(margin.soft_deadlines);
        recurring.set(margin.recurring);
        categories.set_value(margin.categories);
    };
    Effect::new(move || {
        if let Some(Ok(margin)) = loaded.get() {
            fill(margin);
        }
    });

    let typed = move || {
        rows.with(|rows| {
            rows.iter()
                .map(|row| (row.from.get(), row.percent.get()))
                .collect::<Vec<_>>()
        })
    };
    let add = move |_| {
        let next = rows.with(|rows| {
            rows.iter()
                .filter_map(|row| parse_from(&row.from.get_untracked()))
                .fold(None, |highest: Option<f64>, from| {
                    Some(highest.map_or(from, |h| h.max(from)))
                })
        });
        let from = next.map_or(0.0, |highest| highest + 20.0);
        rows.update(|rows| rows.push(row(box_text(from), "10".to_owned())));
        saved.set(false);
    };
    let autosave = Autosave::new(
        move || {
            let ranges = table(&typed()).ok()?;
            Some(Margin {
                ranges,
                soft_deadlines: soft.get_untracked(),
                recurring: recurring.get_untracked(),
                categories: categories.get_value(),
            })
        },
        move |margin: Margin| async move {
            match api::set_margin(&margin).await {
                Ok(stored) => {
                    error.set(None);
                    saved.set(true);
                    tried.set(false);
                    // the boxes stay as typed, and keep the focus, unless the server sorted them
                    if stored.ranges == margin.ranges {
                        categories.set_value(stored.categories);
                    } else {
                        fill(stored);
                    }
                    // effective deadlines move with it
                    app.tasks_changed();
                    true
                }
                Err(failure) => {
                    error.set(Some(failure));
                    false
                }
            }
        },
    );

    let unset = move || {
        free_time
            .get()
            .and_then(Result::ok)
            .is_some_and(|free_time| free_time.week.is_none())
    };

    view! {
        <section class="form-section" id="margin" aria-labelledby="margin-heading">
            <h2 class="form-section-heading" id="margin-heading">{t!(i18n, settings.margin_heading)}</h2>
            <p>{t!(i18n, settings.margin_intro)}</p>
            // a problem shows once a box has been left, not while the first figure is being typed
            <AutosaveForm autosave on:change=move |_| tried.set(true)>
                <div>
                    <MarginTable rows saved tried />
                    <p class="form-actions">
                        <button type="button" class="action" on:click=add>
                            <Icon name=IconName::Plus />
                            {t!(i18n, settings.margin_add)}
                        </button>
                    </p>
                    <Show when=unset>
                        <p class="free-time-unset">{t!(i18n, settings.margin_no_free_time, <b> = <b />)}</p>
                    </Show>
                    <p class="form-hint">{t!(i18n, settings.margin_counted)}</p>
                </div>
                <label class="form-choice">
                    <input
                        type="checkbox"
                        prop:checked=soft
                        on:change=move |event| {
                            soft.set(event_target_checked(&event));
                            saved.set(false);
                        }
                    />
                    {t!(i18n, settings.margin_soft)}
                </label>
                <label class="form-choice">
                    <input
                        type="checkbox"
                        prop:checked=recurring
                        on:change=move |event| {
                            recurring.set(event_target_checked(&event));
                            saved.set(false);
                        }
                    />
                    {t!(i18n, settings.margin_recurring)}
                </label>
                <p class="form-hint">{t!(i18n, settings.margin_categories)}</p>
                <ErrorLine error />
                <p class="form-message" role="status">
                    {move || saved.get().then(|| t!(i18n, settings.margin_saved, <b> = <b />))}
                </p>
            </AutosaveForm>
        </section>
    }
}

/// The margin's table as typed: below its first range there is no margin, then a row for each
/// range, and what's wrong with them, if anything.
#[component]
fn MarginTable(
    rows: RwSignal<Vec<RangeRow>>,
    saved: RwSignal<bool>,
    /// Whether saving was tried, after which a lone row's problem shows too.
    tried: RwSignal<bool>,
) -> impl IntoView {
    let i18n = use_i18n();
    let typed = move || {
        rows.with(|rows| {
            rows.iter()
                .map(|row| (row.from.get(), row.percent.get()))
                .collect::<Vec<_>>()
        })
    };
    let problem = Memo::new(move |_| table(&typed()).err());
    let lowest = move || {
        rows.with(|rows| {
            rows.iter()
                .filter_map(|row| parse_from(&row.from.get()))
                .min_by(f64::total_cmp)
        })
    };
    let below = move || {
        lowest().filter(|&lowest| lowest > 0.0).map(|lowest| {
            let hours = words::rounded(i18n, lowest);
            view! { <li class="margin-below">{t!(i18n, settings.margin_below, hours)}</li> }
        })
    };
    let range_rows = move || {
        rows.get()
            .into_iter()
            .map(|range| view! { <RangeItem range rows saved /> })
            .collect_view()
    };
    let problem_line = move || {
        let problem = problem
            .get()
            .filter(|_| tried.get() || rows.with(|rows| rows.len() > 1))?;
        Some(match problem {
            TableProblem::Unreadable => view! {
                <p class="free-time-problem" id=MARGIN_PROBLEM role="alert">{t!(i18n, settings.margin_unreadable, <b> = <b />)}</p>
            }
            .into_any(),
            TableProblem::Duplicate(from) => {
                let hours = words::rounded(i18n, from);
                view! {
                    <p class="free-time-problem" id=MARGIN_PROBLEM role="alert">
                        {t!(i18n, settings.margin_duplicate, <b> = <b />, hours)}
                    </p>
                }
                .into_any()
            }
        })
    };
    view! {
        <Show
            when=move || rows.with(|rows| !rows.is_empty())
            fallback=move || view! { <p class="free-time-unset">{t!(i18n, settings.margin_none)}</p> }
        >
            <ul class="margin-ranges">{below}{range_rows}</ul>
        </Show>
        {problem_line}
    }
}

/// The lines that say why a box of the margin's table or of the limits can't be read.
const MARGIN_PROBLEM: &str = "margin-problem";
const LIMITS_PROBLEM: &str = "limits-problem";

/// A range of the margin's table: from how many hours left, what percentage, and Remove.
#[component]
fn RangeItem(
    range: RangeRow,
    rows: RwSignal<Vec<RangeRow>>,
    saved: RwSignal<bool>,
) -> impl IntoView {
    let i18n = use_i18n();
    let key = range.key;
    let remove = move |_| {
        rows.update(|rows| rows.retain(|row| row.key != key));
        saved.set(false);
    };
    let none = move || parse_percent(&range.percent.get()) == Some(0);
    view! {
        <li class="margin-range">
            <span class="margin-word">{t!(i18n, settings.margin_from)}</span>
            <NumberBox
                text=range.from
                label=Signal::derive(move || t_string!(i18n, settings.margin_from_label).to_owned())
                suffix=Signal::derive(move || t_string!(i18n, settings.hours_suffix).to_owned())
                problem=Signal::derive(move || parse_from(&range.from.get()).is_none())
                problem_id=MARGIN_PROBLEM
                saved
            />
            <NumberBox
                text=range.percent
                label=Signal::derive(move || t_string!(i18n, settings.margin_percent_label).to_owned())
                suffix=Signal::derive(|| "%".to_owned())
                problem=Signal::derive(move || parse_percent(&range.percent.get()).is_none())
                problem_id=MARGIN_PROBLEM
                saved
            />
            <span class="margin-word">
                {move || if none() {
                    t!(i18n, settings.margin_no_margin).into_any()
                } else {
                    t!(i18n, settings.margin_of_left).into_any()
                }}
            </span>
            <button type="button" class="action is-quiet" on:click=remove>
                {t!(i18n, settings.margin_remove)}
            </button>
        </li>
    }
}

/// A box for a number, with its unit after it, dashed while it can't be read.
#[component]
pub(crate) fn NumberBox(
    text: RwSignal<String>,
    label: Signal<String>,
    suffix: Signal<String>,
    problem: Signal<bool>,
    saved: RwSignal<bool>,
    /// The line that says what's wrong while it can't be read.
    #[prop(optional)]
    problem_id: Option<&'static str>,
) -> impl IntoView {
    view! {
        <label class="form-hours" class:is-problem=problem>
            <input
                type="text"
                inputmode="decimal"
                aria-label=label
                aria-invalid=move || problem.get().to_string()
                aria-describedby=problem_id
                prop:value=text
                on:input=move |event| {
                    text.set(event_target_value(&event));
                    saved.set(false);
                }
            />
            <span aria-hidden="true">{suffix}</span>
        </label>
    }
}

/// The settings for the safety margin and for pacing nudges, one after the other.
#[component]
pub(crate) fn PacingSettings() -> impl IntoView {
    view! {
        <SafetyMarginSection />
        <PacingNudgesSection />
    }
}

/// The user's limits for pacing nudges and the smallest part of a task in minutes, as typed.
fn limits(
    tight: &str,
    effort: &str,
    days: &str,
    recurring: &str,
    part: &str,
) -> Option<PacingLimits> {
    let tight = parse_percent(tight).filter(|&tight| tight >= 1)?;
    let stalled_effort = parse_from(effort)?;
    let stalled_days: u32 = days.trim().parse().ok().filter(|&days| days >= 1)?;
    let recurring_effort = parse_from(recurring)?;
    let min_part = parse_from(part)? / 60.0;
    Some(PacingLimits {
        tight_percent: tight,
        stalled_effort,
        stalled_days,
        recurring_effort,
        min_part,
    })
}

/// When Next up says a task needs attention: from what share of the free time it's tight, how
/// big a task has to be and how long it has to go with nothing logged to count as stalled (F5),
/// how small a recurring task is left unpaced (F6), and the smallest part a task is split into
/// (F9).
#[component]
fn PacingNudgesSection() -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let current = app
        .user
        .with_untracked(|user| user.as_ref().map(|user| user.pacing_limits));
    let tight =
        RwSignal::new(current.map_or_else(String::new, |limits| limits.tight_percent.to_string()));
    let effort_text =
        RwSignal::new(current.map_or_else(String::new, |limits| box_text(limits.stalled_effort)));
    let days =
        RwSignal::new(current.map_or_else(String::new, |limits| limits.stalled_days.to_string()));
    let error = RwSignal::new(None::<ApiError>);
    let saved = RwSignal::new(false);
    let recurring =
        RwSignal::new(current.map_or_else(String::new, |limits| box_text(limits.recurring_effort)));
    let part =
        RwSignal::new(current.map_or_else(String::new, |limits| box_text(limits.min_part * 60.0)));
    let typed = move || {
        limits(
            &tight.get(),
            &effort_text.get(),
            &days.get(),
            &recurring.get(),
            &part.get(),
        )
    };

    let autosave = Autosave::new(
        move || {
            Some(UpdateProfile {
                pacing_limits: Some(typed()?),
                ..UpdateProfile::default()
            })
        },
        move |update: UpdateProfile| async move {
            match api::update_me(&update).await {
                Ok(user) => {
                    error.set(None);
                    saved.set(true);
                    app.user.set(Some(user));
                    app.tasks_changed();
                    true
                }
                Err(failure) => {
                    error.set(Some(failure));
                    false
                }
            }
        },
    );
    let percent_problem =
        Signal::derive(move || parse_percent(&tight.get()).is_none_or(|tight| tight == 0));
    let effort_problem = Signal::derive(move || parse_from(&effort_text.get()).is_none());
    let recurring_problem = Signal::derive(move || parse_from(&recurring.get()).is_none());
    let part_problem = Signal::derive(move || parse_from(&part.get()).is_none());
    let days_problem = Signal::derive(move || {
        days.get()
            .trim()
            .parse::<u32>()
            .ok()
            .is_none_or(|days| days == 0)
    });
    let suffix = |text: &'static str| Signal::derive(move || text.to_owned());

    view! {
        <section class="form-section" id="pacing" aria-labelledby="pacing-heading">
            <h2 class="form-section-heading" id="pacing-heading">{t!(i18n, settings.pacing_heading)}</h2>
            <p>{t!(i18n, settings.pacing_intro)}</p>
            <AutosaveForm autosave>
                <div class="settings-limits">
                    <div class="settings-limit">
                        <span>{t!(i18n, settings.limit_tight_before, <b> = <b />)}</span>
                        <NumberBox
                            text=tight
                            label=Signal::derive(move || t_string!(i18n, settings.limit_tight_label).to_owned())
                            suffix=suffix("%")
                            problem=percent_problem
                            problem_id=LIMITS_PROBLEM
                            saved
                        />
                        <span>{t!(i18n, settings.limit_tight_after)}</span>
                    </div>
                    <div class="settings-limit">
                        <span>{t!(i18n, settings.limit_big_before, <b> = <b />)}</span>
                        <NumberBox
                            text=effort_text
                            label=Signal::derive(move || t_string!(i18n, settings.limit_big_label).to_owned())
                            suffix=Signal::derive(move || t_string!(i18n, settings.hours_suffix).to_owned())
                            problem=effort_problem
                            problem_id=LIMITS_PROBLEM
                            saved
                        />
                        <span>{t!(i18n, settings.limit_big_after)}</span>
                    </div>
                    <div class="settings-limit">
                        <span>{t!(i18n, settings.limit_idle_before)}</span>
                        <NumberBox
                            text=days
                            label=Signal::derive(move || t_string!(i18n, settings.limit_idle_label).to_owned())
                            suffix=Signal::derive(move || t_string!(i18n, settings.limit_idle_after).to_owned())
                            problem=days_problem
                            problem_id=LIMITS_PROBLEM
                            saved
                        />
                    </div>
                    <div class="settings-limit">
                        <span>{t!(i18n, settings.limit_recurring_before, <b> = <b />)}</span>
                        <NumberBox
                            text=recurring
                            label=Signal::derive(move || t_string!(i18n, settings.limit_recurring_label).to_owned())
                            suffix=Signal::derive(move || t_string!(i18n, settings.hours_suffix).to_owned())
                            problem=recurring_problem
                            problem_id=LIMITS_PROBLEM
                            saved
                        />
                    </div>
                </div>
                <p class="form-hint">{t!(i18n, settings.limit_recurring_hint)}</p>
                <div class="settings-limit">
                    <span>{t!(i18n, settings.limit_part_before, <b> = <b />)}</span>
                    <NumberBox
                        text=part
                        label=Signal::derive(move || t_string!(i18n, settings.limit_part_label).to_owned())
                        suffix=Signal::derive(move || t_string!(i18n, settings.limit_part_after).to_owned())
                        problem=part_problem
                        problem_id=LIMITS_PROBLEM
                        saved
                    />
                </div>
                <p class="form-hint">{t!(i18n, settings.limit_part_hint)}</p>
                <Show when=move || typed().is_none()>
                    <p class="free-time-problem" id=LIMITS_PROBLEM role="alert">{t!(i18n, settings.limits_unreadable, <b> = <b />)}</p>
                </Show>
                <ErrorLine error />
                <p class="form-message" role="status">
                    {move || saved.get().then(|| t!(i18n, settings.limits_saved, <b> = <b />))}
                </p>
            </AutosaveForm>
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(rows: &[(&str, &str)]) -> Vec<(String, String)> {
        rows.iter()
            .map(|(from, percent)| ((*from).to_owned(), (*percent).to_owned()))
            .collect()
    }

    #[test]
    fn the_table_is_read_and_sorted() {
        assert_eq!(
            table(&rows(&[("40", "20"), ("10,5", "10%")])),
            Ok(vec![
                MarginRange {
                    from: 10.5,
                    percent: 10
                },
                MarginRange {
                    from: 40.0,
                    percent: 20
                },
            ])
        );
        assert_eq!(table(&rows(&[("x", "20")])), Err(TableProblem::Unreadable));
        assert_eq!(table(&rows(&[("1", "101")])), Err(TableProblem::Unreadable));
        assert_eq!(
            table(&rows(&[("20", "20"), ("20", "30")])),
            Err(TableProblem::Duplicate(20.0))
        );
    }

    #[test]
    fn limits_are_read() {
        assert_eq!(
            limits("80", "8", "7", "4", "30"),
            Some(PacingLimits {
                tight_percent: 80,
                stalled_effort: 8.0,
                stalled_days: 7,
                recurring_effort: 4.0,
                min_part: 0.5,
            })
        );
        assert_eq!(limits("0", "8", "7", "4", "30"), None);
        assert_eq!(limits("80", "8", "0", "4", "30"), None);
        assert_eq!(limits("80", "8", "7", "x", "30"), None);
        assert_eq!(limits("80", "8", "7", "4", "x"), None);
        assert_eq!(
            limits("80", "8", "7", "4", "0").map(|limits| limits.min_part),
            Some(0.0)
        );
    }
}
