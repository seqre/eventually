# eventually

A self-hosted, multi-user task manager that understands *how big* a task is, *when* it is due, and *how it compares* to the tasks around it, and uses that to tell each person what to work on next. It helps spread big jobs over time instead of leaving them for the night before.

Requirements are grouped by topic and are **not** listed in priority order.

---

## 1. Motivation

Existing task managers each cover part of this list, but none covers all of it. Three things are missing everywhere:

1. **Relative ordering instead of priority levels.** People think in comparisons ("A matters more than B, C is about as important as D"), not in P1–P4 or low/medium/high.
2. **Effort-aware pacing.** No app notices that a 40-hour job is due in three weeks, that you have about two free hours a day, and that you haven't started yet.
3. **Self-hosted, multi-user and effort-aware together.** Self-hosted apps with good sharing treat effort and deadlines as plain metadata, and apps that reason about effort are single-user.

---

## 2. Concepts

| Term | Meaning |
|---|---|
| **Task** | A unit of work. It can have an effort estimate, a start date, a deadline, dependencies, a recurrence, an assignee and sub-tasks. |
| **Sub-task** | A task that has a parent task. It is always in its parent's category; otherwise it is an ordinary task. |
| **Category** | A container for tasks, e.g. House, University, Personal. Categories can be nested. A category is what gets shared. |
| **Inbox** | A personal category for tasks captured without a category. |
| **Effort** | The estimated work for a task. *Remaining effort* is how much of it is still left. A task without an estimate is *unestimated*. |
| **Time spent** | The total time logged on a task through check-ins so far. |
| **Start date** | The earliest date a task can be worked on, e.g. because it waits on something outside the app. |
| **Hard deadline** | A specific date with real consequences if missed, usually set by someone else: an exam, a submission, rent. |
| **Soft deadline** | A self-imposed target window of a day, 3 days, a week or a month ("sometime next week"). Missing it costs nothing except your own plan. |
| **Completed / rejected** | The two ways to close a task: it was done, or it won't be done. |
| **Free time** | The approximate number of hours per day a user has for tasks. |
| **Safety margin** | A personal buffer that makes a user's *effective deadline* earlier than the real one. |
| **Next up** | A user's ranked list of tasks with a deadline, across all categories. |
| **Whenever** | A user's list of tasks without a deadline, across all categories, to pick up when there's time. |
| **Up for grabs** | Unassigned tasks from all of a user's shared categories. |
| **Quick wins** | An optional list of a user's short tasks, with or without a deadline. |
| **Statistics** | A page of charts about how the work went over time: what was created and closed and how much stayed open, how estimates and deadlines held, how the categories stand, how long tasks wait, and on which days of the week work gets done. |

---

## 3. Requirements

### 3.1 Categories

- **C1.** Every task belongs to exactly one category.
- **C2.** Each user has a personal **Inbox** that holds tasks created without a category.
- **C3.** Categories can be nested to any depth (University → Course X).
- **C4.** Each category's list has three sections: tasks with a deadline, ranked automatically (P3); tasks without a deadline, in a manual order (3.4); and **Unranked**, for tasks without a deadline that haven't been placed yet.
- **C5.** A parent category also offers a merged view of its whole subtree with the same sections: tasks with a deadline ranked together, each by the rules of its own category (P3), and tasks without one merged as in Whenever (P8).

### 3.2 Tasks

- **T1.** Effort is stored in hours, with fractions allowed.
- **T2.** The UI accepts effort in friendlier values: 5, 15 or 30 minutes for short tasks, and hours from 1 h upwards. It shows effort to the nearest 15 minutes, or as 5 minutes for the shortest tasks.
- **T3.** Effort is optional. An unestimated task is clearly marked, and it is left out of pacing and Quick wins until it gets an estimate. Check-ins on it still count towards its time spent.
- **T4.** Remaining effort is tracked separately from the original estimate.
- **T5.** On a task without sub-tasks, progress is reported in three ways:
  - a one-tap "worked on it" check-in, which logs activity and can carry a duration; the duration is added to the task's time spent and subtracted from its remaining effort. It counts on the day the work was done, today unless the user picks an earlier day. A duration of their own is written as quick-add writes an effort (`45m`, `1h30m`) or in hours (`1.5`)
  - a **timer**, started on the task, which measures the time worked while it runs and can be paused and resumed. Stopping it offers what it measured, to the nearest minute, to correct (for example, to take out a break) and log as a check-in, on the day the timer was started unless the user picks another, or to log and complete the task in one go, closed on that same day; or it can be discarded. Each user has one timer, on one task at a time, which follows them to every device; starting it on another task first logs or discards the one that is on. It shows beside the task's title and on every page. Completing the task pauses it, so its time can still be logged on the completed task; rejecting or skipping the task discards it
  - updating remaining effort directly, which overrides whatever it was before and doesn't change time spent.

  Every task shows its time spent so far. On a task with sub-tasks, that includes the time spent on all of them.

  Right after completing a task without sub-tasks, the user can still say how long it took, which is logged as a check-in on the closed task; with the timer on it, what the timer measured is offered.
