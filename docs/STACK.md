# eventually — tech stack

What eventually is built with, and why. Requirement IDs (A1, H1, …) refer to [REQUIREMENTS.md](REQUIREMENTS.md), milestones (M0, M10, …) to [MILESTONES.md](MILESTONES.md).

---

## 1. Overview

eventually is one binary that serves both the API and the web app, keeps everything in one SQLite file, and runs as one container (A1).

- **Backend:** [Cot](https://cot.rs/) 0.8, which is built on hyper 1, Tower and sqlx 0.9. eventually uses a fork of Cot that adds the features it needs; they are offered upstream later (section 6).
- **Frontend:** a [Leptos](https://leptos.dev/) 0.8 app rendered in the browser, embedded in the binary.
- **Domain rules** (ranking, pacing, margin, recurrence, effort, quick-add) live in a plain Rust crate that knows nothing about Cot, Leptos or the database.

```
browser: Leptos app + service worker
   │  JSON over HTTP, the same public API every client uses (A2)
   ▼
eventually binary (Cot)
   ├─ API handlers ──► eventually-core: ranking, pacing, margin, recurrence, quick-add
   ├─ jobs (Cot background tasks): reminders, digests, webhooks, push, backups
   └─ SQLite file: data, events, jobs, sessions, full-text index
```

### Workspace

| Crate | Path | Contents |
|---|---|---|
| `eventually-core` | `crates/core` | Domain rules as pure functions over plain data and a clock. No I/O. |
| `eventually-api` | `crates/api` | Request and response types of the public API, shared by the server and the web app. |
| `eventually` | `crates/server` | The Cot project: models, migrations, handlers, auth, events, jobs, CLI tasks. Builds the binary. |
| `eventually-web` | `crates/web` | The Leptos app, built with Trunk. |

---

## 2. Backend

### 2.1 Framework: Cot

Cot provides the parts every feature needs: an ORM with auto-generated migrations that run at startup, database-backed sessions and users, OpenAPI generated from the handlers, CLI tasks, and a test client with throwaway test databases. It runs on hyper, Tower and sqlx, so the Tower and sqlx ecosystems stay available.

When eventually needs something Cot doesn't have, it is added to the Cot fork as a general Cot feature (section 6). eventually itself contains no workarounds for missing Cot features.

- Features used: `db`, `sqlite`, `json`, `openapi`, `swagger-ui`.
- The **admin panel** is registered only in the development config. Its writes go straight to the models, bypassing the domain rules, the access checks and the event stream (H1, A2). The admin pages in M8b are Leptos pages on the API like every other page.
- **Forms and templates** are not used; the UI is the Leptos app.

### 2.2 Database: SQLite

- One SQLite file in the data volume, with SQLite bundled into the binary (FTS5 included). WAL mode, `synchronous = NORMAL`, the busy timeout and `BEGIN IMMEDIATE` transactions are set in Cot's database config (6). Immediate transactions take the write lock when they begin, so a transaction that reads and then writes waits for a concurrent one instead of failing with "database is locked".
- Models are Cot `#[model]` structs. Migrations are generated with `cot migration make` and applied by Cot at startup, which is the upgrade path for self-hosters (A1).
- Queries the ORM can't express go through `raw_with` / `raw_as_with`: recursive CTEs over the category and sub-task trees (C3, C5, T6), time spent summed from check-ins for a whole list (T5), and full-text search (H3). They live in one module, and each one has a test against a real SQLite database, because raw SQL is checked only at runtime.
- Every write is one transaction (`Database::begin()`) that contains the change, its event (2.3) and any jobs it queues (2.4).
- Full-text search is an FTS5 index over the tasks' titles, with the `unicode61` tokenizer, so case and accents don't matter. It is an external-content table kept up to date by triggers on the task table, so it changes in the same transaction as the tasks it indexes, never needs a separate rebuild, and is joined against the categories the user can see (H3). A search looks for every word typed, the last one also as the start of a longer word, and lists open tasks first, newest first, then closed ones, the most recently closed first.
- Backups: a nightly job writes a consistent copy with `VACUUM INTO` and keeps the last few; `eventually backup` does the same on demand; and a hook that runs before Cot applies migrations (6) writes one more copy, so a failed upgrade can be rolled back (A1).

### 2.3 Events

- An `events` table records every change: actor, action, entity, before and after as JSON, and time. Each row is written in the same transaction as the change (H1).
- Each event also says where it happened: the category, which for a task is the one it is in after the change, the category a task moved from, or the user whose settings or account changed. These decide who reads the change in the history (H2): a user reads the changes in the categories they can see now, whenever they were made, and those to their own settings; an admin reads everything. Where a change names a category the reader can't see, such as the private one a task was moved from, the history shows `null` instead. Digests going out and being read aren't part of the history.
- The history reads the events directly (H2). Webhooks and notifications follow them in order through a stored cursor. The cursor advances in the same transaction as the jobs it creates, so no change is skipped or picked up twice (A3, N1).

### 2.4 Background jobs

Jobs are Cot background tasks, added in the fork (6). This document calls them jobs to keep them apart from eventually's tasks. There are two kinds, behind one backend trait in Cot.

- **Scheduled jobs** run at given times in the server process: the nightly backup (M1a), and later the reminder sweep, digests (N3) and missed soft deadlines (N4). Their due times are checked against the project's clock (2.5), so tests advance a fake clock and run what is due.
- **Queued jobs** are follow-up work caused by a change: webhook and push delivery, and notifications (M10). They use Cot's database backend, a table in the project database with kind, payload, due time, attempts and last error. A job is queued through the same transaction as the change that causes it, so a change and its follow-up work commit or roll back together. Cot's in-process worker claims due jobs and retries failures with backoff. They come in M10, the first milestone that needs them.
- Reminders and digests are tested end to end the same way: the test advances the fake clock and runs the jobs that are due (M10).
- apalis is not used: it needs its own sqlx pool, because Cot doesn't expose its own, so jobs couldn't be queued in the change's transaction, and its scheduler runs on the real clock.

### 2.5 Time and the clock

- [jiff](https://docs.rs/jiff) 0.2 throughout `eventually-core`: `civil::Date` for deadlines and start dates (T9, T8), `TimeZone` per user (S8), and spans for soft-deadline windows. The `tzdb-bundle-always` feature puts the time zone database into the binary.
- Models use jiff types directly as fields, through Cot's jiff support (6). In SQLite they are stored as text in the same format Cot uses for chrono values.
- A `Clock` trait in `eventually-core` has two implementations: `SystemClock` in production and `FakeClock` in tests. The server crate gives the same clock to Cot, which checks job due times against it, and to handlers through Cot's typed app state (6).

### 2.6 Users and authentication

- Users are Cot's `DatabaseUser` (username and password hash). A `Profile` model per user holds the display name, the time zone and the hour their day ends, the admin and active flags and all personal settings. `eventually_core::Days` is the one rule for which day a moment counts for (S8): the server asks it for today, the day of a check-in or close and the moment to stamp an earlier day with, and the web app mirrors it in `format::date_in`.
- The project's auth backend wraps Cot's database user backend and turns away deactivated users, so their logins, sessions and tokens stop working without being deleted (S2).
- Invitations and password resets are one-time links (`AccountLink`) with a random secret, stored as its BLAKE3 hash like API tokens, that work for 7 days. Setting a new password changes the password hash, which Cot's session auth hash is derived from, so it ends every session of the user.
- Sharing (S3–S7) is a `Membership` per category and user. A category nested in another always has its parent's owner, so a category tree belongs to one owner; a user can see a category they own or are a member of, or that is nested in one they are a member of. `access::Sharing` loads the trees of the owners involved and the memberships and answers every access question in memory: a server has few categories and fewer members, so no visibility joins are needed.
- A task's assignee is a member of its category, or nobody in a shared category; in a private category it is the owner (P9). Every change that can break that (a member leaving, a category moving or changing hands, a task moving) settles the open tasks it touches in the same transaction (S7, T16).
- Browsers use Cot's session auth with the database session store and an HttpOnly cookie.
- API clients use personal API tokens sent as `Authorization: Bearer`, through token authentication added to Cot's auth (6). Cot's database user backend stores the tokens hashed.
- The session cookie is `SameSite=Strict` and the API accepts only JSON request bodies, so a request from another site can't act with the user's session. No CSRF tokens are used.
- Cot's `Auth` extractor resolves the user from either a token or a session. Every handler uses it, so access checks are the same for the web app and for other clients (A2).
- The first admin account comes from environment variables on first start, or from `eventually create-admin`, a Cot CLI task (S2).

### 2.7 API

- Handlers are registered with Cot's `api_get`, `api_post`, … under `/api/v1`. Their request and response types come from `eventually-api` and derive `schemars::JsonSchema`.
- The spec is served at `/api/openapi.json`, with Swagger UI next to it.
- The routes are grouped by area: each area is a router tagged with its name (`Router::api_tags`, from the fork (6)), and the spec lists the areas in order with a description of each. Swagger UI shows a group per area: Accounts, Categories, Tasks (with check-ins and search), Lists (with free time, margin and pacing), Statistics, History, Notifications, Webhooks, Admin and System.
- A test snapshots the spec from `Router::as_api()` with insta, so every API change shows up in review (A2).
- Errors under `/api` are JSON problem details (RFC 9457), produced by Cot's error handler.

### 2.8 Push and webhooks

- **Web push:** web-push-native 0.5 encrypts the push (RFC 8291), the VAPID token (RFC 8292) is signed with p256's ECDSA, and reqwest (with rustls) sends it from a queued job, queued in the transaction that stores the digest. Its VAPID signing would bring jwt-simple, and with it RSA, which nothing uses. The VAPID key is generated on first start and stored in the database (A4). A user has a push device for each browser they turn push on in, which the browser names from its user agent with `eventually_api::guess_device_name`; a browser is one user's device at a time. Each digest or test notification is queued once per device, so a device that fails is retried alone. A push service that answers 404 or 410 has the device removed; any other failure is retried.
- **Webhooks:** a webhook is a user's own, a category's or the server's (A3). A user's gets what they can read in the history (2.3), a category's gets that category as its current owner reads it, and the server's, which only admins set up, gets everything. Each can be narrowed to kinds of changes, and the server's also to a category or a user. A webhook gets only the changes made after it was set up, and none made while it is paused.
- Every change queues a run of the follower in its own transaction, with a key, so a run still waiting is replaced and changes made together are followed together; without any webhook, nothing is queued. The follower queues a delivery for each webhook that gets each change, as that webhook's reader reads it, and moves the cursor in the same transaction. Each delivery is a job whose body is stored, so every try sends the same bytes.
- Deliveries are signed as [Standard Webhooks](https://www.standardwebhooks.com/) sign them, so the receiver can check them with its libraries: `webhook-id`, `webhook-timestamp`, and `webhook-signature` with HMAC-SHA256 (hmac and sha2, the versions p256 already brings in). The secret is shown once, and a new one can be made. A receiver has 10 seconds to answer with a 2xx status; otherwise the delivery is tried 8 times in all, with Cot's backoff, the last try about 45 hours after the first. Each webhook keeps its last 100 finished deliveries for seeing how they went. Webhooks can go to any address, local network ones included, since that is where a self-hoster's other services are. The history keeps a webhook's name and settings, but not its URL, which can hold the receiver's token.

### 2.9 Domain rules: `eventually-core`

- Covers effort and progress (T1–T6), recurrence (T12–T15), relative ordering (O1–O4), ranking with explanations (P1–P13), free time and pacing (F1–F7), and the safety margin (M1–M8).
- The quick-add parser uses winnow 1.0, with jiff's friendly duration format for effort such as `~30min` (A5). `POST /api/v1/tasks/parse` only reads a line and returns the task it understood, with relative dates counted in the user's time zone; the client then creates it with `POST /api/v1/tasks`, so the UI can show what it understood before saving. The web app asks for the preview once typing pauses for 250 ms and drops answers to older text; Enter parses the line again before creating the task, so what is saved is what the server reads at that moment.
- Effort is kept in whole minutes and converted to the hours of the API at the edge, so sums of check-ins don't drift (T1). A check-in remembers how much it took off the remaining effort, so undoing the latest one gives exactly that back (T5).
- A user's timer (T5) is one row per user: the task, when it was started, the seconds of the spells before a pause and when the running spell began, so it is written only when it starts, pauses, resumes or ends, and reads the same from every device (`eventually_core::timer`). `GET /api/v1/me/timer` returns what it has measured at that moment, which the web app counts on from in the browser. The check-in that logs it says `ends_timer`, which removes the timer in the same transaction and is refused when the timer isn't on the task, so the same time isn't logged twice from two devices. Closing a task pauses the timers on it, anyone's, when it is completed and removes them when it is rejected or skipped. Timers aren't changes to tasks, so they aren't in the history.
- A soft deadline is stored as its last day, the day urgency and pacing use, together with its window; the window's first day is derived from them (T9).
- The manual order uses fractional index keys: base-62 strings compared as plain strings, so a task placed between two others gets a key between theirs and no other task is renumbered. Tied tasks share a key, and ranks are counted from the keys when a task is read (O1, O2). A task that gets a deadline, moves to another category or gets another parent loses its key, and Unranked lists tasks by when they last went into it (O4).
- A sub-task is a task with a link to its parent, always in the parent's category (T7). A parent's estimate, remaining effort and time spent are rolled up from its sub-tasks when it is read, never stored (T6), and the order of sub-tasks is kept among the sub-tasks of each parent, with the same keys as a category's order. Closing or deleting a parent together with its sub-tasks goes from the deepest up, with an event for each task (K2, K3).
- Free time is a usual week in minutes per weekday, kept with how it was set (every day, weekdays and weekend, per weekday), and date overrides that can't overlap (F1, F2).
- Deadline pressure is the remaining effort divided by the free minutes from today, or the start date if it's later, through the due date. Without free time (a shared category, or a user who hasn't set it) it is the hours a day the remaining effort needs over the calendar days left (P1, P3). The score multiplies pressure by the `deadline_pressure` weight and, for a hard deadline, by `hard_deadline`, and adds `unblocking` for each task unblocked (P2, P4). Overdue tasks rank first, then those with effort left and no free time before the deadline, then the rest by score, and unestimated ones last by due date. The admin's weights are one row in the database, with defaults while none is stored (P5).
- Whenever merges the categories' lists of tasks without a deadline by repeatedly taking the best of the tasks next in line in each category, so every category keeps its order: first the ordered tasks, by tasks unblocked, then rank, then the category's place in the category tree, and then the Unranked ones the same way, the longest waiting first (P8). A parent category's merged list (C5) uses the same merge.
- A list ranks only its top-level tasks. A parent is ranked by its own deadline or by its most pressing open sub-task's, whichever ranks it higher, so a parent without a deadline is in the deadline section while a sub-task has one. Each task is followed by its sub-tasks, ordered among their siblings the way a category's list is. A filter such as "I have 15 minutes" applies to every task on its own, and a sub-task whose parent doesn't pass it is ranked as a top-level task.
- The safety margin is a table of ranges of remaining effort in minutes, each with a percentage, stored per user (M1, M2). Its share of a task's remaining effort is counted back from the due date through the user's free time for each day, rounded to the nearest whole day, and never further back than today. Without free time or an estimate there is no margin. Whether it applies in a category comes from the user's own switches on it and its parent categories, nearest first, and soft deadlines have a switch of their own on the profile (M5, M6). The effective deadline is computed when a task is read, like everything personal, and replaces the due date in the reader's urgency and pacing; the real one is always sent next to it (M7, M8).
- A task's pacing is its remaining effort over the days from today, or its start date, through its effective deadline, compared with the free time in them (F4). All tasks together are paced by the tightest stretch: for each upcoming effective deadline, the remaining effort of everything due by then against the free time until then. Each task with a deadline of its own counts there with its remaining effort apart from that of its sub-tasks with their own deadlines, so nothing counts twice. A task is tight or over from the user's limits, kept on their profile, and stalled when it is big, has started and had nothing logged on it or its sub-tasks for their number of days (F5). `GET /api/v1/me/pacing` returns the summary and the nudges, which the digests send (N1), and the next 14 days for Next up's profile: each task's remaining effort spread over the days from today, or its start date, through its effective deadline, in proportion to the free time on each. `GET /api/v1/me/pacing/days?from&to` returns the same days for any range, past ones with the time the user logged, as far as there is anything to show, with the first and last such day, so the chart can fetch more as it scrolls. A check-in stores its author, and the time logged today comes off today's free time in the plan and the stretches, but not in deadline pressure or the margin (F10).
- Reminders and notices go out together in a morning and an evening digest at times each user sets, and nothing goes out on its own (N3). A sweep runs every minute: it moves missed soft deadlines forward by their window, in the time zone of the task's assignee or else its category's owner, each as a `task.deadline_moved` change of the server's (N4); it turns the events since its stored cursor into notices waiting for the people they concern, filtered by each member's choices for the shared category, inherited from the category above it (N5); and it sends each user the latest digest that is due since their last one, unless it falls in their quiet hours. A digest holds the waiting notices and the reminders due by their cadence: due soon, overdue, tight, over and stalled, each with how often it comes back (every digest, daily, every three days, weekly, never), tracked per user, task and kind by the day it last went out; on track there are none (N2). The cadences, digest times and quiet hours are pure functions in `eventually_core::notifications`. A notice is stored as its API JSON, so the feed shows a task as it was then.
- The table and Gantt views use the same list endpoints as the list view, with `upcoming=true` to bring in the open tasks whose start date is still to come, in their places among the others (T8, V1–V3). Each task carries what the views draw: its start date or creation date, its real and effective deadlines, and its parent.
- Every list returns, with each task, why it is where it is as structured data (the urgency with its numbers, or the rank), and the web app words it (P6).
- Everything is pure functions over plain data and the clock. Tests use proptest for invariants (e.g. remaining effort never goes below zero, a parent's remaining effort is never less than its open sub-tasks' sum) and insta snapshots for ranking explanations (P6).

---

## 3. Frontend

### 3.1 Leptos

- Leptos 0.8 with `leptos_router`, rendered in the browser and built with Trunk 0.22. `crates/web/.cargo/config.toml` builds the wasm with `--cfg erase_components`, so Leptos erases the types of the views components return instead of generating its rendering code for each: the wasm is about 18% smaller.
- No server-side rendering. Leptos SSR integrates with a plain Axum router, which Cot doesn't expose, and server functions would add a second API next to the documented one (A2). The browser-rendered app is also the shell the service worker caches (A4).
- The app talks to the server only through the public API, using the same `eventually-api` types (compiled without schemars) and gloo-net for requests.
- UI strings live in `crates/web/locales/<locale>.json` and are loaded with leptos_i18n 0.6, whose build script generates typed keys, so a missing key or interpolation value is a compile error. Translations use plural forms (`_one`, `_other`) and inline markup such as `<b>`. Dates are formatted by the browser's `Intl` in the locale named by the `date_locale` key.
- Reordering and ties are dragged with pointer events, which work with a mouse, a pen and touch alike, unlike HTML5 drag and drop (O2). The app captures the pointer on the grip, finds what is under it with `elementFromPoint` and scrolls near the window's edges itself, through web-sys, so dragging needs no library. Every drag maps to one `POST /api/v1/tasks/{id}/place`, and the same moves are offered as actions in the selected task's note for anyone who can't or won't drag.
- A task's description is rendered in the browser with pulldown-cmark 0.13 and its GitHub options (T17). The events are filtered on the way to HTML instead of running a sanitiser over it: HTML typed into it becomes text, a link keeps only an http, https or mailto address or one within the app, an image only an http or https one, and web addresses written out are linked. Links to web addresses get `target="_blank"` and `rel="noopener noreferrer"`.
- Service worker registration, the notification permission and the push subscription are a handful of browser calls, made through web-sys and wasm-bindgen-futures without a library (A4).
- The Gantt chart is a Leptos component that draws SVG: bars from start to deadline and dependency arrows (V3).
- Styling is plain CSS with no preprocessor. Design tokens (colours, spacing, type scale) are custom properties on `:root`, used by the components and the Gantt SVG alike. Stylesheets use native nesting and cascade layers.
- Each component has its own stylesheet, and its class names start with the component's name. Trunk writes each stylesheet into the page through `rel="inline"`, so the page draws without waiting on forty requests, and minifies it in release builds (`build.minify = "on_release"`). Only `fonts.css` stays a file of its own (`rel="css"`), because its font addresses are relative to it.
- The PWA parts are a hand-written `sw.js` and `manifest.webmanifest`. The worker is the only JavaScript (A4). It builds a notification's text from the pushed `PushMessage`, so its few English words are outside the locale files.
- The worker keeps the app shell in a cache: the page, the files it names and the fonts its styles load. A page load waits two seconds at most on the network before the kept page is used, so the app opens on a bad connection and with none. Trunk names its files by their content, so a kept file is served without asking the network, and files of older builds are dropped whenever a newer page arrives. The API is never cached: without a connection the app says so instead of showing old data.
- The manifest names `/` as the start and the scope, opens the app standalone, and has one shortcut, "Add a task", to `/add`. The icon is drawn from the font by `e2e/scripts/icons.mjs` into `crates/web/icons`, and one drawing serves as both the plain and the maskable icon. The browser's `beforeinstallprompt` is kept from the start, so Settings and Next up can offer to install when the user asks; Safari on an iPhone has no such event, and gets the steps instead.

### 3.2 Serving the app

- Trunk builds into `crates/server/static/web` with `public_url = "/static/web/"`. The server embeds that directory at compile time through `static_files!("web")` with directory support (6), so Cot serves the files with its cache headers. The server compresses its responses with Brotli or gzip, whichever the browser takes (`tower-http`'s `CompressionLayer`, registered as Cot middleware), leaving out images and fonts; the wasm goes from about 4.1 MB to 1.2 MB. Each static file carries a weak `ETag` from its content and the page one from its own, so once the 24-hour cache time has passed, a browser that still has a file gets `304 Not Modified` instead of the file again. The server crate's build script tells Cargo to rebuild when the directory changes, because Cargo can't see files added to or removed from an embedded directory on its own.
- `index.html` is served at `/` and by a `/{*path}` route, so reloading on a client-side route returns the app. `/api` routes are not affected by that route.
- During development, `trunk serve` proxies `/api` to the Cot dev server, and bacon rebuilds the backend.
- Trunk copies `sw.js` next to the app, and the server answers `/sw.js` with it, without caching, because a service worker only controls the pages under its own path. The manifest and the icons are ordinary static files under `/static/web/`.

---

## 4. Packaging and operations

- One statically linked binary per target (`x86_64` and `aarch64`, musl) that contains backend and frontend.
- The container image is based on `gcr.io/distroless/static`, which provides the CA certificates needed for push and webhooks. It has one volume, `/data`, for the database and backups.
- Configuration comes from `EVENTUALLY_*` environment variables: data directory, secret key, public URL and the first admin account. `Project::config()` builds Cot's config from them, so the container needs no config file. The secret key and the admin's password can come from files instead (`EVENTUALLY_SECRET_KEY_FILE`, `EVENTUALLY_ADMIN_PASSWORD_FILE`), for Docker secrets and systemd credentials. `config/dev.toml` is for development.
- Logs go to stdout through tracing.
- The image is built by a multi-stage Dockerfile with cargo-chef; its `binary` target exports only the static binary. `flake.nix` provides the dev shell: the Rust toolchain with the wasm target, Trunk, wasm-bindgen-cli and cot-cli built from the same fork commit as the `cot` dependency (6.2).
- The flake also packages eventually (`nix/package.nix`, which runs Trunk and then Cargo, fetching the Cot fork by the commit in `Cargo.lock`) and has a NixOS module (`nix/module.nix`) that runs it as a sandboxed systemd service with a dynamic user, the secrets passed as systemd credentials.
- A version tag publishes the image for amd64 and arm64 to the GitHub container registry, and a GitHub release with the static binaries (`.github/workflows/release.yml`). `deploy/` has a systemd unit for the binary and a Compose file with Caddy for HTTPS; [DEPLOYMENT.md](DEPLOYMENT.md) is the guide for self-hosters.

---

## 5. Testing and CI

- **`eventually-core`:** unit tests, proptest and insta snapshots.
- **Server:** API tests with Cot's `TestDatabase::new_sqlite()` and test client, and a `FakeClock`. Each milestone's backend "done when" scenario is one of these tests.
- **Raw SQL:** each query in the raw SQL module has its own test against a real database.
- **Frontend:** Playwright runs the frontend "done when" scenarios at desktop and phone viewport sizes. It is the only tool outside the Rust toolchain, and it is used only in development and CI.
- **CI:** rustfmt, clippy, cargo-nextest, cargo-deny, the Trunk build, the OpenAPI snapshot, a container smoke test that starts the image and loads `/api/v1/health` and `/`, and `nix flake check`, which builds the Nix package and runs a NixOS VM test of the module (`nix/test.nix`).

---

## 6. Cot fork

eventually depends on a fork of [cot-rs/cot](https://github.com/cot-rs/cot). Everything eventually needs from Cot that Cot doesn't have yet is built in the fork as a general Cot feature, and offered upstream once it has proven itself in eventually. Nothing specific to eventually goes into the fork.

### 6.1 Branches

- `master` follows upstream `master`.
- Each addition is a topic branch based on upstream `master`, written the way an upstream pull request would be: with docs, tests and Cot's commit conventions (Conventional Commits, which Cot's changelog is generated from).
- `eventually` is the integration branch: upstream `master` plus every topic branch that isn't merged upstream yet. It is rebuilt from the topic branches whenever upstream moves or a topic branch changes.
- Once an addition is merged upstream, its topic branch is deleted and the integration branch gets the change from `master`.

### 6.2 How eventually uses the fork

- `Cargo.toml` keeps the normal `cot = "0.8"` dependency and redirects it with `[patch.crates-io]` to the fork's `eventually` branch. `Cargo.lock` pins the exact commit, so builds are reproducible and moving to a newer fork commit is an explicit `cargo update -p cot`.
- To work on both at once, a git-ignored `.cargo/config.toml` patches `cot` to a local checkout of the fork. Cargo prefers a patch from the config file over the one in `Cargo.toml`.
- The dev shell builds cot-cli from the same fork commit, so `cot migration make` generates migrations for the same ORM the server uses.
- Once a Cot release contains every addition, the patch is removed and eventually uses Cot from crates.io.

### 6.3 Additions

| Addition | Upstream | Used for | Needed in |
|---|---|---|---|
| Typed app state that handlers can extract | new issue | the clock (2.5), later the VAPID keys (2.8) | M0 |
| Directories in `static_files!` | [#480](https://github.com/cot-rs/cot/issues/480) | serving the Trunk build (3.2) | M0 |
| SQLite connection options in the database config: journal mode, `synchronous`, busy timeout | new issue | WAL mode (2.2) | M1a |
| jiff field types | [#699](https://github.com/cot-rs/cot/pull/699), taken as is | dates and timestamps in models (2.5) | M1a |
| Token authentication next to sessions, with hashed tokens in the database user backend | new issue | personal API tokens (2.6) | M1a |
| Scheduled background tasks: running tasks at given times against a replaceable clock, behind a backend trait | [#302](https://github.com/cot-rs/cot/issues/302) | scheduled jobs (2.4) | M1a |
| Queued background tasks: a database backend, an in-process worker with retries, and queueing inside a transaction | [#302](https://github.com/cot-rs/cot/issues/302) | queued jobs (2.4) | M10 |
| Scheduled tasks that run at a fixed interval | [#302](https://github.com/cot-rs/cot/issues/302) | the reminder sweep every minute (2.9) | M10 |
| A hook that runs before migrations are applied | new issue | the backup before an upgrade (2.2) | M1a |
| The test client starts the project like running it does (migrations, then each app's `init`) and gives tests its context | new issue | API tests against a migrated database (5) | M1a |
| cot-cli expands glob patterns in workspace members | new issue | `cot migration make` in this workspace, whose members are `crates/*` | M1a |
| cot-cli doesn't see a change in fields that have a constant as a generic argument | new issue | `cot migration make` with fields such as `LimitedString<MAX_LENGTH>` | M1a |
| cot-cli removes a model again in every migration after the one that removed it | new issue | `cot migration make` after a model is removed, such as push subscriptions becoming push devices | M11a |
| cot-cli sees a field whose type a migration writes over several lines as changed, and panics | new issue | `cot migration make` after a migration with long field types, such as `LimitedString<{ crate::models::MAX_WEBHOOK_STATE_LENGTH }>` | M12a |
| SQLite transactions that take the write lock when they begin (`transaction_behavior = "immediate"`) | new issue | concurrent requests that read and then write, such as two logins at once (2.2) | M1b |
| Default values for model fields (`#[model(default = ...)]`), so a migration can add a non-nullable field to a table that has rows | new issue | the Quick wins settings on the profile | M4a |
| OpenAPI tags on API routes (`ApiMethodRouter::tags`) and on routers (`Router::api_tags`), kept when routers mounted at the same path are merged | new issue | Swagger UI grouped by area (2.7) | TASKS #22 |
| Middleware whose response bodies report boxed errors (`Box<dyn Error + Send + Sync>`), such as `tower-http`'s | new issue | compressing responses (3.2) | UI audit |
| Static files with a weak `ETag`, answering a matching `If-None-Match` with `304 Not Modified` | new issue | cheap revalidation of the Trunk build (3.2) | UI audit |

Anything else found missing later is added the same way.

### 6.4 Upstreaming

- Background tasks follow the direction in #302: a backend trait, so external queues such as RabbitMQ can come later. Scheduled tasks with an in-memory backend come first, the database backend and the in-process worker for queued tasks after them. Cleaning up expired sessions ([#577](https://github.com/cot-rs/cot/issues/577)) can be their first user in Cot itself.
- Everything offered upstream follows Cot's [AI policy](https://github.com/cot-rs/cot/blob/master/AI_POLICY.md): the person submitting it understands and stands behind every line, and issues labelled `good first issue` are not done by agents.

---

## 7. Not chosen

| Option | Why not |
|---|---|
| Axum and sqlx without a framework | Compile-time-checked SQL and full control, but sessions, users, migrations, OpenAPI wiring and test databases would all be glue code to write and maintain. |
| Dioxus | Its strength is one UI for web, desktop and mobile, which A4 rules out. Leptos ships less wasm and updates the page more precisely, which matters for a PWA on a phone. |
| Leptos SSR and server functions | See 3.1. |
| PostgreSQL | A second container to run, back up and upgrade (A1). |
| Turso (SQLite rewritten in Rust) | Still in beta. |
| Tantivy | A second index to keep in sync with the database. FTS5 stays in the same transaction and can be joined against visibility. |
| apalis | See 2.4. |
| Tailwind CSS | Styles become long class lists in the markup, and it adds a build tool. Plain CSS now has nesting, custom properties and layers built in. |
| Sass | Another build tool, for partials and mixins that plain CSS mostly covers now. |
| Scoped CSS crates (turf, stylers) | A proc macro in the web crate for scoping that a naming convention gives as well. stylers is no longer maintained. |
