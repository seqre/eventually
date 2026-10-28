use leptos::prelude::*;

use crate::i18n::{t, t_string, use_i18n};
use crate::state::use_app;

/// The initials a name is shown by: the first letters of its first two words, such as "CN" for
/// "Carol Nowak".
pub(crate) fn initials(name: &str) -> String {
    name.split_whitespace()
        .filter_map(|word| word.chars().next())
        .take(2)
        .flat_map(char::to_uppercase)
        .collect()
}

/// Who a task in a shared category is assigned to (S6): their initials, "you", or "up for grabs"
/// when nobody is. Styles: `style/components/person.css`.
#[component]
pub(crate) fn PersonMark(assignee: Option<i64>) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    move || match assignee {
        None => view! {
            <span class="person is-nobody">{t!(i18n, person.nobody)}</span>
        }
        .into_any(),
        Some(id) if app.user_id() == Some(id) => view! {
            <span class="person" title=move || t_string!(i18n, person.assigned_to_you)>
                <span aria-hidden="true">{t!(i18n, person.you)}</span>
                <span class="sr-only">{t!(i18n, person.assigned_to_you)}</span>
            </span>
        }
        .into_any(),
        Some(id) => {
            let name = app.person_name(id).unwrap_or_default();
            let title = t_string!(i18n, person.assigned_to, name = name.clone()).to_string();
            let label = title.clone();
            view! {
                <span class="person" title=title>
                    <span aria-hidden="true">{initials(&name)}</span>
                    <span class="sr-only">{label}</span>
                </span>
            }
            .into_any()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::initials;

    #[test]
    fn initials_of_up_to_two_words() {
        assert_eq!(initials("Carol Nowak"), "CN");
        assert_eq!(initials("ben"), "B");
        assert_eq!(initials("Anna Maria von Berg"), "AM");
        assert_eq!(initials(""), "");
    }
}
