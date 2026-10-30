//! A user's notification settings (N2, N3) and what notifies them about each shared category
//! (N5).

use std::collections::HashMap;

use cot::auth::db::DatabaseUser;
use cot::db::{Auto, DatabaseBackend, ForeignKey, LimitedString, Model, query};
use eventually_api as api;
use eventually_core::notifications::{Cadence, DigestTimes, QuietHours};
use jiff::Timestamp;
use jiff::civil::{Time, time};

use crate::access::{Sharing, foreign_key_id};
use crate::api::error::ApiError;
use crate::models::{CategoryNotification, NotificationSetting};

/// The most days ahead a deadline can be reminded of.
const MAX_DUE_SOON_DAYS: u32 = 30;

/// The kinds of reminder, each with its own cadence (N2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Kind {
    DueSoon,
    Overdue,
    Tight,
    Over,
    Stalled,
}

impl Kind {
    pub(crate) const ALL: [Self; 5] = [
        Self::DueSoon,
        Self::Overdue,
        Self::Tight,
        Self::Over,
        Self::Stalled,
    ];

    /// The name the kind is stored under.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::DueSoon => "due_soon",
            Self::Overdue => "overdue",
            Self::Tight => "tight",
            Self::Over => "over",
            Self::Stalled => "stalled",
        }
    }

    pub(crate) fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }
}

/// A user's notification settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Settings {
    pub(crate) times: DigestTimes,
    /// How many days before its deadline a task starts being reminded of.
    pub(crate) due_soon_days: u32,
    cadences: HashMap<Kind, Cadence>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            times: DigestTimes {
                morning: Some(time(8, 0, 0, 0)),
                evening: Some(time(18, 0, 0, 0)),
                quiet: Some(QuietHours {
                    from: time(22, 0, 0, 0),
                    to: time(7, 0, 0, 0),
                }),
            },
            due_soon_days: 1,
            cadences: HashMap::from([
                (Kind::DueSoon, Cadence::Daily),
                (Kind::Overdue, Cadence::EveryDigest),
                (Kind::Tight, Cadence::EveryThreeDays),
                (Kind::Over, Cadence::Daily),
                (Kind::Stalled, Cadence::Weekly),
            ]),
        }
    }
}

impl Settings {
    /// How often reminders of `kind` come back.
    pub(crate) fn cadence(&self, kind: Kind) -> Cadence {
        self.cadences.get(&kind).copied().unwrap_or(Cadence::Never)
    }

    fn of_stored(stored: &NotificationSetting) -> Self {
        let cadence = |name: &LimitedString<_>| {
            Cadence::from_name(name.as_str()).expect("stored cadences have known names")
        };
        Self {
            times: DigestTimes {
                morning: stored.morning_digest,
                evening: stored.evening_digest,
                quiet: stored
                    .quiet_from
                    .zip(stored.quiet_to)
                    .map(|(from, to)| QuietHours { from, to }),
            },
            due_soon_days: u32::try_from(stored.due_soon_days).unwrap_or(1),
            cadences: HashMap::from([
                (Kind::DueSoon, cadence(&stored.due_soon)),
                (Kind::Overdue, cadence(&stored.overdue)),
                (Kind::Tight, cadence(&stored.tight)),
                (Kind::Over, cadence(&stored.over)),
                (Kind::Stalled, cadence(&stored.stalled)),
            ]),
        }
    }

    /// The settings as stored for `user_id`, keeping `stored`'s ID and when its last digest went
    /// out.
    pub(crate) fn to_stored(
        &self,
        user_id: i64,
        stored: Option<&NotificationSetting>,
    ) -> NotificationSetting {
        let name = |kind| {
            LimitedString::new(Cadence::name(self.cadence(kind))).expect("cadence names are short")
        };
        NotificationSetting {
            id: stored.map_or_else(Auto::auto, |stored| stored.id),
            user: ForeignKey::PrimaryKey(Auto::fixed(user_id)),
            morning_digest: self.times.morning,
            evening_digest: self.times.evening,
            quiet_from: self.times.quiet.map(|quiet| quiet.from),
            quiet_to: self.times.quiet.map(|quiet| quiet.to),
            due_soon_days: i64::from(self.due_soon_days),
            due_soon: name(Kind::DueSoon),
            overdue: name(Kind::Overdue),
            tight: name(Kind::Tight),
            over: name(Kind::Over),
            stalled: name(Kind::Stalled),
            last_digest: stored.and_then(|stored| stored.last_digest),
        }
    }

    /// The API representation of the settings.
    pub(crate) fn view(&self) -> api::NotificationSettings {
        api::NotificationSettings {
            morning_digest: self.times.morning,
            evening_digest: self.times.evening,
            quiet_hours: self.times.quiet.map(|quiet| api::QuietHours {
                from: quiet.from,
                to: quiet.to,
            }),
            reminders: api::Reminders {
                due_soon_days: self.due_soon_days,
                due_soon: cadence_view(self.cadence(Kind::DueSoon)),
                overdue: cadence_view(self.cadence(Kind::Overdue)),
                tight: cadence_view(self.cadence(Kind::Tight)),
                over: cadence_view(self.cadence(Kind::Over)),
                stalled: cadence_view(self.cadence(Kind::Stalled)),
            },
        }
    }

