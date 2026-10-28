//! The user's free time: the usual week and date overrides (F1, F2).

use cot::auth::Auth;
use cot::auth::db::DatabaseUser;
use cot::db::{Auto, Database, ForeignKey, LimitedString, Model, query};
use cot::json::Json;
use cot::request::extractors::State;
use eventually_api as api;
use eventually_core::effort::{hours_from_minutes, minutes_from_hours};
use eventually_core::free_time::{FreeTime, MINUTES_PER_DAY, Override, Week};

use super::{ClockState, user_id};
use crate::api::error::ApiError;
use crate::events::{self, Change};
use crate::models::{FreeTimeOverride, FreeTimeWeek};
use crate::ranking;

/// Returns the user's free time.
pub(super) async fn get(auth: Auth, db: Database) -> cot::Result<Json<api::FreeTime>> {
    let free_time = ranking::free_time(&db, user_id(&auth)?).await?;
    Ok(Json(view(free_time.as_ref())))
}

/// Replaces the user's free time: the usual week and all date overrides.
pub(super) async fn put(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Json(request): Json<api::FreeTime>,
) -> cot::Result<Json<api::FreeTime>> {
    let id = user_id(&auth)?;
    let free_time = free_time(&request)?;

    let mut transaction = db.begin().await?;
    let before = view(ranking::free_time(&mut transaction, id).await?.as_ref());
    let user = || ForeignKey::<DatabaseUser>::PrimaryKey(Auto::fixed(id));
    let key = user();
    query!(FreeTimeWeek, $user == key)
        .delete(&mut transaction)
        .await?;
    let key = user();
    query!(FreeTimeOverride, $user == key)
        .delete(&mut transaction)
        .await?;
    if let Some(free_time) = &free_time {
        let [
            monday,
            tuesday,
            wednesday,
            thursday,
            friday,
            saturday,
            sunday,
        ] = free_time.week().days();
        let mut week = FreeTimeWeek {
            id: Auto::auto(),
            user: user(),
            kind: LimitedString::new(ranking::week_kind(free_time.week()))
                .expect("the kinds' names fit"),
            monday,
            tuesday,
            wednesday,
            thursday,
            friday,
            saturday,
            sunday,
        };
        week.insert(&mut transaction).await?;
        for date in free_time.overrides() {
            let mut stored = FreeTimeOverride {
                id: Auto::auto(),
                user: user(),
                first: date.first,
                last: date.last,
                minutes: date.minutes,
            };
            stored.insert(&mut transaction).await?;
        }
    }

    let after = view(free_time.as_ref());
    if after != before {
        events::record(
            &mut transaction,
            Some(id),
            clock.now(),
            Change::updated("free_time.updated", "free_time", id, &before, &after),
        )
        .await?;
    }
    transaction.commit().await?;
    Ok(Json(after))
}

/// Reads free time from a request.
fn free_time(request: &api::FreeTime) -> Result<Option<FreeTime>, ApiError> {
    let Some(week) = request.week else {
        if request.overrides.is_empty() {
            return Ok(None);
        }
        return Err(ApiError::invalid(
            "set the usual free time in a week before overriding it for dates",
        ));
    };
    let week = match week {
        api::Week::EveryDay { hours } => Week::EveryDay(minutes(hours)?),
        api::Week::WeekdaysAndWeekend { weekdays, weekend } => Week::WeekdaysAndWeekend {
            weekdays: minutes(weekdays)?,
            weekend: minutes(weekend)?,
        },
        api::Week::PerWeekday {
            monday,
            tuesday,
            wednesday,
            thursday,
            friday,
            saturday,
            sunday,
        } => Week::PerWeekday([
            minutes(monday)?,
            minutes(tuesday)?,
            minutes(wednesday)?,
            minutes(thursday)?,
            minutes(friday)?,
            minutes(saturday)?,
            minutes(sunday)?,
        ]),
    };
    let overrides = request
        .overrides
        .iter()
        .map(|date| {
            Ok(Override {
                first: date.first,
                last: date.last,
                minutes: minutes(date.hours)?,
            })
        })
        .collect::<Result<_, ApiError>>()?;
    FreeTime::new(week, overrides)
        .map(Some)
        .map_err(|error| ApiError::invalid(error.to_string()))
}

/// Converts a day's free hours into minutes.
fn minutes(hours: f64) -> Result<i64, ApiError> {
    minutes_from_hours(hours)
        .filter(|&minutes| minutes <= MINUTES_PER_DAY)
        .ok_or_else(|| ApiError::invalid("a day can have between 0 and 24 hours of free time"))
}

/// The API representation of free time; `None` while the user hasn't set it.
pub(crate) fn view(free_time: Option<&FreeTime>) -> api::FreeTime {
    let Some(free_time) = free_time else {
        return api::FreeTime::default();
    };
    let week = match free_time.week() {
        Week::EveryDay(minutes) => api::Week::EveryDay {
            hours: hours_from_minutes(minutes),
        },
        Week::WeekdaysAndWeekend { weekdays, weekend } => api::Week::WeekdaysAndWeekend {
            weekdays: hours_from_minutes(weekdays),
            weekend: hours_from_minutes(weekend),
        },
        Week::PerWeekday(days) => {
            let [
                monday,
                tuesday,
                wednesday,
                thursday,
                friday,
                saturday,
                sunday,
            ] = days.map(hours_from_minutes);
            api::Week::PerWeekday {
                monday,
                tuesday,
                wednesday,
                thursday,
                friday,
                saturday,
                sunday,
            }
        }
    };
    api::FreeTime {
        week: Some(week),
        overrides: free_time
            .overrides()
            .iter()
            .map(|date| api::FreeTimeOverride {
                first: date.first,
                last: date.last,
                hours: hours_from_minutes(date.minutes),
            })
            .collect(),
    }
}
