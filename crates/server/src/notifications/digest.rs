//! The morning and evening digests (N2, N3): the reminders due for each user and the notices
//! waiting for them, sent together.

use std::collections::HashMap;

use cot::db::{Auto, Database, DatabaseBackend, ForeignKey, LimitedString, Model, query};
use cot::tasks::TaskRun;
use eventually_api as api;
use eventually_core::Clock;
use eventually_core::deadline::Deadline;
use eventually_core::notifications::Slot;
use jiff::civil::Date;
use jiff::{Timestamp, ToSpan};

use super::settings::{self, Choices, Kind, Settings};
use super::{push, user_key};
use crate::access::{Sharing, foreign_key_id};
use crate::accounts;
use crate::api::lists::Whose;
use crate::api::tasks::deadline;
use crate::api::{categories, pacing};
use crate::events::{self, Change};
use crate::models::{Digest, Notice, NotificationSetting, Profile, PushSubscription, Reminder};
use crate::ranking;
use crate::tree::Tree;
use crate::viewer::Viewer;

/// Sends each active user the digest that is due for them, if it has anything in it.
pub(crate) async fn send_due(db: &Database, clock: &dyn Clock) -> cot::Result<()> {
    let now = clock.now();
    for profile in Profile::objects().all(db).await? {
        if !profile.active {
            continue;
        }
        let user_id = foreign_key_id(&profile.user);
        let (stored, settings) = settings::load(db, user_id).await?;
        let Some(since) = stored.as_ref().and_then(|stored| stored.last_digest) else {
            // an account from before notifications: its first digest is the next one
            let mut stored = settings.to_stored(user_id, stored.as_ref());
            stored.last_digest = Some(now);
            stored.save(db).await?;
            continue;
        };
        let tz = accounts::time_zone_of(&profile);
        if let Some((slot, _)) = settings.times.due(&tz, since, now) {
            let stored = stored.expect("the last digest is stored");
            send(db, clock, user_id, &settings, stored, slot).await?;
        }
    }
    Ok(())
}

/// Sends the user's digest for `slot`: the reminders due by their cadences and the notices
/// waiting for it. Nothing goes out when there is nothing to tell (N2).
async fn send(
    db: &Database,
    clock: &dyn Clock,
    user_id: i64,
    settings: &Settings,
    mut stored: NotificationSetting,
    slot: Slot,
) -> cot::Result<()> {
    let now = clock.now();
    let (_, profile) = accounts::get(db, user_id).await?;
    let today = accounts::today(&profile, clock);
    let reminders = reminders(db, clock, user_id, settings).await?;

    let mut transaction = db.begin().await?;
    let waiting: Vec<Notice> = query!(Notice, $user == user_key(user_id))
        .all(&mut transaction)
        .await?
        .into_iter()
        .filter(|notice| notice.digest.is_none())
        .collect();
    let sent: HashMap<(Kind, Option<i64>), Reminder> = query!(Reminder, $user == user_key(user_id))
        .all(&mut transaction)
        .await?
        .into_iter()
        .filter_map(|reminder| {
            let kind = Kind::from_name(reminder.kind.as_str())?;
            let task = reminder.task.as_ref().map(foreign_key_id);
            Some(((kind, task), reminder))
        })
        .collect();
    let due: Vec<(Kind, Option<i64>, api::Notice)> = reminders
        .into_iter()
        .filter(|(kind, task, _)| {
            let last = sent.get(&(*kind, *task)).map(|reminder| reminder.last_sent);
            settings.cadence(*kind).is_due(last, today)
        })
        .collect();

    stored.last_digest = Some(now);
    stored.update(&mut transaction).await?;
    if waiting.is_empty() && due.is_empty() {
        transaction.commit().await?;
        return Ok(());
    }

    let mut digest = Digest {
        id: Auto::auto(),
        user: user_key(user_id),
        sent: now,
        slot: LimitedString::new(slot.name()).expect("slot names are short"),
        read: false,
    };
    digest.insert(&mut transaction).await?;
    let digest_id = digest.id.expect("inserted digests have an ID");
    let digest_key = || Some(ForeignKey::PrimaryKey(Auto::fixed(digest_id)));
    for (kind, task_id, notice) in due {
        let mut reminder = sent.get(&(kind, task_id)).cloned().unwrap_or(Reminder {
            id: Auto::auto(),
            user: user_key(user_id),
            task: task_id.map(|id| ForeignKey::PrimaryKey(Auto::fixed(id))),
            kind: LimitedString::new(kind.name()).expect("kind names are short"),
            last_sent: today,
        });
        reminder.last_sent = today;
        reminder.save(&mut transaction).await?;
        let mut stored = Notice {
            id: Auto::auto(),
            user: user_key(user_id),
            digest: digest_key(),
            at: now,
            body: serde_json::to_string(&notice).expect("notices always serialize"),
        };
        stored.insert(&mut transaction).await?;
    }
    for mut notice in waiting {
        notice.digest = digest_key();
        notice.update(&mut transaction).await?;
    }

    let view = view(&mut transaction, &digest).await?;
    events::record(
        &mut transaction,
        None,
        now,
        Change::created("digest.sent", "digest", digest_id, &view),
    )
    .await?;
    let subscribed = query!(PushSubscription, $user == user_key(user_id))
        .exists(&mut transaction)
        .await?;
    if subscribed {
        let run = TaskRun::new(push::TASK, now).with_payload(&digest_id)?;
        cot::tasks::db::queue(&mut transaction, run).await?;
    }
    transaction.commit().await?;
    Ok(())
}

