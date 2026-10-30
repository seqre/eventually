# eventually — milestones

How the work in [REQUIREMENTS.md](REQUIREMENTS.md) is split into steps. Requirement IDs (C1, T5, P7, …) refer to REQUIREMENTS.md.

Each milestone after M0 has two steps. The backend step (a) ends with the milestone's features working and tested through the API. The frontend step (b) then builds the UI on that API. Each milestone ends with an app that is usable on its own and better than the one before.

The order puts the parts that make the app different (effort, relative ordering, ranking, pacing) early, so a single user can use it daily well before sharing and notifications exist.

---

## Ground rules for every milestone

These apply from the first milestone on, because adding them later means reworking every feature built before them.

- **API first (A2).** Every feature is built as an API endpoint first, and the UI uses only that API. A milestone is not done while something works only in the UI.
- **Every change is an event (H1, A3).** Every write produces a domain event (who, what, when, before/after), stored in the same transaction as the change. The audit log, webhooks and notifications later read from this one stream instead of each hooking into features.
- **Multi-user data model from day one (S1, S6).** Categories have an owner and a membership table, and tasks have an assignee field, even before sharing is built. All access checks go through one function, which returns "owner only" until sharing arrives in M8.
- **Dates follow the user's time zone (S8).** Deadlines and start dates are plain dates. "Today", "days left" and reminder times are computed in the viewing user's time zone.
- **Rankings are computed on read, per viewer (P10, M7).** Anything that depends on a user's settings (urgency, effective deadline, category lists, Next up) is never stored on the task. The only stored order is the manual order of tasks without a deadline (O1).
- **Time can be faked in tests.** All date logic reads from an injectable clock, so pacing, recurrence and reminders can be tested across days and time zones.
- **Mobile-friendly from the start (A4).** Every screen works on a phone as well as in a desktop browser. The installable PWA and push notifications on the phone come in M11.

---

## M0 — Project skeleton

**Goal:** set up the stack from [STACK.md](STACK.md) (a Cot backend, a Leptos frontend, SQLite and one container) and prove it can carry the rest of the plan.

- The Cot fork with its `eventually` integration branch, used by the workspace through a Cargo patch (STACK.md section 6).
- In the Cot fork: typed app state for handlers, and directories in `static_files!`.
- The workspace with the four crates from STACK.md, the build, CI and the dev loop (Trunk proxying the API to the Cot dev server).
- One container image that starts with a single command and is configured only through environment variables (A1).
- A test for each part of the stack that later milestones rely on:
  - a change and its event are stored in one transaction and roll back together (H1)
  - "today" is computed in a given time zone from a fake clock that handlers get through Cot's app state (S8)
  - an FTS5 search through raw SQL returns only rows that pass a visibility join (H3)
  - the OpenAPI spec is generated from the handlers and matches its snapshot (A2)
  - the Leptos app is served from the binary, reloading on a client-side route returns the app, and `/api` routes still reach their handlers.
- A throwaway "hello" endpoint and page, deployed the same way a self-hoster would run it.

**Done when:** a fresh checkout builds, passes CI including the tests above, and runs as a container that serves the API and a Leptos page that works on desktop and phone.

---

## M1 — Foundations and a personal task list

**Goal:** a deployable web app where a user can log in and keep simple task lists.

### M1a — Backend

