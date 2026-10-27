use eventually_api::Category;
use leptos::prelude::*;

use crate::state::category_name;
use crate::tree;

/// A select of categories in tree order, each shown with the names of the categories it is in.
/// Styles: `style/components/form.css`.
#[component]
pub(crate) fn CategorySelect(
    /// The chosen category; `None` is the `none_label` option.
    value: RwSignal<Option<i64>>,
    /// The categories to offer.
    #[prop(into)]
    categories: Signal<Vec<Category>>,
    /// Categories left out of the options, such as the one being moved and its sub-categories.
    #[prop(into, optional)]
    exclude: Signal<Vec<i64>>,
    /// The label of an extra first option for `None`, such as "Top level".
    #[prop(into, optional)]
    none_label: Option<Signal<String>>,
    /// `id` of the select, for its `<label for>`.
    id: &'static str,
) -> impl IntoView {
    let options = move || {
        let all = categories.get();
        let exclude = exclude.get();
        tree::tree(&all)
            .into_iter()
            .filter(|node| !exclude.contains(&node.category.id))
            .map(|node| {
                let id = node.category.id;
                let path = tree::path(&all, id);
                let label = if node.category.is_inbox {
                    category_name(&node.category)
                } else {
                    path.join(" / ")
                };
                view! {
                    <option value=id.to_string() selected=move || value.get() == Some(id)>
                        {label}
                    </option>
                }
            })
            .collect_view()
    };

    view! {
        <select
            class="form-input"
            id=id
            on:change=move |event| value.set(event_target_value(&event).parse().ok())
        >
            {none_label
                .map(|label| {
                    view! {
                        <option value="" selected=move || value.get().is_none()>
                            {label}
                        </option>
                    }
                })}
            {options}
        </select>
    }
}