/// The reminders that apply to the user now, before their cadences: each with its kind and the
/// task it is about (`None` for all tasks together).
async fn reminders(
    db: &Database,
    clock: &dyn Clock,
    user_id: i64,
    settings: &Settings,
) -> cot::Result<Vec<(Kind, Option<i64>, api::Notice)>> {
    let viewer = Viewer::load(db, user_id, clock).await?;
    let today = viewer.today();
    let (sharing, categories) = categories::visible(db, user_id).await?;
    let ids: Vec<i64> = categories
        .iter()
        .map(|category| category.id.expect("stored categories have an ID"))
        .collect();
    let names: HashMap<i64, String> = categories
        .iter()
        .map(|category| {
            let id = category.id.expect("stored categories have an ID");
            (id, category.name.clone())
        })
        .collect();
    let trees = ranking::trees(db, &ids).await?;
    let choices = Choices::load(db, user_id).await?;
    let found = Found {
        sharing: &sharing,
        names: &names,
        trees: &trees,
        tree_of: trees
            .iter()
            .enumerate()
            .flat_map(|(index, tree)| tree.ids().map(move |id| (id, index)))
            .collect(),
        choices: &choices,
    };

    let mut out = Vec::new();
    let last_day = today.saturating_add(i64::from(settings.due_soon_days).days());
    for tree in &trees {
        for id in tree.ids() {
            if !tree.is_open(id) || !Whose::MineOrUnclaimed.holds(&sharing, user_id, tree, id) {
                continue;
            }
            let task = tree.task(id);
            // before its start date, a task doesn't remind (T8)
            if task.start_date.is_some_and(|start| start > today) {
                continue;
            }
            let Some(notice_task) = found.task(id) else {
                continue;
            };
            out.extend(
                deadline_reminder(&viewer, tree, id, last_day)
                    .map(|(kind, due)| (kind, Some(id), due.notice(notice_task))),
            );
        }
    }

    for warning in pacing::of_user(db, user_id, clock).await?.warnings {
        let (kind, task_id) = match &warning {
            api::PacingWarning::Overall { status, .. } => (status_kind(*status), None),
            api::PacingWarning::Task {
                task_id, pacing, ..
            } => (
                pacing.status.map_or(Kind::Tight, status_kind),
                Some(*task_id),
            ),
            api::PacingWarning::Stalled { task_id, .. } => (Kind::Stalled, Some(*task_id)),
        };
        let task = match task_id {
            Some(task_id) => match found.task(task_id) {
                Some(task) => Some(task),
                None => continue,
            },
            None => None,
        };
        out.push((kind, task_id, api::Notice::Pacing { warning, task }));
    }
    Ok(out)
}

/// A reminder about a task's day.
enum Due {
    Soon(Date),
    Overdue(Date),
}

impl Due {
    fn notice(self, task: api::NoticeTask) -> api::Notice {
        match self {
            Self::Soon(due) => api::Notice::DueSoon { task, due },
            Self::Overdue(due) => api::Notice::Overdue { task, due },
        }
    }
}

