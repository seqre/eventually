# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Stack

Decided in [docs/STACK.md](docs/STACK.md): a Leptos 0.8 app rendered in the browser (no SSR), styled with plain CSS (design tokens as custom properties), built by Trunk and embedded in the Cot binary. The only JavaScript is a hand-written service worker and the web manifest. Charts such as the Gantt view are Leptos components that draw SVG.

## Users

The primary users are the author and the people they share a self-hosted server with: housemates, a partner, friends. The admin who runs the server is technical; some members are not, and have to get by without knowing anything about self-hosting or the API.

Typical work mixes personal and shared life: university courses and a thesis next to shared house chores and rent. Each person's job is the same: know what to work on next, spread big jobs over time instead of leaving them for the night before, and split shared chores without arguing about whose turn it is.

## Product Purpose

eventually is a self-hosted, multi-user task manager that knows how big a task is, when it is due and how it compares to the tasks around it, and uses that to tell each person what to work on next. It succeeds when big jobs get started early enough to finish without a crunch, and when nobody has to maintain priority labels to get a useful list.

The full requirements are in [docs/REQUIREMENTS.md](docs/REQUIREMENTS.md), and the order they are built in is in [docs/MILESTONES.md](docs/MILESTONES.md).

## Positioning

No other task manager combines these, and none offers the first two at all:

- **Relative ordering instead of priority levels.** Tasks without a deadline form one ordered list with ties ("A matters more than B, C is about as important as D"). There are no P1–P4 or low/medium/high levels anywhere.
- **Effort-aware pacing.** eventually notices that a 40-hour job is due in three weeks, that you have about two free hours a day and that you haven't started, and ranks and nudges accordingly. A personal safety margin moves each person's effective deadlines earlier.
- **Self-hosted, multi-user and effort-aware together.** Shared categories with one shared order, while every ranking, effective deadline and pacing figure is computed for the person viewing it.

The closest existing apps and why they don't fit are listed in REQUIREMENTS.md section 5.

## Operating Context

- **The phone is for doing.** Short sessions: glance at Next up, tap "worked on it", claim a task from Up for grabs, quick-add a task with `#category` and `~30min` syntax, react to a push notification or a morning digest. Installed as a PWA; quick-add opens straight from the installed app and should take a few seconds.
- **The desktop is for planning.** Longer sessions: dragging tasks into order and tying them, reviewing pacing, reading "why is this on top?" explanations, switching between list, table and Gantt views, managing categories, sharing and settings (free time, safety margin, notifications).
- **Shared with people you live with.** A shared category such as House has one order that every member sees and edits, but each member's Next up and deadline ranking follow their own settings, so the same task can rank differently for two people.
- **Run by one person for the others.** The admin deploys one container, invites the others and sets the global ranking weights. Members never deal with the server.

## Capabilities and Constraints

- **Terminology is fixed** by the concepts table in REQUIREMENTS.md section 2 and is used as written in the UI: Task, Sub-task, Category, Inbox, Unranked, Effort, Remaining effort, Time spent, Start date, Hard deadline, Soft deadline, Effective deadline, Completed, Rejected, Free time, Safety margin, Next up, Whenever, Up for grabs, Quick wins, "worked on it" check-in.
- **No priority levels**, ever. Order among tasks without a deadline comes only from position and ties; tasks with a deadline are ranked by deadline pressure and how many tasks they unblock.
- **Rankings are per viewer.** Nothing in the UI may imply that a ranking, urgency or effective deadline is the same for everyone. The real deadline is always shown next to the effective one (M8).
- **Every ranking can explain itself** (P6), and pacing states its numbers: hours left, days left, hours per day needed, free time.
- **Effort** is entered and shown as 5, 15 or 30 minutes, or hours from 1 h upwards. Unestimated tasks are clearly marked and left out of pacing and Quick wins.
- **Blocked tasks** are dimmed or hidden in Next up and Whenever. A blocker in a category the viewer can't see appears only as "blocked by a private task of <owner>".
- **Every UI action exists in the API** (A2). The UI never holds logic the API doesn't expose.
- **No separate mobile app.** Every screen works on a phone and in a desktop browser from the first milestone on.
- **English at launch, translatable later.** All UI strings live outside the code and are ready for translation; layouts must hold up with longer strings and other date and number formats.
- **The UI is built in stages**, one frontend step per milestone (M1b to M12b), so early screens must leave room for features that arrive later (sub-tasks, dependencies, pacing, sharing, notifications).
- **Undecided:** everything in REQUIREMENTS.md section 4 (ideas for later), including a keyboard-first desktop UI, a kanban view and offline use.

## Brand Commitments

- **Name:** "eventually", always lowercase, including at the start of a sentence.
- **Voice: dry, a little wry.** Light humor throughout, never guilt-tripping. The facts come first and the humor is added to them, never in place of them. The humor eases off as the stakes rise: hard deadlines are stated straight. The app stays quiet while someone is on track (N2) and never nags. Confirmed examples:
  - Behind on pace: "Thesis: 40 h left, 7 days, 2 free hours a day. You can see where this is going."
  - Stalled task: "The thesis has been sitting there for 10 days. 'eventually' is a name, not a plan."
  - On track: "Everything's on schedule. Carry on."
  - Missed soft deadline: "'Clean the garage' slid to next week. Garages do that."
  - Missed hard deadline: "Rent was due yesterday. This one doesn't slide."
  - Nothing due: "Nothing due. Rare. Enjoy it."
  - Why is this on top: "40 h of work, 7 days, 2 h a day free. The math isn't great. It also blocks 2 other things."
- **No logo or visual identity exists yet.**

## Evidence on Hand

- The requirements, milestones and stack documents in `docs/`.
- No users, testimonials, screenshots, usage numbers, logos or press exist. Future work must not invent any of them.

## Product Principles

1. **Comparisons, not levels.** People say "this matters more than that", and the UI lets them say exactly that and nothing coarser.
2. **Show the math.** Every ranking, nudge and pacing figure shows its numbers and its reason. The app is trusted because it can explain itself.
3. **Quiet until it matters.** Silence while on track; attention grows only as slack shrinks.
4. **Your view is yours.** Shared work, personal priorities: each person sees their own ranking, effective deadlines and pacing, with the real deadline always visible.
5. **Seconds on the phone, depth at the desk.** Capture, check-in and "what's next" take seconds on a phone; ordering, pacing and planning get room to breathe on a desktop.

## Accessibility & Inclusion

- WCAG 2.2 AA as the baseline. No specific needs are known among current users.
- Drag-to-reorder and drop-to-tie need a single-pointer alternative that doesn't involve dragging (WCAG 2.2 SC 2.5.7), and must work with a keyboard and a screen reader.
- States such as hard vs. soft deadline, blocked, unestimated and effective vs. real deadline must not be told apart by color alone.
- Motion respects `prefers-reduced-motion`.