- **T6.** A task with sub-tasks can have its own estimate. If the estimates of its sub-tasks that aren't rejected add up to more, that sum is shown and used as its estimate instead. Its remaining effort is the sum of its open sub-tasks' remaining effort, plus the part of its estimate that its sub-tasks don't cover yet. The inputs in T5 apply only to tasks without sub-tasks.
  *Example: "Thesis" is estimated at 20 h and has two sub-tasks of 6 h and 4 h. Its remaining effort is 6 + 4 + 10 = 20 h, and the 10 h stay counted until they are split into more sub-tasks or the estimate is lowered.*
- **T7.** A sub-task is always in the same category as its parent. Otherwise it has no special limitations: it can have its own effort, start date, deadline, dependencies, recurrence and sub-tasks.
- **T8.** A task can have a start date. Before that date, it doesn't appear among the open tasks in the list view of its category, which shows it in a section of its own under them, nor in Next up or Whenever, nor in Up for grabs, Quick wins or due-task reminders, but it can still be viewed, the table and Gantt chart show it (V1, V3), and pacing counts only the days from the start date to the deadline. A sub-task also waits for the start date of every task above it.
- **T9.** Deadlines are optional. A **hard** deadline is a specific date, without a time of day. A **soft** deadline is a window of a day, 3 days, a week or a month (e.g. "sometime next week", "in March"), and its last day counts as the deadline for urgency and pacing. Weeks run from Monday to Sunday, and months are calendar months.
- **T10.** A task can depend on other tasks ("B is blocked by A"), including tasks in other categories. Blocked tasks are hidden or dimmed in Next up and Whenever. Circular dependencies are rejected.
- **T11.** If a task in a shared category is blocked by a task in a category the viewer can't see, the viewer sees only "blocked by a private task of <owner>", with no title or details. The app offers no way to ask the owner to unblock it.
- **T12.** Tasks can recur on a fixed schedule ("vacuum every Monday") or relative to the last completion ("water the plants 5 days after the last time"). Fixed schedules repeat every few days, every few weeks on chosen weekdays, every few months on a day of the month or on a weekday such as the first Monday, or every few years on a date. Skipping a single occurrence is easy, and brings the next one as completing it would. Rejecting or deleting an occurrence ends the routine.
- **T13.** Each occurrence of a recurring task gets fresh copies of its sub-tasks: those the previous occurrence had when it was closed, except rejected ones, open again with their original estimates. Its deadline keeps the same offset from the occurrence date as on the original task (e.g. due 2 days after it appears).
- **T14.** The next occurrence of a recurring task appears only after the current one is closed, so missed occurrences never pile up. On a fixed schedule, it lands on the first scheduled date after both the current occurrence's date and the day it was closed, so closing an occurrence early never brings the next one forward.
- **T15.** When a recurring task is completed, its next occurrence is unassigned, unless the task has the "keep assignee" flag set.
- **T16.** A task can be moved to another category, and its sub-tasks always move with it. Moving a task into a private category clears its assignee unless that is the category's owner. Dependencies stay as they are and are shown as opaque where needed (T11).
- **T17.** A task can have a description in Markdown, with GitHub's extras: tables, task lists, strikethrough, footnotes and web addresses linked as written. It is read formatted on the task's page and written there; HTML in it shows as text, and links can't run anything. A row in a list shows that the task has one, search finds its words, and the next occurrence of a recurring task keeps it.

### 3.3 Closing tasks