- In the Cot fork: SQLite connection options in the database config, jiff field types (from upstream PR #699), token authentication, scheduled background tasks with a replaceable clock, a hook that runs before migrations, a test client that applies migrations and initializes apps, and two fixes to cot-cli: glob patterns in workspace members, and fields with a constant as a generic argument (STACK.md section 6).
- Database backups and an upgrade path for self-hosters: a nightly backup, and one more before migrations are applied (A1).
- A first admin account is set up on install, and the admin creates further users through an API endpoint. No invitations or admin UI yet (S1, S2).
- Login with a session for the browser and personal API tokens for other clients; user time zone setting (A2, S8).
- Nested categories of any depth, and a personal Inbox (C1–C3).
- Tasks with a title and an optional hard deadline (T9, hard only).
- Complete, reject and delete tasks; closed tasks are left out of active lists but can still be fetched (K1, K4, K6 without the dependency question).
- Moving a task to another category (T16, without sub-tasks and assignees).
- Deleting a category with tasks deletes them or moves them to another category, as the caller chooses (K7).
- Events recorded for every change (H1, storage only).

**Done when:** through the API alone, the admin creates a user, who creates "University → Course X", adds tasks with and without deadlines, completes one, rejects one and lists both as closed, and every one of those changes is in the event stream. The same calls also work with an API token instead of a login session, and the nightly backup is written once the faked clock passes its time.

### M1b — Frontend

- App shell for desktop and phone: login, the category tree with the Inbox, and navigation.
- Creating, editing, moving and closing tasks; viewing closed tasks.
- Managing categories, including the delete-or-move question when deleting a category with tasks (K7).
- List view for a single category (V1, list only).
- Time zone setting.
- UI strings in locale files, ready for translation.
- `EVENTUALLY_PUBLIC_URL`, so the login also holds when the server is reached over plain HTTP, such as on a home network.
- In the Cot fork: SQLite transactions that take the write lock when they begin, so concurrent requests wait for each other instead of failing (STACK.md section 6).

**Done when:** the same scenario as in M1a works in the browser on a desktop and on a phone (apart from creating the user), without touching the API directly.

---

## M2 — Effort, deadlines and start dates

**Goal:** tasks know how big they are, when they can start and when they are due.

### M2a — Backend

- Effort stored in hours with fractions (T1); unestimated tasks flagged (T3).
- Remaining effort tracked separately from the estimate; check-ins with an optional duration, and direct updates of remaining effort (T4, T5).
- Time spent per task, summed from check-ins, also on unestimated tasks (T3, T5).
- Soft deadlines as a window of a day, 3 days, a week or a month (T9).
- Start dates; tasks before their start date are left out of active lists (T8).
- Quick-add parser for `#category`, effort and date syntax, e.g. "read chapter 3 #course-x ~2h next week", as an API endpoint that returns the task it understood without creating it (A5, without recurrence).

**Done when:** through the API, a 10 h task with a soft deadline "next week" is quick-added, two check-ins of 1 h leave 8 h remaining and 2 h spent, and a task with a future start date stays out of active lists until the faked clock reaches that date.

### M2b — Frontend

- Effort entered and shown as 5/15/30 min or whole hours (T2), with a clear marker on unestimated tasks (T3).
- One-click "worked on it" check-in with an optional duration, editing remaining effort, and showing time spent (T5).
- Soft deadline picker ("this week", "next month", …) and a start date field (T8, T9).
- Quick-add box that shows what it understood before saving (A5).
- Tasks that haven't started yet kept under a "Not started yet (n)" link below a category's list (T8).

**Done when:** the same scenario as in M2a works in the browser, with the task typed into the quick-add box.

---

## M3 — Relative ordering

**Goal:** replace priority levels with one ordered list with ties.

### M3a — Backend

- Category lists return three sections: tasks with a deadline, the ordered tasks without a deadline, and Unranked (C4). Until M4, the deadline section is simply sorted by date.
- One ordered list with ties for tasks without a deadline (O1), with operations to move a task and to tie it with another (O2).
- New tasks without a deadline go into Unranked until placed; adding a deadline takes a task out of the order, and removing it puts the task into Unranked (O4).

**Done when:** through the API, tasks are put into an order, two of them are tied, the order stays the same across requests, and giving one of them a deadline moves it to the deadline section.

### M3b — Frontend

- The three sections in the category list view (C4).
- Drag to reorder, by mouse and by touch; dropping a task onto another ties them, and tied tasks are shown as such (O2).
- Placing tasks from Unranked by dragging them into the order (O4).

**Done when:** a user drags tasks into an order and ties two of them, and the order is the same after a reload and in another browser.

---

## M4 — Free time, ranking, Next up and Whenever

**Goal:** the app tells the user what to work on next. This is the first milestone where eventually does something other task managers don't.

### M4a — Backend

- Free time per day: the same every day, per weekday, or weekdays vs. weekend; overrides for dates and date ranges, including zero (F1–F3).
- Urgency from remaining effort, days left and free time, with hard deadlines weighing more than soft ones (P1, P2).
- The deadline section of category lists ranked by deadline pressure and tasks unblocked, computed for the viewer. Private categories use the owner's free time; shared categories ignore free time (P3).
- Named ranking weights for the whole server, set by the admin through the API (P4, P5, S2).
- Merged view of a category's subtree (C5).
- **Next up**: tasks with a deadline across all categories, ranked by deadline pressure and tasks unblocked (P7).
- **Whenever**: tasks without a deadline across all categories, keeping each category's order and interleaving categories by tasks unblocked and position (P8).
- At this stage both lists contain the user's own private tasks (P9, first part). The "tasks unblocked" part of every ranking stays at zero until dependencies arrive (see Not scheduled yet).
- **Quick wins** by original estimate, with a personal limit, default 30 min (P12).
- Filters by available time and category (P13).
- Every ranking returns its explanation ("why is this on top?") (P6).

**Done when:** through the API, with 2 h/day of free time, a 40 h task due in a week ranks above a 5 min task due in two days, its explanation says why, and the "I have 15 minutes" filter returns only tasks that fit.

### M4b — Frontend

- Free time settings with weekday and weekend patterns and date overrides (F1, F2).
- Next up, Whenever and Quick wins pages; Quick wins can be turned on in the settings (P7, P8, P12).
- A "why is this here?" explanation on every ranked task (P6).
- Merged list for a parent category's subtree (C5, V2 for lists).
- Filters by available time and category (P13).

**Done when:** the same scenario as in M4a works in the browser.

---

## M5 — Sub-tasks

**Goal:** break work down into smaller pieces.

### M5a — Backend

- Sub-tasks of any depth, always in the parent's category and moved with it (T7, T16).
- A parent's estimate is its own or its sub-tasks' total, whichever is greater; its remaining effort is its open sub-tasks' remaining plus the part of its own remaining effort no sub-task covers yet; its time spent includes theirs. Check-ins and direct updates only on tasks without sub-tasks (T5, T6).
- A task can be completed only when its sub-tasks are closed; closing it can close all open sub-tasks the same way (K2, K3). Deleting a task with sub-tasks deletes them too, when the caller asks for it.
- Only top-level tasks are ranked in category lists, Next up and Whenever. A parent ranks by its rolled-up remaining effort, or by its most pressing open sub-task when that ranks it higher, and its open sub-tasks follow it, ordered among their siblings the way a category's list is (C4, O1, P3, P7, P8).

**Done when:** through the API, "Thesis" is estimated at 20 h and gets two chapters of 6 h and 4 h, the parent still has 20 h remaining, a check-in on the parent is refused, the chapters follow it in Next up, and completing it is refused until the chapters are closed or it is closed together with them.

### M5b — Frontend

- Sub-tasks shown nested under their parent, with the parent's estimate, remaining effort and time spent (T6).
- Adding sub-tasks to a task, and taking a sub-task out of its parent.
- Closing a parent with open sub-tasks offers to close them all the same way (K3).

**Done when:** the same scenario as in M5a works in the browser.

---

## M6 — Pacing and the personal safety margin

**Goal:** show whether the user is on track, and let them build in a buffer.

### M6a — Backend

- Hours per day needed, per task and for all of the user's tasks together, compared with free time (F4).
- Pacing warnings when needed hours approach or exceed free time, or when a big task with a deadline hasn't moved for a while, with the user's own limits for each (F5). Delivery as notifications comes in M10.
- Safety margin table mapping ranges of remaining effort to a percentage of it, converted to whole days by counting back from the deadline through the user's actual free time per day; no margin by default (M1–M3).
- Margin applies to all categories the user can see, can be turned off per category with inheritance and re-enabling for sub-categories, and has a switch for soft deadlines (M4–M6). The switch for recurring tasks comes with recurring tasks in M9.
- The margin affects only the user's own effective deadlines, urgency, pacing, category lists and Next up; the real deadline is always returned next to the effective one (P3, M7, M8).

**Done when:** through the API, a user with "≥ 40 h → 20%" and 4 h/day free gets an 80 h task with an effective deadline 4 days before the real one, a vacation just before the deadline pushes the effective deadline earlier, and a pacing warning appears when the needed hours per day pass their free time.

### M6b — Frontend

- Pacing per task and an overall "needed vs. free" summary (F4).
- Pacing warnings shown in the app, and the settings for their limits (F5).
- Safety margin settings: the range table, per-category switches and the switch for soft deadlines (M2, M5, M6).
- The effective deadline shown next to the real one wherever a deadline appears (M8).

**Done when:** the same scenario as in M6a works in the browser, with both dates visible on the task.

---

## M7 — Table and Gantt views

**Goal:** other ways to look at the same tasks.

### M7a — Backend

- The lists for a single category, a subtree, Next up and Whenever return everything the table and Gantt views need: start or creation date, real and effective deadlines, and sub-tasks with their parent (V2, V3).
- On request, the lists also bring in the tasks whose start date is still to come, in their places among the others, since the table and Gantt chart show them (T8).

**Done when:** one request per view returns everything needed to draw it, including the tasks that haven't started yet.

### M7b — Frontend

- Table view, sortable by any column, with the tasks that haven't started yet (V1, T8).
- Gantt chart with bars from start (or creation) date to the real and the effective deadline, sub-tasks under their parent, and tasks without a deadline listed beside it (V1, V3).
- Switching between list, table and Gantt for a single category, a subtree, Next up and Whenever, kept in the link and remembered per page (V2).

**Done when:** "University" opens as list, table and Gantt, and the Gantt chart shows the thesis chapters under the thesis, including one that hasn't started yet.

---

## M8 — Users, invitations and sharing

**Goal:** several people work in the same categories.

### M8a — Backend

- Invitations: the admin invites users with a one-time link, and they set up their own account with it (S2).
- Managing accounts: password reset links, deactivating and reactivating accounts, deleting them, and making other users admins (S2).
- Sharing categories with other users; sharing a category shares its subtree, and a sub-category can be shared on its own (S3, S4).
- Owner and editor roles; ownership handover; when a member leaves, their tasks become unassigned and ownership passes to the longest-standing member if needed (S5, S7).
- One shared order per category, editable by any editor (O3).
- Assignees: at most one per task (S6). Next up and Whenever show tasks assigned to the user, plus everything in their private categories (P9). Each member's Next up and category lists use their own settings, so a shared category can rank its tasks with a deadline differently for each member (P3, P10).
- **Up for grabs** with claiming (P11).
- Moving a task into a private category clears its assignee unless it is the owner (T16).
- Pacing warnings for unassigned shared tasks go to all members until someone claims it (F7).

**Done when:** through the API, two users share "House", reorder it and get the same order, and one claims a task from Up for grabs and it moves into their Next up.

### M8b — Frontend

- Admin pages for inviting users, managing accounts and setting the ranking weights (S2, P5).
- Accepting an invitation and setting up an account (S2).
- Sharing settings for a category: members, roles, ownership handover and leaving (S4, S5, S7).
- Assignee picker, `@name` in quick add, and an Up for grabs page with one-click claiming (S6, P11, A5).

**Done when:** the admin invites a second user from the admin page, that user sets up their account, and the same scenario as in M8a works in the browser.

---

## M9 — Recurring tasks

**Goal:** handle routines without them piling up.

### M9a — Backend

- Fixed schedules ("every Monday") and schedules relative to the last completion ("5 days after"), and skipping a single occurrence (T12).
- Each occurrence gets fresh sub-tasks and a deadline with the same offset as the original (T13).
- The next occurrence appears only after the current one is closed; on a fixed schedule it lands on the first scheduled date after both the occurrence's date and the day it was closed (T14).
- Pacing warnings for recurring tasks only at or above an effort threshold, default 4 h (F6).
- In shared categories, a completed recurring task comes back unassigned unless "keep assignee" is set (T15).
- The safety margin switch for recurring tasks (M6).
- The quick-add parser understands recurrence, e.g. "vacuum every mon #house ~30min" (A5).

**Done when:** with a faked clock, "water plants every 5 days after last time" completed on day 3 reappears on day 8, a weekly task left open for two weeks produces one occurrence, not three, a Monday task completed on the Sunday before comes back a week after that Monday, not the next day, and a shared recurring task comes back unassigned unless "keep assignee" is set.

### M9b — Frontend

- Recurrence editor for both kinds of schedules, showing when the next occurrence will appear (T12).
- Skipping the current occurrence with one click (T12).
- The quick-add box shows the recurrence it understood (A5).
- The "keep assignee" switch on recurring tasks in shared categories (T15).
- The safety margin switch for recurring tasks in the margin settings (M6).

**Done when:** a user quick-adds "vacuum every mon #house ~30min", sees its schedule, skips one occurrence and sees the next one land a week later.

---

## M10 — Reminders and notifications

**Goal:** the app reaches out at the right time, without nagging.

### M10a — Backend

- In the Cot fork: queued background tasks with a database backend, an in-process worker with retries, and queueing inside the change's transaction, and scheduled tasks that run at a fixed interval (STACK.md 2.4).
- Reminders for due dates, recurring tasks and pacing (N1), including the pacing warnings from F5, F6 and F7.
- Frequency rises as slack shrinks and stays quiet while the user is on track (N2).
- Digests and quiet hours (N3).
- Missed soft deadlines move forward by their window; missed hard deadlines get more insistent reminders (N4).
- Per-member notification choices and muting for each shared category (N5).
- Delivery to an in-app notification feed and as push notifications in desktop browsers, to the browser the user last turned push on in. Push to phones comes with the PWA in M11.

**Done when:** with a faked clock, a user with quiet hours from 22:00 gets one morning digest that includes a pacing warning and a task assigned to them the evening before, a muted shared category produces nothing, and a missed "sometime this week" deadline moves to the next week.

### M10b — Frontend

- Notification feed in the app with digests and reminders.
- Push notifications in desktop browsers, including asking for permission.
- Notification settings: quiet hours, digests, and per-category choices and muting (N3, N5).

**Done when:** the morning digest from M10a shows up as a desktop browser notification and in the app's notification feed.

---

## M11 — PWA and phone push

**Goal:** install eventually on the phone and get notified there.

### M11a — Backend

- Push subscriptions per device, so notifications reach every device a user has turned them on for (A4).

**Done when:** a test notification reaches every registered device of a user.

### M11b — Frontend

- Installable PWA (A4).
- Fast capture: quick-add opens straight from the installed app (A4, A5).
- Push notifications on the phone, including asking for permission (A4).

**Done when:** a user installs the app on their phone, quick-adds a task from it within a few seconds, and receives the morning digest as a phone notification.

---

## M12 — History, search and integrations

**Goal:** look back, find anything and connect other tools.

### M12a — Backend

- Audit log built on the event stream: members can read the full history of shared categories, and each user the history of their private categories and settings (H2).
- Full-text search across all visible tasks, including closed ones (H3).
- Webhooks built on the event stream (A3).

**Done when:** through the API, a member reads a shared category's history and sees who completed what, a search finds a task rejected months ago, and a webhook receives an event when a task is created.

### M12b — Frontend

- History view for categories and settings (H2).
- Search across all visible tasks, closed ones included (H3).
- Managing webhooks (A3).

**Done when:** the same scenario as in M12a works in the browser, with the webhook set up from the UI.

---

## Not scheduled yet

- Dependencies between tasks: "blocked by" across categories, circular dependencies rejected, blocked tasks dimmed in Next up and Whenever (T10), arrows between them in the Gantt chart (V3), the unblock-or-keep-blocked question when a blocking task is rejected or deleted (K5, K6), the opaque "blocked by a private task of <owner>" label for blocking tasks the viewer can't see (T11), the "tasks unblocked" part of the rankings (P3, P7, P8), and the "this task was unblocked" notice (N1). The ranking already has an unblocking weight, which counts nothing until then.

---

## Requirement coverage

| Area | Milestones |
|---|---|
| Categories C1–C5 | C1–C3: M1 · C4: M3, M4 · C5: M4 |
| Tasks T1–T16 | T1–T5, T8, T9: M2 (hard deadlines M1) · T6, T7: M5 · T10, T11: not scheduled yet · T12–T15: M9 · T16: M1, M5, M8 |
| Closing K1–K7 | K1, K4, K7: M1 · K2, K3: M5 · K5: not scheduled yet · K6: M1, M5 (blocking tasks: not scheduled yet) |
| Ordering O1–O4 | O1, O2, O4: M3 · O3: M8 |
| Views V1–V3 | V1: M1, M7 · V2: M4, M7 · V3: M7 (dependencies: not scheduled yet) |
| Prioritization P1–P13 | P1–P8, P10, P12, P13: M4 (unblocking: not scheduled yet) · P9: M4, M8 · P11: M8 |
| Free time and pacing F1–F7 | F1–F3: M4 · F4, F5: M6, M10 · F6: M9, M10 · F7: M8, M10 |
| Safety margin M1–M8 | M6 (recurring-task switch: M9) |
| Notifications N1–N5 | M10 (the unblocked notice: not scheduled yet) |
| Users and sharing S1–S8 | S1, S8: M1 · S2: M1 (creating users), M4 (weights), M8 (invitations, managing accounts, admin UI) · S3–S7: M8 |
| History and search H1–H3 | H1: M1 · H2, H3: M12 |
| Platform A1–A5 | A1: M0, M1 · A2: every milestone · A3: M12 · A4: M1, M11 · A5: M2, M9, M11 |