    /// The settings a request asks for.
    pub(crate) fn of_view(view: &api::NotificationSettings) -> Result<Self, ApiError> {
        let minute = |time: Time, what: &str| {
            if time.second() == 0 && time.subsec_nanosecond() == 0 {
                Ok(time)
            } else {
                Err(ApiError::invalid(format!("{what} is set in whole minutes")))
            }
        };
        let morning = view
            .morning_digest
            .map(|time| minute(time, "the morning digest"))
            .transpose()?;
        let evening = view
            .evening_digest
            .map(|time| minute(time, "the evening digest"))
            .transpose()?;
        if let (Some(morning), Some(evening)) = (morning, evening)
            && morning >= evening
        {
            return Err(ApiError::invalid(
                "the morning digest goes out before the evening one",
            ));
        }
        let quiet = view
            .quiet_hours
            .map(|quiet| {
                Ok::<_, ApiError>(QuietHours {
                    from: minute(quiet.from, "the quiet hours")?,
                    to: minute(quiet.to, "the quiet hours")?,
                })
            })
            .transpose()?;
        if quiet.is_some_and(|quiet| quiet.from == quiet.to) {
            return Err(ApiError::invalid("the quiet hours end after they start"));
        }
        let reminders = &view.reminders;
        if reminders.due_soon_days > MAX_DUE_SOON_DAYS {
            return Err(ApiError::invalid(format!(
                "deadlines are reminded of up to {MAX_DUE_SOON_DAYS} days ahead"
            )));
        }
        Ok(Self {
            times: DigestTimes {
                morning,
                evening,
                quiet,
            },
            due_soon_days: reminders.due_soon_days,
            cadences: HashMap::from([
                (Kind::DueSoon, cadence_of(reminders.due_soon)),
                (Kind::Overdue, cadence_of(reminders.overdue)),
                (Kind::Tight, cadence_of(reminders.tight)),
                (Kind::Over, cadence_of(reminders.over)),
                (Kind::Stalled, cadence_of(reminders.stalled)),
            ]),
        })
    }
}

fn cadence_view(cadence: Cadence) -> api::Cadence {
    match cadence {
        Cadence::EveryDigest => api::Cadence::EveryDigest,
        Cadence::Daily => api::Cadence::Daily,
        Cadence::EveryThreeDays => api::Cadence::EveryThreeDays,
        Cadence::Weekly => api::Cadence::Weekly,
        Cadence::Never => api::Cadence::Never,
    }
}

fn cadence_of(cadence: api::Cadence) -> Cadence {
    match cadence {
        api::Cadence::EveryDigest => Cadence::EveryDigest,
        api::Cadence::Daily => Cadence::Daily,
        api::Cadence::EveryThreeDays => Cadence::EveryThreeDays,
        api::Cadence::Weekly => Cadence::Weekly,
        api::Cadence::Never => Cadence::Never,
    }
}

/// The stored settings of `user_id`, if they have any, and the settings that apply.
pub(crate) async fn load<DB: DatabaseBackend>(
    db: DB,
    user_id: i64,
) -> cot::Result<(Option<NotificationSetting>, Settings)> {
    let user = ForeignKey::<DatabaseUser>::PrimaryKey(Auto::fixed(user_id));
    let stored = query!(NotificationSetting, $user == user).get(db).await?;
    let settings = stored
        .as_ref()
        .map_or_else(Settings::default, Settings::of_stored);
    Ok((stored, settings))
}

/// Starts the notifications of a new account with the default settings: its first digest is the
/// first one after `now`.
pub(crate) async fn start<DB: DatabaseBackend>(
    db: DB,
    user_id: i64,
    now: Timestamp,
) -> cot::Result<()> {
    let mut stored = Settings::default().to_stored(user_id, None);
    stored.last_digest = Some(now);
    stored.insert(db).await?;
    Ok(())
}

/// What notifies a user about a shared category by default.
pub(crate) const DEFAULT_CHOICES: api::NotificationChoices = api::NotificationChoices {
    muted: false,
    new_task: false,
    assigned: true,
    completed: false,
    up_for_grabs: true,
};

/// The choices a user has set on categories (N5).
#[derive(Debug, Default)]
pub(crate) struct Choices {
    stored: HashMap<i64, CategoryNotification>,
}

impl Choices {
    /// Loads the choices of `user_id`.
    pub(crate) async fn load<DB: DatabaseBackend>(db: DB, user_id: i64) -> cot::Result<Self> {
        let user = ForeignKey::<DatabaseUser>::PrimaryKey(Auto::fixed(user_id));
        let stored = query!(CategoryNotification, $user == user)
            .all(db)
            .await?
            .into_iter()
            .map(|stored| (foreign_key_id(&stored.category), stored))
            .collect();
        Ok(Self { stored })
    }

    /// The choices set on the category itself.
    pub(crate) fn own(&self, category_id: i64) -> Option<&CategoryNotification> {
        self.stored.get(&category_id)
    }

    /// The choices that apply in `category_id`: its own, or those of the nearest category it is
    /// in that has some, or the defaults; with whether they are inherited.
    pub(crate) fn of(
        &self,
        sharing: &Sharing,
        category_id: i64,
    ) -> (api::NotificationChoices, bool) {
        let mut id = Some(category_id);
        while let Some(current) = id {
            if let Some(stored) = self.stored.get(&current) {
                return (choices_view(stored), current != category_id);
            }
            id = sharing
                .category(current)
                .and_then(|category| category.parent.as_ref().map(foreign_key_id));
        }
        (DEFAULT_CHOICES, true)
    }
}

/// The API representation of stored choices.
pub(crate) fn choices_view(stored: &CategoryNotification) -> api::NotificationChoices {
    api::NotificationChoices {
        muted: stored.muted,
        new_task: stored.new_task,
        assigned: stored.assigned,
        completed: stored.completed,
        up_for_grabs: stored.up_for_grabs,
    }
}