- **K1.** A task is closed by either **completing** or **rejecting** it. Rejecting keeps the task and its history, unlike deleting.
- **K2.** A task can be completed only when all its sub-tasks are closed.
- **K3.** When closing a task that has open sub-tasks, the user can choose to close all of them in the same way (complete all, or reject all).
- **K4.** Closed tasks don't appear in Next up, Whenever, Up for grabs, Quick wins or reminders, but they can still be viewed.
- **K5.** When a task that blocks other tasks is rejected, the user is asked whether to unblock those tasks or keep them blocked.
- **K6.** Tasks can still be deleted. Deleting a task that blocks others asks the same question as K5.
- **K7.** Deleting a category that contains tasks asks whether to delete them or move them to another category (e.g. the Inbox).
- **K8.** Completing, rejecting or skipping a task can be undone. The task opens again with the sub-tasks that closed with it, and the next occurrence that closing it made is removed, unless that occurrence has changed since.
- **K9.** The user can say a task was closed on an earlier day, as offered right after closing it. The sub-tasks that closed with it move to that day too, and so does the next occurrence of a recurring task, unless it has changed since.
- **K10.** Closing the last open sub-task of a task never closes that task by itself. Right after, the user is asked whether to close it too, in any of the ways its page offers (complete, skip an occurrence, reject).

### 3.4 Ordering

- **O1.** Within a category, tasks without a deadline form **one ordered list with ties**. Every such task has a position, and tied tasks ("about equally important") share one. There are no priority levels. Tasks with a deadline are not in this order; they are ranked by their deadline (P3).
- **O2.** Reordering is done by dragging. Dropping a task *onto* another ties them.
- **O3.** A shared category has one order that is the same for every member. Any editor can change it.
- **O4.** A new task without a deadline goes into the **Unranked** section until someone places it. A task that gets a deadline leaves the order, and a task whose deadline is removed goes into Unranked.

### 3.5 Views

- **V1.** Tasks can be shown as a **list** (the sections from C4), a **table** and a **Gantt chart**.
- **V2.** Every view is available for a single category, for a parent category's subtree, and for Next up and Whenever.
- **V3.** The Gantt chart shows each task with a deadline as a bar from its start date (or its creation date, if it has none) to its deadline, with sub-tasks under their parent and, once dependencies exist, the dependencies between them. It opens on today and scrolls through time, and can also fit everything into the width. Tasks without a deadline are listed next to the chart.

### 3.6 Prioritization

- **P1.** Urgency rises as the deadline approaches, measured relative to remaining effort and the user's free time. A five-minute task due in two days is not urgent; a 40-hour task due in a week is.
- **P2.** Hard deadlines weigh more in urgency than soft ones.
- **P3.** In a category's list, tasks with a deadline are ranked by deadline pressure and how many tasks they unblock. The ranking is computed for the viewer and uses their effective deadlines wherever their safety margin applies (3.8). In a private category, deadline pressure uses the owner's free time. In a shared category, it ignores free time and compares remaining effort with the calendar days left.
- **P4.** Ranking uses a few named, tunable weights (deadline pressure, hard vs. soft deadlines, unblocking). Users cannot supply their own ranking code.
- **P5.** The ranking weights are **global**: one set for the whole server, set by the admin.
- **P6.** Every ranking can explain itself ("why is this on top?").
- **P7.** **Next up** is a single list of tasks with a deadline across all categories, ranked by deadline pressure and how many tasks they unblock. Tasks whose own date is more than two months away are due later: they wait under the list until the user asks for them, unless one of their open sub-tasks is due sooner.
- **P8.** **Whenever** is a single list of tasks without a deadline across all categories, to pick up when there's time. Tasks from the same category keep their category order, with Unranked tasks last. Between categories, the task that unblocks more tasks goes first, and otherwise the one with the better position in its own category.
- **P9.** Next up and Whenever show only tasks assigned to the user. Tasks in a user's private categories count as assigned to that user.
- **P10.** Next up is calculated with the viewing user's own settings (safety margin, free time). The same shared task can therefore rank differently for different members.
- **P11.** **Up for grabs** lists the unassigned tasks from all of the user's shared categories. A user can claim a task from it with one tap, which assigns it to them.
- **P12.** A user can turn on a **Quick wins** list. It shows the user's tasks whose original estimate is at or below a personal limit (default 30 minutes), separately from Next up and Whenever, with or without a deadline. The same rules as Next up apply otherwise: only open, unblocked tasks assigned to the user whose start date has passed.
- **P13.** Lists can be filtered, e.g. by available time ("I have 15 minutes") or by category ("only University").

### 3.7 Free time and pacing

- **F1.** Each user sets their approximate free time per day for tasks. It can be:
  - the same every day
  - set per weekday
  - split into weekdays vs. weekend days.
