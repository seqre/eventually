# Tasks

The asks from [TODO.md](TODO.md), grouped by area. The `#` is the item's number there.

## Working with tasks

- [x] **Complete in one click (#1).** Completing takes two clicks today: select the row, then Complete in the note under it. Add a direct control on the row that completes the task straight away; a task with open sub-tasks still has to ask first.
- [x] **Second click closes the row (#2).** Rows are selected through a radio input, which can't be unchecked by clicking it again, so selection needs its own toggle (`task_list.rs:1168`).
- [x] **Hours worked when completing (#7).** After completing, offer the "Worked on it" durations next to Undo, and log the choice as a check-in. It's optional and comes after the task is closed, so #1 stays one click.
- [x] **Undo (#5).** Only the latest check-in can be undone today, and a closed task can't be reopened at all. Add undo for complete, reject and skip, including what they brought along: closed sub-tasks and the next occurrence of a recurring task. Other changes are listed under Later.
- [x] **Save without a button (#15).** Save settings and edit forms on change, using the existing "Saved." lines as confirmation. This needs debouncing and clear handling of invalid values. Login, join and create forms keep their buttons.
- [x] **A description on the task page (#23).** A task has only a title: there's no description field in the model, the API's `Task` or the forms, and search indexes titles alone (`queries.rs:153`). Add an optional description, edited on the task page and saved on change like the other fields (#15), and render it there as full Markdown. The rendered HTML has to be sanitised, since it can come from other members of a shared category or from the API. Search and the history of changes should probably cover it too.
- [x] **When the work happened (#19).** A check-in is stamped with the moment it's sent (`check_ins.rs:83`), and `NewCheckIn` carries only a duration. Work started at 23:00 and logged at 1:00 therefore lands on the next day: Next up's chart shows it there, and it uses up that day's free time (F10). Completing, rejecting and skipping likewise stamp `closed` with the current time, and a recurring task's next occurrence counts from that day (`recurrence.rs:283`). Let a check-in and a close take an earlier date when they're made.
- [x] **Durations written like quick-add's (#27).** The "Other…" field of the check-in chooser takes hours with an optional fraction (`parse_duration` in the web's `effort.rs`, placeholder `1.5`), so 1 h 20 has to be typed as `1.33`. Accept the forms quick-add's effort takes, such as `30m`, `45m` and `1h30m` (`effort_minutes` in `quick_add.rs`, which the web crate can't reach today: it depends on `eventually-api` only), and change the placeholder to match. A bare number can keep meaning hours. The chooser is shared, so the field after completing, the row's note and the task page all gain it.

## Dates and lists

- [x] **Personal date first (#4).** `DueText` shows the official deadline, then your date after it. Swap the emphasis so the date with your safety margin leads and the official one is smaller and quieter.
- [x] **More precise "left" (#13).** `effort::rounded` shows whole hours from 45 minutes up, so 1 h 20 reads as 1 h. Round to the nearest 15 minutes instead.
- [x] **Unranked in the Whenever rail (#8).** The rail beside Next up lists only the first six ordered tasks and reduces Unranked to a "waiting" link. Show the Unranked tasks too, with room for them under that limit.
- [x] **Hide sub-tasks of a future parent (#12).** The list filters check only a task's own start date (`lists.rs:247`, `tasks.rs:78`), so sub-tasks can show while their parent is hidden. Count the parent's start date as well.
- [x] **Not started yet below the list (#18).** In the list layout a category page reduces the tasks that haven't started to a "Not started yet (N)" link under the open tasks, which opens `?show=upcoming` in place of them (`category.rs:204`). Show them as their own section below the open list instead, with the Starts column of that view. The table and the Gantt already include them, so they stay as they are.
- [x] **A soft deadline in a chosen month (#20).** The soft deadlines on the task page are only phrases relative to today (`SoftChoice` in `deadline.rs`), so This month and Next month are the only months on offer. A month further out has to be entered as a single day. Add a month picker that saves a `SoftWindow::Month` window. `Phrase::Month` already shows such a window, and `SoftChoice::matching` has to recognise it when the form opens. Quick-add could understand the month's name as well (`window` in `quick_add.rs`).
- [x] **Leave far deadlines out of Next up (#21).** Next up lists every open task with a deadline, however distant (`next_up` in `lists.rs`). Leave out the tasks whose deadline is more than two months away.
- [x] **A day that ends after midnight (#24).** A day ends at midnight in the user's time zone (S8): `today` in `clock.rs`, `date_of` in `viewer.rs`, `moment_on` in `accounts.rs`, the reminders in `notifications.rs` and `date_in` in the web's `format.rs` all take the calendar date. Work logged at 1:00 therefore counts for the next day, and so does a task closed then. Add a per-user setting for the hour the day ends, say 3:00, next to the time zone, so everything from midnight on day X up to that hour on day X + 1 counts as day X: today, the deadlines shown, the chart, the free time used up (F10), closes and the next occurrence of a recurring task. All of these have to use the same rule, so it belongs in one function next to the time zone.
- [x] **More ways to write a date in quick-add (#25).** A `<day>` in quick-add is only `today`, `tomorrow`, a weekday or an ISO date (`day` in `quick_add.rs`). Recognise more, for example `dec 1`, `1 december`, `1.12` and `tuesday in 3 weeks`. `date_of_year` already reads `14 feb` and `feb 14` for yearly schedules and can be reused. `1.12` is day.month, whatever the locale. A date without a year means the next one to come. `next tuesday` stays out, since it's unclear whether it means the next Tuesday, which a bare `tue` already gives, or the Tuesday of next week. `day` is shared by `due`, `on` and `from`, so all three gain the new forms; update the list at the top of the module and, if a new form is worth showing, the `syntax` hint under the quick-add bar.

## Pacing

Both items change `plan` in `crates/core/src/pacing.rs`, so they are best done together.

- [x] **Deadline-first planning (#11).** Each task is spread on its own across all its days, so a task due in X + 2 weeks takes time before X even when X is overbooked. When there's too much work, give the free time to the earliest deadlines first. The per-day figures and status marks are calculated separately and must stay consistent with the plan.
- [x] **Minimum split size (#9).** Nothing limits how small a daily share gets, so 1 h over 5 days becomes 12 minutes a day. Add a configurable minimum to the pacing settings, so the same hour becomes two 30-minute parts.

## Charts

- [x] **Lighter "more than you have" hatch (#3).** The cross-hatch is a dense 6 px pattern of ink lines that hides what's behind it. Make it lighter while keeping it distinct without colour, and update the rule in `DESIGN.md`.
- [x] **Scrollable charts (#10).** The Next up chart is fixed at 14 days, and the Gantt fits the full width without scrolling sideways. Let both scroll through time, which also changes what `gantt.rs` and `DESIGN.md` promise.
- [x] **Time spent on the Next up chart (#14).** The chart starts at today and only shows planned remaining effort, though check-ins already record the time logged. Extend it to past days, scrolling back as in #10, and show the time logged on each day, with today's under its plan.
- [x] **Quieter time logged (#16).** The time logged on the Next up chart is filled in solid `--ink` (`.profile-logged` in `pacing.css`), which outweighs everything else on the chart. Give it a softer colour that still stands apart from the grey planned load and stays off pink, which the One Pink Rule keeps for selection and preview. Add it as a token, then update the key, the Near-Black Ink entry and the Grey Load Rule in `DESIGN.md`.
- [x] **Hovering the chart lights up the task (#17).** Hover only goes one way today: a row under the pointer sets `hovered` (`task_list.rs:1112`) and the chart previews that task's share, but the bands and logged blocks in `profile.rs` have no pointer handlers and the row has no previewed look. Hovering a block should light up its task in the list. A block can belong to a sub-task whose parent is folded (light up the parent's row) or to a task that's closed and no longer listed.
- [x] **Hovering lights up the deadline too (#26).** When a task is hovered, in the list or on the chart, its band and logged blocks take the preview look, but its deadline marker doesn't: markers, their labels and pins in `profile.rs` only follow `selected` (`picked.run((ids, false))`), with no `is-preview` like the bands have. Give the marker the same preview, matched the same way as selection, so a shared marker lights up for any of its tasks, and add it to the chart's rules in `DESIGN.md`.

## API

- [x] **Swagger UI grouped by area (#22).** Every route in `/api/docs` sits in one flat list: the spec is built from the router (`openapi` in `api/mod.rs`) and no operation has tags, because Cot's `api_get`/`api_post` builders have no way to set them. Tag each route by area (tasks, categories, check-ins, lists, notifications, accounts, admin…) so Swagger UI groups them. Setting tags belongs in the Cot fork, and the OpenAPI snapshot will change with it.

## Brand

- [ ] **Logo (#6).** The app has only the "eventually" wordmark and a lowercase "e" icon. Design a logo, then replace the favicon, the app icons and, if it fits, the sidebar wordmark.

## Later

- [ ] **Undo for everything else (#5).** Once undoing a closed task works, expand undo to the remaining changes, such as edits, moves and deletes.
