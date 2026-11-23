//! The timer for the work on a task (T5): its time beside the task's title, Start, Pause, Resume
//! and Stop among the task's actions, and the timer itself in the sidebar, or under the top bar on
//! a phone, on every page. Stop opens the check-in chooser with what it measured. Styles:
//! `style/components/timer.css`.

use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::api::{self, ApiError};
use crate::components::check_in::{CheckInChooser, Measured, Work, log_work};
use crate::components::{ErrorLine, Icon, IconName};
use crate::effort;
use crate::i18n::{t, t_string, use_i18n};
use crate::state::{AppState, use_app};
use crate::timer;
use crate::words;

/// The time the timer has measured, beside the title of the task it is on: ink while it runs,
/// graphite italic while it is paused.
#[component]
pub(crate) fn TimerMark(task_id: i64) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let here = Memo::new(move |_| app.timer_on(task_id).map(|kept| kept.timer.running));
    move || {
        here.get().map(|running| {
            let time = move || timer::clock(app.timer_elapsed());
            view! {
                <span class="timer-mark" class:is-paused=!running>
                    <Icon name=IconName::Clock />
                    <span class="sr-only">{t!(i18n, timer.label)}" "</span>
                    {time}
                    {(!running).then(|| view! { ", "{t!(i18n, timer.paused)} })}
                </span>
            }
        })
    }
}

/// Start timer, or Pause or Resume and Stop while the timer is on the task. Starting it while it
/// is on another task asks first whether to log that one or discard it.
#[component]
pub(crate) fn TimerActions(
    task_id: i64,
    /// Opens the chooser with what the timer measured.
    on_stop: Callback<()>,
    error: RwSignal<Option<ApiError>>,
) -> impl IntoView {
    let app = use_app();
    let busy = RwSignal::new(false);
    let asking = RwSignal::new(false);
    // what the timer is on, as far as these actions go
    let state = Memo::new(move |_| {
        app.timer.with(|timer| match timer {
            None => Here::Off,
            Some(kept) if kept.timer.task_id == task_id => Here::On {
                running: kept.timer.running,
                open: kept.timer.task_open,
            },
            Some(_) => Here::Elsewhere,
        })
    });

    let start = move || {
        busy.set(true);
        spawn_local(async move {
            match api::start_timer(task_id).await {
                Ok(timer) => {
                    error.set(None);
                    asking.set(false);
                    app.set_timer(Some(timer));
                }
                Err(failure) => error.set(Some(failure)),
            }
            busy.set(false);
        });
    };
    let set_running = move |running: bool| {
        busy.set(true);
        spawn_local(async move {
            match api::set_timer_running(running).await {
                Ok(timer) => {
                    error.set(None);
                    app.set_timer(Some(timer));
                }
                Err(failure) => error.set(Some(failure)),
            }
            busy.set(false);
        });
    };
    // the timer on another task ends first, then starts here
    let switch = Callback::new(move |log: bool| {
        busy.set(true);
        spawn_local(async move {
            match end_timer(app, log).await {
                Ok(()) => {
                    app.tasks_changed();
                    start();
                }
                Err(failure) => {
                    error.set(Some(failure));
                    busy.set(false);
                }
            }
        });
    });

    let toggle = Callback::new(set_running);
    move || {
        match state.get() {
        Here::Off => view! { <StartButton busy on_start=Callback::new(move |()| start()) /> }.into_any(),
        Here::Elsewhere if asking.get() => view! {
            <SwitchQuestion busy on_switch=switch on_cancel=Callback::new(move |()| asking.set(false)) />
        }
        .into_any(),
        Here::Elsewhere => {
            view! { <StartButton busy on_start=Callback::new(move |()| asking.set(true)) /> }.into_any()
        }
        Here::On { running, open } => view! { <PauseStop running open busy on_toggle=toggle on_stop /> }.into_any(),
    }
    }
}