- **F2.** Users can override their free time for specific dates or date ranges (a vacation, a busy day), including setting it to zero.
- **F3.** Deadlines are counted in calendar days. Free time determines how many of the needed hours fit into those days.
- **F4.** For each task and for all of a user's tasks together, pacing shows the **hours per day needed** to finish on time and compares it with the user's free time, as far as earlier deadlines leave it (F8).
- **F5.** Pacing nudges the user when the hours needed get close to or above their free time, or when a big task with a deadline hasn't moved for a while. Each user sets what counts as close (by default 80% of their free time), as big (8 h left) and as a while (7 days with nothing logged).
  *Example: "Thesis chapter: 24 h left, 12 days to the deadline → ≈ 2 h/day needed; you have ~3 h/day free; nothing logged in 10 days."*
- **F6.** Recurring tasks get pacing nudges only when their effort is at or above a configurable threshold (default 4 h). Smaller recurring tasks get plain due-date reminders.
- **F7.** When an unassigned task in a shared category needs pacing attention, every member gets the nudge (subject to their notification choices, N5) until someone claims it. Each member's nudge uses their own settings.
- **F8.** A user's free time goes to their earliest deadlines first, and later tasks spread over what is left. A task's hours per day and its tight or over status count only the free time left for it, so a task that would fit on its own can be tight or over because of what is due before it.
  *Example: with too much due by Friday, a task due two weeks later gets no time until Saturday.*
- **F9.** Each user sets the smallest part a task is split into on a day (by default 30 minutes, 0 for no limit). A task that would get less than that a day takes fewer days instead, the soonest ones.
  *Example: 1 h over 5 days becomes two 30-minute parts, today and tomorrow, not 12 minutes a day.*
- **F10.** A check-in records who made it. The time a user logs today uses up that much of today's free time, so their plan, hours per day, statuses and tightest stretch count only what is left of it, whichever task it was logged on. Next up's chart shows the time they logged on each day, today's under today's plan, and scrolls through time, from their first day with time logged to the last with anything planned. Pointing at a task's share on the chart names the task and picks it out in the list, even one closed since.
- **F11.** Next up's chart tells apart, in each task's share of a day, the hours that can't wait for a later day from those that could: what the free time of the later days can't hold before the deadlines, counting as if the days before went as planned, is what has to be done that day to stay on time, and the rest only gets the user ahead. Next up says it for today too.
  *Example: 6 h due in three days with 4 h free a day: none of today's 2 h has to be done today, while on the deadline day all of it does.*

### 3.8 Personal safety margin

- **M1.** The safety margin is a **personal** setting. It exists only per user; categories and individual tasks have no margin settings.
- **M2.** A user's margin is a small table that maps ranges of remaining effort to a percentage of the remaining effort, so the margin shrinks as work gets done. That share is converted to days by counting back from the deadline through the user's actual free time for each day (F1, F2) until it is covered, rounded to the nearest whole day.
  *Example: "≥ 40 h → 20%". With 80 h left, that gives 16 h; at 4 h/day of free time that is a 4-day margin, and more if days with no free time, like a vacation, fall in that stretch.* Small tasks round down to 0 days and keep their real deadline. A range can also be set to "no margin". The effective deadline is never earlier than today, so a margin alone never makes a task overdue.
- **M3.** No user has a margin by default.
- **M4.** A user's margin applies to every category they can see, shared ones included.
- **M5.** A user can turn their margin off for specific categories. Turning it off for a category also turns it off for its sub-categories, and it can be turned back on for a specific sub-category.
- **M6.** Separate personal switches decide whether the margin applies to recurring tasks and to soft deadlines.
- **M7.** The margin affects only that user's view: their effective deadlines, urgency, pacing, category lists and Next up. Another member of the same shared category without a margin sees the real deadline, and may see the category's tasks with a deadline in a different order.
- **M8.** The effective deadline is the main date shown, and the real deadline is always shown next to it, smaller and quieter.

### 3.9 Reminders and notifications

- **N1.** Reminders cover due dates, recurring tasks, pacing (3.7) and "this task was unblocked".
- **N2.** Reminders get more frequent as slack shrinks and stay quiet while the user is on track.
- **N3.** Reminders are grouped into digests rather than sent one by one. Users can set quiet hours.
- **N4.** A missed soft deadline moves forward by the length of its window: a task due "sometime next week" that isn't done moves to the week after. A missed hard deadline gets more insistent reminders.
- **N5.** For each shared category, every member chooses which events notify them (e.g. new task, assigned to me, completed, deadline approaching), or mutes the category entirely.

