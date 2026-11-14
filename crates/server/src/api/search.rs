//! Full-text search across every task the user can see, closed ones included (H3), through
//! SQLite's FTS5 (`queries::search_tasks`).

use std::collections::HashMap;

use cot::auth::Auth;
use cot::db::Database;
use cot::json::Json;
use cot::request::extractors::{State, UrlQuery};
use eventually_api as api;

use super::{ClockState, user_id};
use crate::access::{self, foreign_key_id};
use crate::api::categories;
use crate::queries::{self, TaskSearch};
use crate::ranking;
use crate::viewer::Viewer;

/// The most tasks a page has, and how many it has when not asked.
const MAX_PAGE: u32 = 200;
const DEFAULT_PAGE: u32 = 50;

/// Finds the tasks that have all the words searched for in their titles and descriptions (T17), the
/// last one maybe only begun, in the categories the user can see: open ones first, newest first, then closed ones, the most
/// recently closed first.
pub(super) async fn search(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    UrlQuery(query): UrlQuery<api::SearchQuery>,
) -> cot::Result<Json<api::SearchResults>> {
    let user_id = user_id(&auth)?;
    let (_, visible) = categories::visible(&db, user_id).await?;
    let category_ids = match query.category {
        Some(category_id) => {
            access::category(&db, user_id, category_id).await?;
            categories::subtree(&visible, category_id)
        }
        None => visible
            .iter()
            .map(|category| category.id.expect("stored categories have an ID"))
            .collect(),
    };
    let Some(words) = match_query(&query.q) else {
        return Ok(Json(api::SearchResults {
            tasks: Vec::new(),
            more: false,
        }));
    };
    let viewer = Viewer::load(&db, user_id, clock.as_ref()).await?;
    let limit = query.limit.unwrap_or(DEFAULT_PAGE).clamp(1, MAX_PAGE);
    let search = TaskSearch {
        words: &words,
        categories: &category_ids,
        state: query.state.unwrap_or(api::TaskStateFilter::All),
        today: viewer.today(),
        // one more than asked, to tell whether there are more
        limit: limit + 1,
        offset: query.offset.unwrap_or(0),
    };
    let mut found = queries::search_tasks(&db, &search).await?;
    let more = found.len() > limit as usize;
    found.truncate(limit as usize);

    // each task as it is in its category, with its sub-tasks and check-ins
    let mut categories: Vec<i64> = found
        .iter()
        .map(|task| foreign_key_id(&task.category))
        .collect();
    categories.sort_unstable();
    categories.dedup();
    let trees = ranking::trees(&db, &categories).await?;
    let trees: HashMap<i64, _> = categories.into_iter().zip(trees).collect();
    let tasks = found
        .iter()
        .map(|task| {
            let tree = &trees[&foreign_key_id(&task.category)];
            viewer.view(tree, task.id.expect("stored tasks have an ID"))
        })
        .collect();
    Ok(Json(api::SearchResults { tasks, more }))
}

/// The FTS5 query for what was typed: every word, in any order, the last one also as the start
/// of a longer one; `None` without any words. Words are what FTS5's `unicode61` tokenizer makes
/// them, runs of letters and digits, so they are quoted as they are.
fn match_query(text: &str) -> Option<String> {
    let words: Vec<&str> = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    let (last, rest) = words.split_last()?;
    let mut query: Vec<String> = rest.iter().map(|word| format!("\"{word}\"")).collect();
    query.push(format!("\"{last}\"*"));
    Some(query.join(" "))
}

#[cfg(test)]
mod tests {
    use super::match_query;

    #[test]
    fn every_word_is_looked_for_and_the_last_one_begun() {
        assert_eq!(match_query("dent").as_deref(), Some(r#""dent"*"#));
        assert_eq!(
            match_query("  Paint the fence!").as_deref(),
            Some(r#""Paint" "the" "fence"*"#)
        );
        assert_eq!(
            match_query(r#"don't "x" OR y*"#).as_deref(),
            Some(r#""don" "t" "x" "OR" "y"*"#)
        );
        assert_eq!(match_query(" ?! "), None);
    }
}