/// "Start timer".
#[component]
fn StartButton(#[prop(into)] busy: Signal<bool>, on_start: Callback<()>) -> impl IntoView {
    let i18n = use_i18n();
    view! {
        <button type="button" class="action" disabled=busy on:click=move |_| on_start.run(())>
            <Icon name=IconName::Play />
            {t!(i18n, timer.start)}
        </button>
    }
}

/// Pause or Resume, and Stop, while the timer is on the task. A paused timer on a completed task
/// can only stop.
#[component]
fn PauseStop(
    running: bool,
    /// Whether the task is still open.
    open: bool,
    #[prop(into)] busy: Signal<bool>,
    /// Called with whether the timer is to run.
    on_toggle: Callback<bool>,
    on_stop: Callback<()>,
) -> impl IntoView {
    let i18n = use_i18n();
    let toggle = (running || open).then(|| {
        let label = if running {
            view! { <Icon name=IconName::Pause />{t!(i18n, timer.pause)} }.into_any()
        } else {
            view! { <Icon name=IconName::Play />{t!(i18n, timer.resume)} }.into_any()
        };
        view! {
            <button type="button" class="action" disabled=busy on:click=move |_| on_toggle.run(!running)>
                {label}
            </button>
        }
    });
    view! {
        {toggle}
        <button type="button" class="action" disabled=busy on:click=move |_| on_stop.run(())>
            <Icon name=IconName::Stop />
            {t!(i18n, timer.stop)}
        </button>
    }
}

/// Ends the user's timer, on whichever task it is: logs what it measured on the day it started,
/// or discards it.
async fn end_timer(app: AppState, log: bool) -> api::ApiResult<()> {
    let Some(kept) = app.timer.get_untracked() else {
        return Ok(());
    };
    let task_id = kept.timer.task_id;
    match Measured::on(app, task_id).filter(|_| log) {
        Some(measured) => {
            let today = app.today();
            let work = Work {
                minutes: Some(measured.minutes),
                on: Some(measured.day).filter(|&day| day != today),
                ends_timer: true,
            };
            log_work(app, task_id, work).await?;
        }
        None => api::discard_timer().await?,
    }
    app.set_timer(None);
    Ok(())
}

/// Asked when Start timer is pressed while the timer is on another task: log that one as
/// measured, or discard it, and start here.
#[component]
fn SwitchQuestion(
    #[prop(into)] busy: Signal<bool>,
    /// Called with whether to log the other timer first.
    on_switch: Callback<bool>,
    on_cancel: Callback<()>,
) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let (title, minutes) = app
        .timer
        .with_untracked(|timer| {
            timer.as_ref().map(|kept| {
                let seconds = kept.elapsed(app.now_ms.get_untracked());
                (kept.timer.task_title.clone(), ((seconds + 30) / 60).max(1))
            })
        })
        .unwrap_or_default();
    let amount = words::amount(i18n, effort::exact(minutes));
    view! {
        <span class="timer-busy" role="group" aria-label=move || t_string!(i18n, timer.busy_label)>
            <span>{t!(i18n, timer.busy, <b> = <b />, title, amount)}</span>
            <button type="button" class="action" disabled=busy on:click=move |_| on_switch.run(true)>
                {t!(i18n, timer.log_and_start)}
            </button>
            <button type="button" class="action" disabled=busy on:click=move |_| on_switch.run(false)>
                {t!(i18n, timer.discard_and_start)}
            </button>
            <button type="button" class="action is-quiet" on:click=move |_| on_cancel.run(())>
                {t!(i18n, timer.cancel)}
            </button>
        </span>
    }
}

/// Where the user's timer is, as the actions of one task see it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Here {
    Off,
    On { running: bool, open: bool },
    Elsewhere,
}