### 3.10 Users and sharing

- **S1.** Each person has their own account and their own private categories.
- **S2.** Accounts are created by an admin of the server, who invites users with a one-time link that works for a week; the person opening it picks their username, display name and password. Admins also manage the accounts: they can give a user a link to set a new password, deactivate an account (it keeps its data but can't log in) or reactivate it, delete it, and make other users admins. There is always at least one active admin. The admins also set the global ranking weights (P5).
- **S3.** Only categories can be shared. Individual tasks cannot.
- **S4.** Sharing a category shares its whole subtree. A sub-category can also be shared on its own while its parent stays private.
- **S5.** Members of a shared category are either an **editor** or the **owner**:
  - Editors can do everything with tasks: create, edit, reorder, assign, claim, complete, reject and delete them.
  - The owner can also manage members and the category itself, and can hand ownership over to another member.
- **S6.** A task has at most one assignee, or none. A new task in a shared category starts unassigned unless its creator picks a member. When a category is first shared, its owner chooses whether its open tasks stay assigned to them or become unassigned.
- **S7.** When a member leaves or is removed from a shared category, their tasks in it become unassigned. If the owner leaves, ownership passes automatically to the longest-standing member. Deleting an account does the same in every shared category the user is in.
- **S8.** Each user has a time zone setting and the hour their day ends, from midnight to 6:00. Days, deadlines and reminders follow them: what happens after midnight but before that hour counts for the day before, so work logged at 1:00 still belongs to the evening it was done.
- **S9.** Whoever runs the server can have it log browsers in as one chosen user without the login screen, for a server only they use or one behind a login of its own. That user keeps their own permissions, and the other accounts keep working: logging out shows the login screen in that browser, where anyone can log in with their password or go back to the chosen user. The API still needs a login or an API token.

### 3.11 History and search

- **H1.** Every change is recorded in an **audit log**: who did what and when, covering tasks, categories, sharing and settings.
- **H2.** Members of a shared category can see its full history. Each user can see the history of their own private categories and settings.
- **H3.** Full-text search covers the titles and descriptions of all tasks a user can see, including closed ones.

### 3.12 Statistics

- **R1.** A **Statistics** page shows how the work went over time, as charts whose figures can also be read as a table. It covers the last 4 weeks, 3 months (the default), a year or everything, counted by the week (the default) or the month, and each period starts with the whole week or month it falls in. It counts the tasks the user can see, in their own categories and the ones shared with them, so a shared category counts its other members' work too; it can be narrowed to one category with the categories inside it, and to the user's own tasks as Next up counts them (P9). Days are the user's (S8).
- **R2.** Only tasks without sub-tasks count, since a task with sub-tasks only groups them, and each occurrence of a recurring task counts as a task of its own. A task counts on the day it was created and the day it was closed, an earlier day it was moved to included (K9). Deleted tasks don't count.
- **R3.** The tasks closed in each week or month, with completed, rejected and skipped told apart. Every other figure that counts closed tasks counts only the completed ones.
- **R4.** The tasks created in each week or month, next to those closed, and the tasks open at the end of each, however long ago they were created, so it shows whether the pile grows.
- **R5.** For the tasks completed in each week or month that have an estimate and some time logged, the time logged against the estimate: how many took longer than estimated, and the median of the time logged divided by the estimate. It can be set against the first estimate each task was given, as the history of changes keeps it (H1; the current one for a task whose history doesn't reach back to it), or the current one, the first by default. The same is shown for each category over the whole period.
- **R6.** For each category, with the categories inside it added in and shown under it: the tasks open now, the effort left on them, and the tasks completed in the period.
- **R7.** How long tasks wait, counted from the day they were created or their start date (T8), whichever is later: the median and average number of days the tasks completed in each week or month took, and the median and average age of the open tasks today, with how many are under a week, under four weeks, under 3, 6 and 12 months, and older. An open task that can't be started yet isn't counted.
- **R8.** The tasks with a deadline completed in each week or month, by the day of their deadline (the last day of a soft one's window) or after it.
- **R9.** The tasks completed and the hours logged on each day of the week over the period. With only the user's own tasks, only the hours they logged count.

### 3.13 Platform

- **A1.** The app is self-hostable and easy to run, with minimal maintenance.
- **A2.** **Every action available in the UI is also possible through the API.** No feature exists only in the UI. This includes personal settings (free time, safety margin, Quick wins, notifications), sharing, and reading Next up, Whenever, Up for grabs and Quick wins together with their ranking explanations.
- **A3.** The API offers webhooks/events.
- **A4.** There is no separate mobile app. The web app is mobile-friendly and installable as a **PWA**, with fast capture and push notifications on the phone.
- **A5.** Tasks can be quick-added with natural-language parsing, where `#name` picks the category and `@name` assigns the task to a member of a shared category, e.g. "vacuum every mon #house @ben ~30min". A day can be written as `today`, `tomorrow`, a weekday, `tue in 3 weeks` (that weekday in the week three weeks on), `in 3 days`, `in 2 weeks`, `1 dec`, `dec 1st`, `1.12` (always day first) or `2026-12-01`, with an optional year where it's left out the next one to come, and a soft deadline in a month as `in march`.

---

## 4. Ideas for later

Not accepted or rejected yet, and in no particular order.

- Local-first / offline use.
- Kanban board view.
- LLM integration: natural-language task entry and parsing beyond the built-in quick-add, voice input, breaking big tasks into sub-tasks, suggesting effort estimates, and asking questions about your tasks in plain language.
- Location-based features, e.g. "I'm at home" filters or reminders when arriving somewhere.
- More ways to get an account: open sign-up (toggled by the admin), OIDC/SSO login, and inviting someone by email when sharing a category with them.
- Next up ranking that also takes importance into account across categories.
- Time-blocking suggestions based on effort and free time.
- Import from Todoist / TickTick / Vikunja / Taskwarrior; export everything (JSON, iCal).
- CalDAV/iCal feed of deadlines so they show up in a calendar.
- History and stats: estimated vs. actual effort, to calibrate estimates over time.
- Notes and attachments on tasks.
- % done for each task, derived from its remaining effort and estimate.
- More notification channels: email, ntfy/Gotify, Telegram/Matrix.
- Keyboard-first desktop UI; CLI client built on the API.

---

## 5. Existing solutions that come close

| App | What it gets right | Why it doesn't fit |
|---|---|---|
| **[Vikunja](https://vikunja.io/)** | Self-hosted, API-first REST, shared projects/teams, recurring tasks, "blocked by" [task relations](https://vikunja.io/help/task-relations/), list/table/kanban/Gantt views, mobile app. | Fixed 1–5 priorities instead of relative ordering. No effort-aware urgency or pacing (there's an open [request for Taskwarrior-like urgency](https://community.vikunja.io/t/introduce-configurable-urgency-mechanism-akin-to-taskwarrior/4007)). No safety margins. The closest overall. |
| **[Taskwarrior](https://taskwarrior.org/) 3 + TaskChampion** | Configurable [urgency score](https://taskwarrior.org/docs/urgency/) (due date, dependencies, tags), dependencies, recurrence, self-hostable [sync server](https://lwn.net/Articles/969904/), scriptable. | CLI-centric, and mobile clients are weak. No multi-user sharing. Priority is still H/M/L. No effort-aware pacing. |
| **[Tududi](https://github.com/chrisvel/tududi)** | Self-hosted, areas → projects → tasks, smart recurring tasks, REST API, Telegram integration. | Sharing and dependency support is limited. No relative ordering or effort model. |
| **[Super Productivity](https://super-productivity.com/)** | Open source, time estimates + time tracking, projects/tags, self-hostable sync. | Single-user. No dependencies. No API to speak of. Estimates feed timeboxing, not deadline pacing. |
| **[Donetick](https://donetick.com/)** | Great for the shared-house part: self-hosted, "circles" for roommates/family, recurring chores with assignment rotation, full API. | Chore-focused, not a general task manager. No dependencies or effort-based prioritization. |
| **[Obsidian Tasks](https://publish.obsidian.md/tasks/)** | Plain files, urgency score, recurrence, dependencies. | Lives inside a note-taking app. No real multi-user sharing. No API. Clunky on mobile. |
| **Todoist / TickTick** | Polished, mobile-friendly, sharing, recurrence, natural-language input, API (Todoist). | Not self-hostable. Fixed priority levels. No dependencies (Todoist), no pacing. |

The parts exist in different places: Vikunja's sharing, API and views, Taskwarrior's urgency math, Super Productivity's estimates, Donetick's shared chores. No app combines them, and none offers relative ordering, effort-based pacing or personal safety margins.