/// The reminder about the day of the task `id`, if there is one: its hard deadline has passed,
/// or its deadline for the reader, or the day of its occurrence when it recurs without a
/// deadline, is from today to `last_day`.
fn deadline_reminder(viewer: &Viewer, tree: &Tree, id: i64, last_day: Date) -> Option<(Kind, Due)> {
    let today = viewer.today();
    let task = tree.task(id);
    let due = match deadline(task) {
        Some(Deadline::Hard(due)) if due < today => {
            return Some((Kind::Overdue, Due::Overdue(due)));
        }
        Some(_) => viewer.effective_due_of(tree, id)?,
        // a recurring task without a deadline is due on the day of its occurrence
        None => task.occurrence.filter(|_| tree.is_recurring(id))?,
    };
    (today..=last_day)
        .contains(&due)
        .then_some((Kind::DueSoon, Due::Soon(due)))
}

fn status_kind(status: api::PacingStatus) -> Kind {
    match status {
        api::PacingStatus::Over => Kind::Over,
        _ => Kind::Tight,
    }
}

/// What the reminders of a user are looked up in.
struct Found<'a> {
    sharing: &'a Sharing,
    names: &'a HashMap<i64, String>,
    trees: &'a [Tree],
    /// The index in `trees` of the tree each task is in.
    tree_of: HashMap<i64, usize>,
    choices: &'a Choices,
}

impl Found<'_> {
    /// The task `id` as a notice shows it; `None` when the user's choices for its category leave
    /// its reminders out: a muted category, or tasks up for grabs they don't want to hear of.
    fn task(&self, id: i64) -> Option<api::NoticeTask> {
        let tree = &self.trees[*self.tree_of.get(&id)?];
        let task = tree.task(id);
        let category_id = foreign_key_id(&task.category);
        let shared = self.sharing.is_shared(category_id);
        let up_for_grabs = shared && task.assignee.is_none();
        if shared {
            let (choices, _) = self.choices.of(self.sharing, category_id);
            if choices.muted || (up_for_grabs && !choices.up_for_grabs) {
                return None;
            }
        }
        Some(api::NoticeTask {
            id,
            title: task.title.clone(),
            category_id,
            category: self.names.get(&category_id).cloned().unwrap_or_default(),
            up_for_grabs,
        })
    }
}

/// How many digests a page of the feed has.
pub(crate) const PAGE: usize = 20;

/// The API representation of a digest, with its notices: reminders first, then what other people
/// did, in the order it happened.
pub(crate) async fn view<DB: DatabaseBackend>(db: DB, digest: &Digest) -> cot::Result<api::Digest> {
    let id = digest.id.expect("stored digests have an ID");
    let key = Some(ForeignKey::<Digest>::PrimaryKey(Auto::fixed(id)));
    let mut notices: Vec<(usize, Timestamp, i64, api::Notice)> = query!(Notice, $digest == key)
        .all(db)
        .await?
        .into_iter()
        .filter_map(|notice| {
            let body: api::Notice = serde_json::from_str(&notice.body).ok()?;
            let rank = match &body {
                api::Notice::Overdue { .. } => 0,
                api::Notice::DueSoon { .. } => 1,
                api::Notice::Pacing { .. } => 2,
                api::Notice::DeadlineMoved { .. } => 3,
                _ => 4,
            };
            Some((
                rank,
                notice.at,
                notice.id.expect("stored notices have an ID"),
                body,
            ))
        })
        .collect();
    notices.sort_by_key(|(rank, at, id, _)| (*rank, *at, *id));
    Ok(api::Digest {
        id,
        sent: digest.sent,
        slot: match Slot::from_name(digest.slot.as_str()) {
            Some(Slot::Evening) => api::DigestSlot::Evening,
            _ => api::DigestSlot::Morning,
        },
        read: digest.read,
        notices: notices
            .into_iter()
            .map(|(_, _, _, notice)| notice)
            .collect(),
    })
}

/// The digests of `user_id`, newest first.
pub(crate) async fn of_user<DB: DatabaseBackend>(db: DB, user_id: i64) -> cot::Result<Vec<Digest>> {
    let mut digests = query!(Digest, $user == user_key(user_id)).all(db).await?;
    digests.sort_by_key(|digest| std::cmp::Reverse(digest.id.expect("stored digests have an ID")));
    Ok(digests)
}