/// The chooser once the timer stops: what it measured, to correct and log on the day it started,
/// or to discard. Logging it or discarding it ends the timer.
#[component]
pub(crate) fn TimerStop(
    task_id: i64,
    on_log: Callback<Work>,
    on_cancel: Callback<()>,
    #[prop(into)] busy: Signal<bool>,
    error: RwSignal<Option<ApiError>>,
) -> impl IntoView {
    let app = use_app();
    let measured = Measured::on(app, task_id);
    let discard = Callback::new(move |()| {
        spawn_local(async move {
            match api::discard_timer().await {
                Ok(()) => {
                    error.set(None);
                    app.set_timer(None);
                    on_cancel.run(());
                }
                Err(failure) => error.set(Some(failure)),
            }
        });
    });
    // stopped elsewhere in the meantime, it is an ordinary check-in
    let on_discard = measured.map(|_| discard);
    view! { <CheckInChooser on_log on_cancel busy measured on_discard /> }
}

/// The user's timer on every page: in the sidebar on a desktop, or with `strip` under the top bar
/// on a phone. It names the task, with a link to it, shows the time measured, and offers Pause or
/// Resume and Stop; Stop opens the chooser in place.
#[component]
pub(crate) fn TimerPanel(#[prop(optional)] strip: bool) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let stopping = RwSignal::new(false);
    let busy = RwSignal::new(false);
    let error = RwSignal::new(None::<ApiError>);
    let logged = RwSignal::new(None::<(String, i64)>);
    let task = Memo::new(move |_| {
        app.timer.with(|timer| {
            timer
                .as_ref()
                .map(|kept| (kept.timer.task_id, kept.timer.task_title.clone()))
        })
    });
    // a new timer, or none, closes the chooser
    Effect::new(move || {
        task.track();
        stopping.set(false);
    });

    let log = Callback::new(move |work: Work| {
        let Some((id, title)) = task.get_untracked() else {
            return;
        };
        busy.set(true);
        spawn_local(async move {
            match log_work(app, id, work).await {
                Ok(new) => {
                    error.set(None);
                    stopping.set(false);
                    let minutes = new.check_in.duration.map_or(0, effort::minutes);
                    logged.set(Some((title, minutes)));
                    app.tasks_changed();
                }
                Err(failure) => error.set(Some(failure)),
            }
            busy.set(false);
        });
    });
    let on_stop = Callback::new(move |()| {
        logged.set(None);
        stopping.set(true);
    });
    let cancel = Callback::new(move |()| stopping.set(false));

    let body = move || {
        let Some((id, title)) = task.get() else {
            return logged.get().map(|(title, minutes)| {
                let amount = words::amount(i18n, effort::exact(minutes));
                view! {
                    <p class="timer-logged" role="status">
                        <span>{t!(i18n, timer.logged, <b> = <b />, amount, title)}</span>
                        <button type="button" class="action is-quiet" on:click=move |_| logged.set(None)>
                            {t!(i18n, timer.dismiss)}
                        </button>
                    </p>
                }
                .into_any()
            });
        };
        let running = move || app.timer_on(id).is_some_and(|kept| kept.timer.running);
        let time = move || timer::clock(app.timer_elapsed());
        let controls = move || {
            if stopping.get() {
                view! { <TimerStop task_id=id on_log=log on_cancel=cancel busy error /> }.into_any()
            } else {
                view! {
                    <span class="timer-row">
                        <TimerActions task_id=id on_stop error />
                    </span>
                }
                .into_any()
            }
        };
        Some(
            view! {
                {(!strip).then(|| view! { <h2 class="sidebar-heading">{t!(i18n, timer.heading)}</h2> })}
                <a class="timer-task" href=format!("/tasks/{id}")>{title}</a>
                <span class="timer-row">
                    <span class="timer-time" class:is-paused=move || !running() role="timer">
                        <span class="sr-only">{t!(i18n, timer.label)}" "</span>
                        {time}
                    </span>
                    {move || (!running()).then(|| view! { <span class="timer-state">{t!(i18n, timer.paused)}</span> })}
                </span>
                {controls}
            }
            .into_any(),
        )
    };

    let shown = move || task.with(Option::is_some) || logged.with(Option::is_some);
    view! {
        <Show when=shown>
            <section
                class=if strip { "timer timer-strip" } else { "timer" }
                aria-label=move || t_string!(i18n, timer.heading)
            >
                {body}
                <ErrorLine error />
            </section>
        </Show>
    }
}
