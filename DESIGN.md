---
name: eventually
description: A self-hosted task manager that reads the next 14 days as terrain, hours needed against free time, above a plain results sheet.
colors:
  paper: "#fbfbf8"
  paper-raised: "#ffffff"
  ink: "#17181b"
  ink-2: "#55585e"
  rule: "#dfe0da"
  field-edge: "#85888e"
  load: "#d9dad5"
  logged: "#82858b"
  pink: "#d6336c"
  pink-ink: "#a3214f"
  pink-soft: "#efb3c8"
  pink-wash: "#fbe9ef"
  cat-university: "#3b5bdb"
  cat-house: "#b4541a"
  cat-personal: "#2f6f4f"
  cat-inbox: "#8a8d93"
typography:
  display:
    fontFamily: "Encode Sans, system-ui, sans-serif"
    fontSize: "40px"
    fontWeight: 800
    lineHeight: 1
    letterSpacing: "0.005em"
    fontVariation: "'wdth' 75"
  headline:
    fontFamily: "Encode Sans, system-ui, sans-serif"
    fontSize: "24px"
    fontWeight: 750
    lineHeight: 1.1
    fontFeature: "'tnum'"
    fontVariation: "'wdth' 80"
  title:
    fontFamily: "Encode Sans, system-ui, sans-serif"
    fontSize: "15px"
    fontWeight: 600
    lineHeight: 1.45
    fontFeature: "'tnum'"
  body:
    fontFamily: "Encode Sans, system-ui, sans-serif"
    fontSize: "15px"
    fontWeight: 400
    lineHeight: 1.45
    fontFeature: "'tnum'"
  body-small:
    fontFamily: "Encode Sans, system-ui, sans-serif"
    fontSize: "13.5px"
    fontWeight: 400
    lineHeight: 1.45
    fontFeature: "'tnum'"
  label:
    fontFamily: "Encode Sans, system-ui, sans-serif"
    fontSize: "12px"
    fontWeight: 700
    letterSpacing: "0.05em"
    fontVariation: "'wdth' 80"
  chart-label:
    fontFamily: "Encode Sans, system-ui, sans-serif"
    fontSize: "12px"
    fontWeight: 600
    fontFeature: "'tnum'"
    fontVariation: "'wdth' 80"
rounded:
  none: "0px"
spacing:
  gap-1: "4px"
  gap-2: "8px"
  gap-3: "12px"
  gap-4: "16px"
  gap-5: "24px"
  gap-6: "32px"
  gutter: "36px"
  gutter-phone: "16px"
  tap: "44px"
components:
  action-link:
    textColor: "{colors.ink}"
    height: "{spacing.tap}"
  quick-add:
    backgroundColor: "{colors.paper-raised}"
    textColor: "{colors.ink-2}"
    rounded: "{rounded.none}"
    height: "40px"
    padding: "0 10px"
  quick-add-preview:
    textColor: "{colors.ink-2}"
    typography: "{typography.body-small}"
  quick-add-part-label:
    textColor: "{colors.ink-2}"
    typography: "{typography.label}"
  view-tab:
    textColor: "{colors.ink-2}"
    height: "36px"
    padding: "0 10px"
  view-tab-active:
    textColor: "{colors.ink}"
  sheet-row:
    backgroundColor: "{colors.paper}"
    textColor: "{colors.ink}"
    typography: "{typography.body}"
    padding: "10px 12px"
  sheet-row-selected:
    backgroundColor: "{colors.pink-wash}"
    textColor: "{colors.ink}"
  sheet-row-blocked:
    textColor: "{colors.ink-2}"
  sheet-head:
    textColor: "{colors.ink-2}"
    typography: "{typography.label}"
  rail-item:
    textColor: "{colors.ink}"
    padding: "10px 0"
  tag-unestimated:
    textColor: "{colors.ink-2}"
    rounded: "{rounded.none}"
    padding: "0 6px"
  task-list-row:
    backgroundColor: "{colors.paper}"
    textColor: "{colors.ink}"
    typography: "{typography.title}"
    padding: "10px 12px"
  task-list-row-selected:
    backgroundColor: "{colors.pink-wash}"
    textColor: "{colors.ink}"
  task-list-row-closed:
    textColor: "{colors.ink-2}"
  task-list-left:
    textColor: "{colors.ink}"
    typography: "{typography.title}"
    width: "88px"
  task-list-head:
    textColor: "{colors.ink-2}"
    typography: "{typography.label}"
  task-list-grip:
    textColor: "{colors.ink-2}"
    width: "32px"
    height: "{spacing.tap}"
  task-list-grip-hover:
    textColor: "{colors.ink}"
  task-list-ghost:
    backgroundColor: "{colors.pink-wash}"
    textColor: "{colors.ink}"
    padding: "8px 12px 10px"
  task-list-ghost-hint:
    textColor: "{colors.ink}"
    typography: "{typography.body-small}"
  task-list-empty:
    textColor: "{colors.ink-2}"
    typography: "{typography.body-small}"
    padding: "12px 12px 12px 56px"
  task-list-empty-target:
    textColor: "{colors.ink}"
  task-list-order-label:
    textColor: "{colors.ink-2}"
    typography: "{typography.label}"
  task-list-rank:
    textColor: "{colors.ink}"
    typography: "{typography.title}"
    width: "32px"
  task-list-cat:
    textColor: "{colors.ink-2}"
    typography: "{typography.body-small}"
  why-row:
    textColor: "{colors.ink-2}"
    typography: "{typography.body-small}"
    padding: "5px 0"
  why-row-result:
    textColor: "{colors.ink}"
  filters-lead:
    textColor: "{colors.ink-2}"
    typography: "{typography.label}"
  free-time-unset:
    textColor: "{colors.ink-2}"
    typography: "{typography.body-small}"
    padding: "12px"
  action-quiet:
    textColor: "{colors.ink-2}"
    height: "{spacing.tap}"
  hours-field:
    backgroundColor: "{colors.paper-raised}"
    textColor: "{colors.ink}"
    rounded: "{rounded.none}"
    height: "36px"
    padding: "0 8px"
  effort-figure:
    textColor: "{colors.ink}"
    typography: "{typography.headline}"
  effort-figure-unit:
    textColor: "{colors.ink-2}"
    typography: "{typography.label}"
  check-in-log-item:
    textColor: "{colors.ink}"
    typography: "{typography.body}"
    height: "{spacing.tap}"
  form-input:
    backgroundColor: "{colors.paper-raised}"
    textColor: "{colors.ink}"
    rounded: "{rounded.none}"
    height: "40px"
    padding: "0 10px"
  form-option:
    textColor: "{colors.ink-2}"
    height: "36px"
    padding: "0 10px"
  form-option-active:
    textColor: "{colors.ink}"
  form-resolved:
    textColor: "{colors.ink-2}"
    typography: "{typography.body-small}"
  swatch:
    rounded: "{rounded.none}"
    size: "10px"
  tabbar-item:
    backgroundColor: "{colors.paper}"
    textColor: "{colors.ink-2}"
    height: "58px"
  tabbar-item-active:
    textColor: "{colors.ink}"
---

# Design System: eventually

## Overview

**Creative North Star: "The Fourteen-Day Terrain"**

eventually reads the next fourteen days as ground to be covered: a stepped area of hours needed per day, a dashed line of free time over it, and the selected task's share of that area picked out in one pink. The ground runs on both ways: it opens on these fourteen days and scrolls back through the time already logged, in a darker grey, and on to the last deadline. Under the terrain sits a plain results sheet, ranked, with numbers set flush right and a Per day column that says how many hours a day each task needs before the reader's own deadline. The system is a printed sheet, not an app chrome: paper, ink, hairline rules, and figures you can read across.

Density is that of a timetable. Rows are tight (10px block padding), figures are tabular, and structure comes from rules rather than containers. Heavy, condensed uppercase carries the page title and the headline figures; everything you read in sentences is set at normal width. Colour is withheld almost entirely: the profile is grey, the text is ink and graphite, categories appear only as small square swatches, and pink is spent on the one task you have selected and on the focus of interaction.

The world explicitly refuses the task-manager default of a checklist with grey metadata and coloured priority flags. There are no cards, no drop shadows, no filled buttons, and no colour that stands for urgency; over capacity is cross-hatched, not painted red.

**Key Characteristics:**

- Paper and ink, with hairline rules (1px) and 2px ink rules that open each section.
- One pink, reserved for the selected task and for interaction focus.
- Condensed heavy uppercase for the title and headline figures; normal width for reading text; tabular figures everywhere.
- States told apart by line form (dashed, dash-dot, hatched, italic), never by colour alone.
- Actions are underlined words, not filled buttons.
- Square corners throughout.

## Colors

A near-monochrome paper-and-ink palette with one saturated pink and four muted category swatches.

### Primary

- **Selection Pink** (pink): the selected task's share of the profile, its selected-row deadline marker, the key swatch that names it, the focus ring (2px outline, 2px offset), the text caret, and the underline colour of a hovered action. Nothing else.
- **Deep Raspberry** (pink-ink): pink as text on light ground: the selected row's effective deadline and the selected marker's chart label. Use it wherever pink must carry text, since Selection Pink is too light for small type.
- **Preview Pink** (pink-soft): the profile share of the task under the pointer, on its row or in the profile, previewing what selecting it would show, its deadline marker and pin and the halo behind the marker's label, and the key chip that names it.
- **Pink Wash** (pink-wash): the selected row's background, the strip of a task being dragged, and the text selection colour. Row hover is this wash mixed 50/50 into paper; the same half wash marks where a dragged task would land (the task it would tie with, an empty section).

### Neutral

- **Off-White Paper** (paper): the page, the sticky top bar and the phone tab bar. Also the hairline stroke between profile bands and the halo behind chart labels.
- **White Raised Paper** (paper-raised): fields only (quick add, form inputs, the hours boxes). Not a card surface.
- **Near-Black Ink** (ink): all primary text, the 2px section-opening rules (as `--rule-strong`), the dashed free-time line, deadline markers, the over-capacity hatch, the active-tab bars, the tie bracket, the insertion rule and the two rules around a dragged task.
- **Graphite** (ink-2): secondary text: metadata, counts, column heads, inactive tabs and form options, blocked and closed tasks, the unestimated tag, the quiet Cancel, hints, the quick-add preview, the drag grip at rest, and the dashed outline of a dragged task's empty slot and of an empty section.
- **Hairline Grey** (rule): 1px dividers between rows, the sidebar and rail edges, the bottom of the profile.
- **Field Grey** (field-edge): the 1px border of a field at rest (quick add, search, form inputs and selects, the hours boxes, the check-in boxes): 3.5:1 on raised paper, so an empty field can be seen as one (WCAG 1.4.11). Focus turns it ink, a problem dashed ink.
- **Load Grey** (load): every task's planned share of the profile that is not selected, solid where it can't wait and in stripes where it could. Also the scrollbar thumb.
- **Logged Grey** (logged): the time logged on the profile and its key chip. Darker than Load Grey so the two stand apart, quieter than ink so the past doesn't outweigh the plan, and at 3.6:1 on paper still a mark you can see.

### Category swatches

- **Category Blue** (cat-university), **Category Rust** (cat-house), **Category Pine** (cat-personal), **Inbox Grey** (cat-inbox): the colours of the current categories, shown only as 10px square swatches beside a category name. Categories are user data, so the set will grow; new category colours must sit at a similar mid-dark value and stay off pink.

### Named Rules

**The One Pink Rule.** Pink marks the task you have selected (its row, its share of the profile, its effective deadline) and the focus of interaction (focus ring, caret, hovered action underline, the task being dragged and where it would land). It never marks a category, a status, a priority or urgency, and it is never decoration.

**The Swatch-Only Rule.** Category colour appears only as a small square swatch next to the category's name. It never tints text, rows, chart areas or backgrounds.

**The Grey Load Rule.** On the profile what is planned is Load Grey and what has been logged is the darker Logged Grey; only the selected task and the one under the pointer leave them. Over capacity is shown with the ink cross-hatch, never with a warning colour. The Statistics chart keeps to the same greys and ink: created in Load Grey, completed in ink, skipped in Logged Grey, rejected as an empty box in an ink line, and the week or month under the pointer on the pink wash; the hatch stays the profile's, for more than you have. Its other charts keep the same: open work (tasks, hours left, age) in Load Grey, what was done in ink, hours logged in Logged Grey, a missed deadline as the empty box.

**Dark theme is open.** No dark palette has been decided; do not invent dark tokens until it is.

## Typography

**Display Font:** Encode Sans, condensed (75% width), self-hosted variable font (weight 300 to 800, width 75% to 125%), with system-ui and sans-serif fallback
**Body Font:** Encode Sans at normal width, same files
**Code Font:** the system monospace (`ui-monospace, monospace`), only for code in a task's description

**Character:** One family doing two jobs through its width axis: narrow and heavy for things you scan (title, figures, ranks, hours a day, column heads), normal width for things you read. Tabular figures are on for the whole page (`font-variant-numeric: tabular-nums` on body), so numbers align down every column.

### Hierarchy

- **Display** (800, 40px, 32px under 760px, line-height 1, 75% width, uppercase): the page title only ("NEXT UP"). A task page's title is the task's own title, set as written rather than in capitals, since it is the member's own words.
- **Headline** (750, 24px, 20px under 760px, line-height 1.1, 80% width): the headline figures beside the title (37 h planned, 40 h free, 1 day over), the task page's effort figures (8 h left, 2 h spent, 10 h estimated), and the lowercase wordmark "eventually" in the sidebar and phone top bar (set at line-height 1).
- **Title** (600, 15px): task titles in the sheet, the category list and the rail. Ranks are the same size at 800 weight and 75% width; the Per day figure is 600 at 85% width, and 800 at 80% for a task that is over; the category list's Left figure and a check-in's duration are 600 at 85% width.
- **Body** (400, 15px, line-height 1.45): the date line, the voice line in a selected row's note, everything else read as prose. Inline emphasis inside body is 650 weight.
- **Body small** (400, 13.5px): metadata under a title (category, effort, who added it), legend text, rail counts, sidebar counts, form hints, the resolved soft-window line, the quick-add preview, the sentence under a dragged task, and an empty section's line.
- **Label** (700, 12px, 80% width, uppercase, 0.05em tracking, graphite): sheet and category-list column heads (including the category list's section names), rail list headings, Up for grabs section heads, sidebar group headings, form section and check-in log headings, the role beside a person's name (OWNER, EDITOR, ADMIN), the units under the headline and effort figures (LEFT, SPENT, ESTIMATED), and the inline names of the quick-add preview's parts (IN, EFFORT, SOFT, DUE, REPEATS, STARTS), and the ORDER name at the head of a selected task's moves. A label is the heading of the list or column it sits on, or names the value right beside it; it never sits above another heading.
- **Chart label** (600, 12px, 80 to 85% width): day names, hours, and deadline marker labels inside the profile; weekend day names in ink, weekdays in graphite; an over-capacity day's hours in ink at 700.

### Named Rules

**The Narrow Voice Rule.** Condensed width (75 to 85%) is for figures, ranks and labels you scan; text you read is set at full width. Never set a sentence condensed.

**The Soft Italic Rule.** Soft deadlines ("this week", "in November") are set in italic so they read as approximate next to hard dates, wherever they appear: in lists, in the quick-add preview, as the deadline field's Soft option and phrases, and at the head of the resolved soft-window line. Encode Sans ships no italic, so this is the browser's synthesized slant; keep it to these short date phrases.

## Layout

The desktop page is three columns: a sticky left sidebar (232px) with the wordmark, quick add, lists and categories; a fluid main column with page padding of 24px top and a 36px gutter; and, from 1280px, a sticky right rail (312px) holding Up for grabs and Whenever, separated by a 1px hairline. Between 761px and 1279px the rail drops under the sheet and splits into two equal columns. Below 1100px the sidebar is replaced by a 56px sticky top bar and a fixed five-item bottom tab bar (58px items, safe-area aware). At 760px and below the gutter shrinks to 16px, the title and figures step down, the profile swaps to a compact drawing (single-letter days, numbered pins instead of text labels), sheet rows stack into three areas (rank/title/left, meta/per day, note), and the filter row scrolls horizontally with a fade at the right edge. On a touch screen every text field, box and select is 16px, whatever its size elsewhere, so a phone doesn't zoom in when one takes the focus.

Spacing follows a 4px-based scale (4, 8, 12, 16, 24, 32px), with 24px between major blocks and 32px between rail sections. Interactive targets are at least 44px tall on actions and icon buttons; tabs and filters are 36px; row-level targets are the full row.

Next up's main column stacks in a fixed order: title block with figures and controls, Needs attention when something does, the profile, the profile key, then the results sheet. The sheet is a five-column grid on desktop (rank 32px, title fluid, due 176px, left 88px, per day 76px) with numbers right-aligned.

A list page across categories (Next up, Whenever, Quick wins) stacks the title block, the filters and the ranked list; the main column widens to 1400px, and Next up keeps the Whenever rail beside the list from 1280px, opened by a hairline, and under it below that.

A category page stacks the title block, the view tabs and controls, quick add with its preview, then the category list: a four-column grid (grip 32px, title fluid, due or starts 176px, left 88px) with the figure right-aligned. Open tasks come in up to three sections, 32px apart (24px at 760px and below), each with its own head, and in the list the tasks that haven't started yet follow as a section of their own; the grip column is kept in every section and view, empty where a row has no grip, so titles align down the page. At 760px and below a plain list's head hides and a section's head shows only the section name; each row becomes a 28px grip column, centred over the first two lines, beside the title and figure, then the date in body small, then the note. The task page is a single column: the effort figures, the "Worked on it" line, then the form and the check-in log, both at most 34rem wide.

## Elevation & Depth

The system is flat. There are no drop shadows and no cards; depth is never used to group or to signal state. Structure comes from rules: 1px hairlines between rows and along the sidebar and rail edges, and a 2px ink rule that opens each section (the top of the profile, the sheet's column head, each rail heading). The only `box-shadow` values in the build are inset ink bars (2px under an active view tab, a pressed filter or a chosen form option, 3px above the active phone tab); they behave as rules, not elevation. Sticky bars sit on paper with a hairline border, not a shadow. A task being dragged leaves the sheet as a strip between two 2px ink rules on Pink Wash, again with no shadow.

### Named Rules

**The Flat Paper Rule.** Everything sits on the same sheet. Separate with a rule, emphasise with weight or the pink wash, never with a shadow or a raised card.

## Shapes

Every rectangle is square-cornered (0 radius): fields, swatches, tags, rows, the profile's stepped areas, and the key chips. The only round forms are the numbered deadline pins on the compact profile (8px radius circles). Lines carry meaning through their pattern: a solid ink marker is a hard deadline, a 3/3 dashed marker a soft deadline, a dash-dot marker (7 3 1.5 3) the viewer's own effective deadline, a 5/4 dashed line free time, a dashed 1px box an unestimated task, a dashed 1px ink field border a line or value the app can't read, a dotted underline the quiet way out of a choice (Cancel), a 10px cross-hatch of 0.75px ink lines more hours than are free, open enough to read what is behind it, single 45° stripes in the profile's own colour hours that could wait for a later day, a 2px ink bracket ("[", 5px wide) down the left edge of tied tasks a tie, the same bracket dashed the tie a drop would make, a 2px ink rule across the list with 10px end ticks where a dropped task would go between others, a dashed 1px graphite outline the empty slot a dragged task left, and a dashed 1px box under a section head an empty section to drop into.

### Named Rules

**The Form-Not-Colour Rule.** Hard vs soft deadline, real vs effective deadline, unestimated, blocked, closed, rejected, tied, over capacity, the outcomes, deadlines met and median against average on the Statistics charts and a problem with what was typed are told apart by line form, weight or slant, never by colour alone. Colour may be added on top (pink on the selected task) but never carries a state by itself.

## Components

### Actions

Underlined words, not buttons. An action is a 650-weight link-style control with a 1.5px underline offset 4px, at least 44px tall (28px inside a rail row, a Needs attention or notification row, and the sorted-table line), optionally led by an 18px stroked icon. Under a finger (`pointer: coarse`) the 28px ones, the sub-task fold and "Back to today" answer across 44px through an invisible box over and under them, and in a ranked list the tick box answers across 44px both ways. On hover the underline turns pink. Used for "Worked on it", "Why first?", "Claim", "Show all 12", "Back to today", "Undo", "Move up". There are no filled or outlined buttons in the system.

- **Quiet:** the way out of a choice (Cancel, Keep it) is 400 weight in graphite with a dotted underline, so it sits back from the choices beside it, wherever it appears.
- **Disabled:** graphite with a dotted underline: a check-in's duration actions while it is being sent, and a move in a selected task's ORDER line that would go nowhere.

### Quick add

- **Style:** 40px tall field on raised white paper, 1px Field Grey border, square corners, a stroked plus icon and graphite placeholder.
- **Focus:** the border turns ink; the inner input draws no outline of its own.
- **Preview:** a line in body small under the field, 8px below, wrapping as needed. Empty and focused, it shows the syntax hint, with each token (`#category`, `@name`, `~2h`, `next week`, `due fri`, `from mon`, `every mon`) in ink at 600. Once something is typed, it shows what was understood: the title in ink at 600, then each part as a label-style name (IN, FOR, EFFORT, SOFT or DUE, REPEATS, STARTS) beside its value in ink; soft deadlines keep their italic, and a missing estimate shows the unestimated tag instead of a part. "Enter adds it" sits apart at the right edge in graphite. In the sidebar the parts stack in one column and the hint drops under them.
- **Problem:** when the server can't read the line, the field border turns to a dashed ink line, and the preview says why in ink with a bold lead-in ("Can't add it yet: ..."). Never red.
- **Add screen:** `/add`, which the phone's Add tab and the installed app's "Add a task" shortcut open: the title ADD A TASK, then the field at most 46rem wide, 48px tall with an ink border and 16px text (so a phone doesn't zoom in on it), focused as the page opens, with the syntax hint under it, then an optional Description box (16px text too) whose text goes with the next task added. Opened from a category's page, it adds there ("Add a task to House…"). Each task added clears the field for the next and joins a list under it, newest first, opened by the 2px ink rule: rows of at least 48px with a hairline below, the title at 600 over where it went and its deadline in body small graphite ("In Inbox · Fri 6 Nov"), and "Show it" on the right. Under them a body-small graphite line, "Need sub-tasks or an assignee?", and "Open the full form", which keeps the category.

### View tabs and filters

- **Style:** 36px tall text tabs in graphite at 14px, no background.
- **Active / pressed:** ink, 700 weight, and a 2px inset ink bar along the bottom.
- **Hover:** text turns ink.
- The category filter is a bare native select in the same style.

### View switch

"List, Table, Gantt" as view tabs at the right of a page's controls: a category page (after Open, With sub-categories, Closed; before Edit category), Next up and Whenever (after the filters). The choice goes in the page's address (`?view=table`, `?view=gantt`), and each browser remembers the last one per page, so a page opens the way it was left. Quick wins stays a list. The table and the Gantt chart include the tasks that haven't started yet, so the "Not started yet (n)" action under the list isn't shown in them, and on Next up the tasks due later too; the line under the title still counts only the tasks that have started.

### Table view

A plain HTML table, read-only, at full column width; a row's whole area opens the task, as its title's link does.

- **Head:** label-style column heads over a 2px ink rule: # (lists that rank), TASK, CATEGORY (lists of more than one category), ESTIMATE, LEFT, SPENT, STARTS, DUE, PER DAY, STATUS; numeric columns right-aligned. Each head is a button that sorts by its column: ascending, then descending, then back to the list's order. The sorted head is ink with a 14px stroked up arrow, turned down for descending (`aria-sort` on the head); other heads show the arrow faintly on hover.
- **Sorted:** a body-small graphite line above the table says how ("Sorted by **Due**, earliest first.") with "Back to the list's order" as an action. Tasks with nothing in the sorted column go last either way.
- **Rows:** 10px block padding, a hairline below, hover the half wash, focus a 2px pink outline inset. Titles at 600, the unestimated tag after them; tasks that haven't started at 500; closed ones graphite, rejected ones struck through. In the list's order sub-tasks are indented 20px a level with the hairline per level, as in the category list; sorted, they lose the indent and say "Part of **Thesis**" under the title in body small graphite.
- **Cells:** figures at 600 and 85% width; an em dash in graphite for nothing; DUE is the deadline as everywhere (soft ones in italic), with "official Mon 2 Nov" on its own line in body small graphite, and an overdue date at 650; PER DAY as in Next up; STATUS the status marks.
- **Phone:** the table scrolls sideways inside the column while the TASK column (and #, when there is one) stays in place on paper.

### Gantt chart

Each task with a deadline is a row: on the left (272px, sticky while the chart scrolls) the rank where the list ranks, the title at 600 (500 before its start date) and a body-small graphite line with "starts Mon 23 Nov" and the category; on the right its bar.

- **Bar:** 12px of Load Grey from the start date, or the day the task was added, to the end of the reader's own date, with the share done (time spent over the estimate) filled in ink from the left. Where the safety margin moves the date, a 1.5px dash-dot ink tail (7 3 1.5 3) runs on to the real deadline; a 1.5px by 16px ink tick ends the real deadline. A task without an estimate has no fill: its bar is a 1px dashed graphite box. Hover turns the bar Preview Pink, and on Next up it previews the task's share in the profile too; pointing at that share in the profile does the same to the bar.
- **Date:** the deadline as everywhere, with "official" after a dot, in the chart label style above the end of the bar on a paper halo; near the left edge it sits over the bar's start instead. An overdue date is ink at 700.
- **Sub-tasks:** under their parent, indented 20px a level with the hairline per level. A row in a family without a deadline of its own says so in body small graphite instead of a bar.
- **Axis:** over a 2px ink rule, ticks with hairlines down through the rows: each Monday ("2 Nov") or each first of a month ("Nov", with the year when it isn't this one), in the chart label style; a label too close to the right edge is left out, a label with its year needing more room, and the axis cuts off whatever still reaches past it rather than scroll. Today is a 1px ink line through the rows, labelled TODAY in label style above the ticks.
- **Scale:** text tabs Weeks, Months, Fit in the head's left cell. Weeks, the default, is 24px a day and Months 6px a day, both scrolling sideways and opening with today 48px in from the chart's left edge, and a small Today action after the tabs goes back there; Fit fits everything from the first start to the last deadline into the width, without the action, and ticks by the week up to ten weeks, by the month beyond.
- **Key:** under the chart in body small graphite: the bar with its ink part, the margin's tail (when a bar has one), the dashed box (when a bar has one), and today.
- **Without a deadline:** the tasks whose family has no deadline are listed under the chart in the rail list's style, headed WITHOUT A DEADLINE with the count, in columns of at least 300px: the place in the order ("2="), the title and its category (after "starts Tue 1 Dec ·" when it hasn't started), and what's left. With nothing to chart, a dashed graphite box says "Nothing here has a deadline, so there's nothing to draw. Everything is listed below."
- **Phone:** each row is the title and its line, which adds "due Mon 14 Dec · official Tue 15 Dec", then the bar under it, with today drawn in each bar's own track. Weeks and Months scroll sideways at the same scales as on a desktop while the titles, their lines and the tabs stay in view; Fit shows the whole span in the width. The bar's own date label is left out.

### Results sheet

- **Head:** label-style column heads over a 2px ink rule; numeric columns right-aligned.
- **Row:** a ranked grid row with a 1px hairline below, 10px block padding; the whole row is the hit target (a visually hidden radio covers it). Category sits under the title as swatch plus graphite name.
- **Hover:** 50/50 pink wash on paper, and the row's share of the profile turns Preview Pink. Pointing at a share in the profile lights up its row the same way, or its parent's where the sub-task is folded away.
- **Selected:** Pink Wash background, effective deadline in Deep Raspberry, the row's profile share in Selection Pink, and a note opens under the title: the voice line in body text with a bold lead-in, and its actions on the right.
- **Focus:** a 2px pink outline inset by 2px.
- **Blocked:** title and text in graphite at 500 weight.

### Rail lists (Up for grabs, Whenever)

- **Heading:** label style with a right-aligned graphite count at body-small, over a 2px ink rule ("WHENEVER · your order · 13").
- **Item:** three columns (26px lead, fluid text, trailing value or action), 10px block padding, hairline below. The lead is a category swatch (Up for grabs) or a condensed rank (Whenever, where ties read "2="; empty for Unranked tasks). The title links to the task; the category name sits under it in body small graphite.
- **Trailing:** what is left of the estimate, in the category list's rounding, at 600 and 85% width; the unestimated tag when there is no estimate; or a Claim action.
- **Under the list:** "Show all 13" and "6 waiting in Unranked" as actions in body small. Whenever's rail shows six tasks with the same filters as the page beside it: the first in an order, then the longest waiting under a graphite UNRANKED label with a hairline below it, which keeps at least two of the six rows when there are that many.

### Ranked list (Next up, Whenever, Quick wins)

The results sheet is the category list's grid with a rank where the grip goes: rank 32px, title fluid, due 176px, left 88px. Next up adds a Per day column (76px) after Left; there is no Slack column.

- **Head:** "#", then TASK (Next up) or the part's name (IN ORDER, UNRANKED; WITH A DEADLINE, WITHOUT ONE), DUE where the part has dates, and LEFT. A part without numbers leaves "#" out.
- **Row:** the category list's row, with the rank condensed at 800 in the first column and the category's name under the title in body small graphite. An overdue date is set at 650 weight. Under 760px the rank keeps its column and the category and the date stack under the title.
- **Ties:** in Whenever, tasks tied in their category's order are held by the ink bracket, and the tie is numbered once, on its first task. The rail, which has no bracket, reads "3=".
- **Unranked:** Whenever's Unranked part carries no numbers; in Quick wins every task is numbered.
- **Due later:** under Next up's list, while any task's own date is more than two months away, the action "Due later (2)", its count in graphite at 400, opens them below as a part headed DUE LATER with the list's columns, numbered on from it; the action closes them again. Picking one of them elsewhere, such as with Show it, opens them.
- **Selected note:** one sentence in ink saying why the task is there, with the figures it rests on in bold ("Needs **40 h**, and you're free **16 h** before Wed 4 Nov. The math isn't great."; "**Number 2** in House's order."), then the row's actions and "Why first?" on the top task or "Why here?" on the others, which opens the math under the note and becomes "Hide the math".
- **Filters:** the label I HAVE, then text tabs Any length, 15 min, 30 min, 1 h, 2 h, then the category select, which turns ink at 700 while it narrows the list. The filters live in the page's address, so a filtered list can be bookmarked. Under 760px the row scrolls sideways with the fade at its right edge.
- **Lede:** Next up opens with today in full ("Wednesday 28 October."), names an overdue task straight, then says whether the tightest stretch fits: "**Over.** You need **30 h** and have **24 h** by Mon 2 Nov.", "**Tight.** You need **14 h** of your **16 h** by Sun 1 Nov.", or, quietly, "Everything's on schedule. Carry on." Then how much of today's plan has to be done: "Today: **2 h** to stay on time, 1.5 h more gets you ahead.", "Today: **5 h** to stay on time.", or "Today: nothing has to be done to stay on time, 4 h gets you ahead." With no free time set it says how many tasks have a deadline and adds "Ranked by calendar days until you set your free time." with the link. Empty: "Nothing due. Rare. Enjoy it." A filtered list says what it shows ("Showing what fits in 15 min.").
- **Figures:** beside Next up's title, the tightest stretch in the headline style, each over a label-style unit and opened by a 1px hairline on its left: the hours NEEDED BY MON 2, the hours FREE UNTIL THEN, and the hours A DAY NEEDED. Under 760px they drop under the lede.
- **Per day:** the hours a day the task needs before the reader's own deadline, to one decimal from 1 h ("2.4 h") and to the nearest 5 minutes below it ("20 min"); an em dash for a task without an estimate. Under 760px it sits under the Left figure in body small graphite, as "2.4 h a day".
- **Status marks:** after the title of a task that needs attention, a label-style word in ink led by a 10px square with a 1px ink border: OVER with the profile's cross-hatch in the square, drawn closer to fit it, TIGHT with half of it (one diagonal), STALLED in graphite with the square dashed and empty. Told apart by the square's form, never by colour. Only Next up shows them.
- **Selected note:** a task that needs attention says so first, in ink with its figures in bold ("Needs **5 h a day** and you have **4 h**, for the 6 days left. You can see where this is going.", "**Nothing logged in 10 days.** 'eventually' is a name, not a plan."), then the sentence saying why it is there.

### Needs attention

Next up's nudges (F5), between the filters and the profile, only while there is something to say. A 2px ink rule opens it with the label NEEDS ATTENTION and the count on the right in body small graphite. Each nudge is a row with a hairline above: the status mark in a 76px column, a sentence in body text with the title and figures in bold ("**Exam** needs **5 h a day** with **4 h** free, for 6 days."; "**Thesis** has **40 h** left and has been sitting there for 10 days."), and "Show it" as a small action on the right, which selects the task's row, scrolls it into view and moves the focus to it. Over comes first, then tight, then stalled; a sub-task is named only when its parent isn't. All tasks together are the lede's business, not a row here. Under 760px the mark sits on its own line above the sentence.

### The reader's own date

Wherever a deadline appears and the reader's safety margin moves it, their own date leads and the official deadline follows it, quieter, in body small graphite: "official Mon 2 Nov" (M8). In a list's Due column the official deadline sits on its own line under the date, and the reader's own date turns Deep Raspberry on the selected row; on a phone, where the date runs on under the title, it follows after a dot ("due Sun 1 Nov · official Mon 2 Nov"). On the task page the lede says "Due **Sun 1 Nov**, officially Mon 2 Nov.", and the deadline field's hint says how much earlier it is ("Yours is **Sun 1 Nov**, a day earlier with your safety margin. Only you see it."). The why line counts to it ("before Sun 1 Nov, your own date"), and the math opens with the real date and how many days the margin moves it.

### Task pacing

On the task page of an open task with a deadline and an estimate, after "Worked on it": a section opened by a 2px ink rule, PACING in label style with the status marks on the right, the sentence that says how it stands (or "On pace. Carry on."), then a ruled ledger in the math's style: Due and how many days the margin moves it (when it does), Left, Days until the reader's date, Days it's planned on (when that's fewer), Needed a day ("14 ÷ 5  2.8 h"), the free time in those days, then, when earlier deadlines take some of it, Earlier deadlines take and Left for this task, Free a day, and as the result line the Share of your free time it needs ("14 ÷ 16  88 %"), then Nothing logged for. Under it in body small graphite: the reader's limits with a "Change the limits" link, or, without free time, that calendar days are counted and the way to set it. At most 34rem wide.

### The math (why it ranks)

Opened by "Why first?" or "Why here?", across the bottom of the selected note, at most 34rem wide. A 2px ink rule opens it with the label HOW IT RANKS, then a ruled ledger: each line a label in body small graphite on the left and its figure on the right at 600 and 85% width, 5px block padding, a hairline between lines. A calculation sits in graphite at 500 before its result ("8 ÷ 36  0.22"). The result line (Score, Overdue by) has an ink rule above it, its label in ink at 650 and its figure at 800 and 80% width. Under the ledger, in body small: the rule for the task's kind of urgency and the tasks ranked next to it with their scores in bold ("Below **Problem set 4** (0.75) and above **Pay the electricity bill** (0.06)."), then where the weights come from in graphite, or, without free time, that calendar days are counted and the way to set free time. A task without a deadline shows its place in its category's order (or since when it waits in Unranked), the tasks it unblocks, and how Whenever merges categories.

### Unestimated tag

A small inline box: 1px dashed graphite border, 12px graphite text at 500 weight, 18px line height, 6px side padding, square corners. Reads "no estimate". It follows the title of an open unestimated task, stands in for the effort part of the quick-add preview, and stands in for the value among the task page's effort figures. In the category list's Left column the same task shows an em dash.

### Category list

- **Head:** label-style column heads (TASK, DUE or STARTS, LEFT or SPENT) over a 2px ink rule; the figure column is right-aligned.
- **Sections:** the open tasks come in three sections, each with its own head over a 2px ink rule, the section name standing where TASK would: WITH A DEADLINE (with a DUE column, shown only when it has tasks), IN ORDER, and UNRANKED, each with LEFT. The order is the row order; there are no rank numbers.
- **Grip:** rows in In order and Unranked lead with a grip, six small stroked dots in graphite (ink on hover) on a 32px by 44px target, with the grab cursor. A drag starts there and nowhere else, so the rest of the row still selects and the page still scrolls; a tap or Enter on it selects the task and moves the focus to its ORDER line.
- **Ties:** tasks tied at one place in the order are held by one 2px ink bracket down their left edge, with no hairline between them and one hairline under the group.
- **Dragging:** nothing changes size while a task is in hand. Its own slot becomes an empty dashed outline one line tall; the task follows the pointer as a strip between two 2px ink rules on Pink Wash (grip, title, figure), below a mouse pointer and above a finger, with a sentence under the title in ink saying what dropping would do ("Put it after **Essay**"). Between tasks, an ink insertion rule with end ticks shows where it would go, sliding over 150ms ease-out; over a task, a dashed bracket and the half wash preview the tie. An empty section is a dashed graphite box under its head with a line in body small ("Drop it here to take it out of the order."), and turns ink with the half wash when it is the target; Unranked shows while a task is in hand even when empty. Escape puts the task back.
- **ORDER line:** a selected task in In order or Unranked has a line of moves across the bottom of its note: the label ORDER, then underlined-word actions 16px apart: Move up, Move down, Tie with the one above, Back to Unranked; for an Unranked task, Put first and Put last.
- **Row:** like the results sheet row: hairline below, 10px block padding, the whole row is a visually hidden radio, hover is the half wash, selected is Pink Wash, focus is a 2px pink outline inset 2px. Titles are 600 weight; the unestimated tag follows the title.
- **Left column:** what is left of the estimate, to the nearest 15 minutes, or 5 min for what is closer to that ("3 h", "1 h 15 min", "45 min"). A task without an estimate shows an em dash. In the Closed view the column is Spent and shows time logged exactly ("1 h 30 min").
- **Tick box:** an open task that can be closed from its list has a 16px square box with a 1.5px graphite border in the first column, after the grip or the rank, 44px tall to hit. Hovered or focused, its border turns ink and a check appears. One click completes the task; a task with open sub-tasks has its note open and ask first. The second click of a double click does nothing, since the next row has slid under the pointer.
- **Second click:** clicking the selected row again closes its note.
- **Selected note:** opens under the row: the facts in graphite with the lead figure bold in ink ("**8 h** left of 10 h, 2 h spent."), and the row's actions on the right. "Worked on it" replaces the actions with the check-in chooser in place. After a move, the note says where the task went in ink, in place of its facts ("**Essay** is right after **Problem set 5**.").
- **States:** closed tasks are graphite at 500 weight; rejected ones are also struck through with a 1px line; tasks that haven't started yet are 500 weight.
- **With sub-categories:** a parent category has a view tab "With sub-categories" after Open. It shows the open tasks of the whole subtree in the same sections, each with its category's name under the title like a ranked row, and no grips: the grip column stays, empty, so titles align. Under the In order head a line in body small says that each category keeps its own order and links to the categories to change it, and a selected task in the order or in Unranked offers "Change the order in Thesis" among its actions. A task with a deadline offers "Why here?", in any category list.
- **Sub-tasks:** a task's open sub-tasks follow its row, each indented 20px a level (14px under 760px), with one graphite hairline per level down the left of the indent so a family reads as one block. They carry no grip, rank or category; only the task that starts the family is ranked or dragged, and a drag takes the family along, its sub-tasks waiting at a third of their strength in place. A selected sub-task offers the ORDER line among its siblings. Under the parent's title, the fold: a 16px stroked chevron and "3 sub-tasks" in body small graphite (ink and underlined on hover), which turns the chevron a quarter to the left when folded; each browser remembers what it folded. Ties hold a whole family inside their bracket.
- **Adding a sub-task:** "Add a sub-task" (led by the plus) in a selected task's note replaces its actions with the quick-add field ("Add a sub-task to Thesis…") and a quiet Cancel beside it; the preview names PART OF instead of IN. The field takes the focus and stays open for the next one until Cancel or Escape.
- **Closing a parent:** Complete or Reject on a task with open sub-tasks first asks in place of the actions: "**Thesis** has 2 open sub-tasks." in ink, then "Complete them too" (or "Reject them too") with its icon, which takes the focus, and a quiet Cancel. The task page asks the same under Close or delete.
- **Not started yet:** when tasks wait for a start date, the list ends with them as a section of its own, headed NOT STARTED YET, its date column STARTS and its rows without a tick box, 32px below the open sections (24px at 760px and below) with its titles in line with theirs. One task is selected across both. A view tab between Open and Closed, shown while there are any, opens them on their own, with an action under the list leading back to the open tasks. The table and the Gantt chart have them among the rest.

### Check-in

"Worked on it" (an action led by the clock icon) opens a one-tap chooser in its place, on the selected row's note or on the task page.

- **Chooser:** the question "How long?" in graphite, then the durations as underlined-word actions (15 min, 30 min, 1 h, 2 h), "Other…", "Didn't time it", and a quiet dotted Cancel. The first duration takes the focus; Escape cancels. Items wrap with 16px between them.
- **Day:** on a line of its own under the durations, the label ON, then text tabs Today (pressed at first), Yesterday and "Other day…", which opens a 32px date field with no day after today. A duration logs the work for the day pressed.
- **Other:** "Other…" turns into a box for the time (36px, raised paper, Field Grey border, figures right-aligned at 600, ink border on focus, "1h30m" as its placeholder) and a "Log it" action. It takes the time as quick-add writes an effort (`45m`, `1h30m`, `1.5h`) or a bare number of hours (`1.5`). Text it can't read gives the box a dashed ink border and a line in ink under the chooser saying how to write it.
- **After:** a line in ink says what the check-in did, with a bold lead-in ("**Logged 30 min.** 7 h 30 min left."), then Undo, which takes the focus. When the check-in uses the estimate up, a "Set what's left" action comes before Undo. Work logged for another day adds "It counts for **yesterday**." (or the date).

### Timer

The timer for the work on a task (T5): one per user, measured on the server, counting on in the browser a second at a time. Running is told from paused by form, never by colour: ink while it runs, graphite italic while paused.

- **Actions:** "Start timer" (a stroked play triangle) after "Worked on it" in a row's note and under the task page's figures. While the timer is on that task they become "Pause" (two bars) or "Resume" (the triangle) and "Stop" (a square); a paused timer on a completed task offers only Stop.
- **Mark:** while the timer is on a task, its time sits beside the title in the row and next to the actions on the task page: the clock icon at 15px and `0:24:13` in tabular figures at body small, 600; paused, graphite italic at 400 with ", paused".
- **Sidebar:** under the search field, opened by the 2px ink rule: the label TIMER, the task's title as a link (14.5px, 600), the time in the headline style (24px, 750, 80% width, tabular), "paused" after it in body small graphite while paused, then the actions. Under 1100px the same is a strip under the top bar, stuck to it as the page scrolls, closed by a 2px ink rule: the time at 15px 650, the title in body small cut off with an ellipsis, then the actions.
- **Stop:** opens the check-in chooser in place (the row's note, the task page or the timer itself) with "Other…" already open and what it measured in it (`24m`, `1h05m`), to correct, and no durations or "Didn't time it". The day row starts on the day the timer started. While the task is open, "Log it and complete" follows "Log it" (under the field where the line is narrow): it completes the task on the day picked, logs the time on it, and the line after closing follows with "Logged **24 min**." already in it, so it doesn't ask how long it took; the task page goes on to the task's list, as after closing it there. "Discard" ends the timer without logging, and the quiet Cancel leaves it as it was. Logging from the timer itself leaves "Logged **24 min** on **Essay**." in its place with a quiet Dismiss.
- **On another task:** "Start timer" while the timer is on another task asks on a line of its own among the actions: "The timer is on **Slides**, **12 min**." with "Log it and start", "Discard it and start" and a quiet Cancel.

### After closing a task

Whichever page closed the task, a line follows at the bottom of the main column, opened by the 2px ink rule on paper, stuck to the bottom of the window while the page scrolls (above the tab bar on a phone). It says what happened in ink with the title in bold ("Completed **Essay**.", "Rejected **Essay**. It stays in the closed list."), and for a recurring task where the routine went ("The next one is for **Mon 9 Nov**." with "Show it"). Then Undo, which takes the focus, and a quiet dotted Dismiss. Leaving the page ends the line.

- **How long it took:** after completing a task without sub-tasks, between Undo and Dismiss: "How long did it take?" in graphite, the chooser's durations and "Other…"; with the timer on it, "Other…" is open with what the timer measured, without the durations, and the field leaves the focus on Undo. Answering is optional. Once answered the line adds "Logged **30 min**." and the durations go.
- **Earlier:** right after Undo, the label EARLIER? and text tabs Yesterday and "Other day…", as in the chooser's day. Picking one moves the task to that day, with the sub-tasks closed with it and a routine's next occurrence, and the line adds "It counts for **yesterday**."; Today then joins the tabs to move it back. Time logged in the line moves with it, and time logged after goes on the same day.
- **The task it was part of:** after closing the last open sub-task of a task, any way, a notice of its own under the line, split from it by a hairline (the 2px ink rule opens only the top of the stack): "That was the last open sub-task of **Thesis**. Close it too?" in graphite with the title in ink, then Complete, Skip this one (for an occurrence of a recurring task) and Reject, each led by its icon as on the task page, and a quiet dotted Dismiss. The line keeps the focus, and each is dismissed on its own, so the time can be logged and the question left, or the other way round. Picking one closes the parent and puts its line in the question's place, under the sub-task's line, which stays; the parent's line takes the focus, its Undo reopens only the parent, and its own page goes on to where closing it there would. Closing it can ask again about the task above it. Undoing the sub-task takes its question away.
- **Undo:** the task opens again with what closing it brought along, and what was logged in the line goes too, as does the timer's time logged with "Log it and complete". The line says "**Essay** is open again." with Dismiss, which takes the focus. It only covers the latest task closed, and the tasks closed from its questions, each in a line of its own; closing another task replaces them all. A next occurrence that has changed since can't be taken back, and the line says so in ink.

### Task effort and check-in log

- **Figures:** the task page opens with up to three figures in the headline style (24px, 750, 80% width), each over a label-style unit: LEFT, SPENT, ESTIMATED, 32px apart and with no rules between them. Left and estimated are rounded like the category list's column; spent is exact. An unestimated task shows SPENT, then the unestimated tag with no unit. The "Worked on it" action sits under them.
- **A parent's split:** under the figures of a task with sub-tasks, a body-small graphite line says how its own estimate splits, the figures in ink at 650 ("**6 h** of the estimate is split into sub-tasks, and the other **4 h** stays counted until it is. Time is logged on the sub-tasks."), and "Worked on it" isn't offered.
- **Sub-tasks section:** on the task page, after the figures: a 2px ink rule with SUB-TASKS in label style and the counts on the right in body small graphite ("3 open, 1 closed"), a quick-add field ("Add a sub-task…"), then the open sub-tasks as a category list, with its sections, grips, dragging and ties among them. "Completed and rejected (1)" under it shows the closed ones as a closed list. A sub-task's page says under its title "Part of **Thesis**." with the parent linked and a "Take it out" action.
- **Log:** a section opened by a 2px ink rule, headed "WORKED ON IT" in label style with a graphite count and total on the right ("2 times, 2 h"). Each check-in is a 44px row with a hairline above: when in graphite, the duration right-aligned at 600 and 85% width (or "not timed" in graphite at normal weight and width), and Undo on the latest one only. Empty, it reads "Nothing logged yet." in graphite.

### Task description

- **Section:** on the task page after the figures and "Worked on it": a 2px ink rule with DESCRIPTION in label style and Edit on the right, then the description as reading text at most 42rem wide. Without one, the section is only "Add a description", led by the plus, with no rule.
- **Markdown:** headings start two levels under the section head (`#` is an h3), all at body size: the first two levels at 700 over a hairline, the rest at 650; never the display style; bold at 650; links underlined in ink with a 1px line, pink on hover, a web address opening in a new tab; lists with graphite markers (squares for bullets); task lists with their boxes for bullets, ink when ticked, not clickable; quotes in graphite behind a 2px hairline-grey rule on the left; tables with label-style heads over a 1px ink rule and hairlines between rows; code in the system monospace on raised paper inside a hairline box; footnotes in body small graphite. HTML typed in it shows as the text it is.
- **Writing:** Edit swaps the text for a box styled like a field (raised paper, Field Grey border, ink on focus), eight lines tall and growing with what's in it, and becomes Done; Escape is Done too. A hint in body small says what Markdown it takes, and the box saves itself like the rest of the page ("**Saved.**").
- **Mark:** on a row of the category list, Next up and the table, a 14px three-lines-of-text icon in graphite after the title, ink on hover, named "Has a description" for screen readers. While a mouse or pen is over it, the start of the description shows under it (over it near the foot of the window) as plain text in body small ink, at most 200 characters cut at a word with "…", headings followed by a colon, on raised paper in a 1px ink border at most 20rem wide, like the Part of matches. The pointer can move onto the excerpt to read or select it (it stays 300ms after the pointer leaves the mark, to cross the gap), and Escape closes it where the pointer is (WCAG 1.4.13); a click inside it doesn't select the row. A click on the mark selects the row like the rest of it; a tap shows nothing.
- **Adding:** the full form has a Description box under the title, four lines tall; the Add screen has one under the quick-add field, which goes with the task added next and empties then.

### Forms

- **Saving:** a form that edits something saves itself, with no Save button: settings sections, a task's and a category's page, a webhook, a category's notifications and the admin's ranking weights. A choice saves as it is made, and typing saves when the field is left, on Enter, or after a second's pause. A line in ink says it worked ("**Saved.**"), keeping its place while it's empty so nothing moves under the pointer, and hides while there's something newer to save. What can't be read isn't sent: the field shows the problem as usual, and the form saves once it's fixed. A task's and a category's page end with "Back to Thesis". Forms that make something (logging in, joining, adding a category or a task, a new webhook, inviting) keep their buttons, and so does renaming a device, which can be cancelled.
- **Fields:** a 13.5px label at 600 over a 40px input styled like quick add (raised paper, Field Grey border, square corners, ink border on focus), with an optional hint in body small graphite. A field with a problem (a start date after the deadline) gets a dashed ink border and a sentence with a bold lead-in, read out as it appears; the field is marked invalid (`aria-invalid`) and described by that sentence (`aria-describedby`).
- **One of a few:** estimate, left, deadline kind and soft phrases are text tabs like the view tabs: 36px tall, 14px, graphite, 10px side padding; hover is ink; the chosen one is ink at 700 with a 2px inset ink bar along the bottom; focus is a 2px pink outline inset 2px. The radio itself is invisible and covers the tab.
- **Estimate and Left:** None (estimate only), 5 min, 15 min, 30 min, then a whole-hours box (36px, raised paper, right-aligned figures at 600) with an "h" suffix; when hours are the choice, the box takes an ink border and the suffix turns ink at 700.
- **Deadline:** None, Date, Soft. Date reveals a date input; Soft reveals the phrases (today, tomorrow, on a day…, next 3 days, this week, next week, this month, next month, in a month…) as a wrapping row of tabs in italic, the Soft option itself in italic too. On a day… reveals a date input; in a month… a select of the months from the one after next to two years on, at most 16rem wide.
- **Days:** the top of the settings: Time zone, a select of the zones with "Use this device's (Europe/Warsaw)" as an action while it differs, then "Your day ends at", a select at most 10rem wide of midnight and the hours to 06:00 in the locale's way, with a hint that until then it's still the day before. The "Saved." line names the zone, and the hour when it isn't midnight ("Saved. Your days now follow **Europe/Warsaw** and end at **3:00**.").
- **Free time:** a section of the settings opened by the 2px rule, FREE TIME, a sentence on what it is for, then the usual week as text tabs: Not set, Every day, Weekdays and weekend, Each day. Each way shows its hours boxes (the hours-field, with an "h" suffix in ink at 700) under a label-style name: HOURS A DAY; WEEKDAYS and WEEKEND; or the seven days in a row, four to a row under 760px, the weekend's names in ink. Under them a body-small line adds the week up ("**20 h** a week."). Not set shows a dashed graphite box in body small saying calendar days are counted instead. A box that doesn't hold 0 to 24 hours turns its border into a dashed ink line, and a sentence says so.
- **Days that differ:** a list of date overrides, each a 44px row with a hairline below: the dates at 600 ("Sat 31 Oct – Sun 1 Nov"), the hours right-aligned at 600 and 85% width or "off" in graphite at normal weight, and Remove. Under it an add row: From and To date fields, an Hours box and Add. A problem (dates that overlap, the last day before the first) gives the row's fields a dashed ink border and a sentence in ink with a bold lead-in. Each section saves itself.
- **Part of:** a field like the others where typing finds an open task: the matches hang under it on raised paper inside a 1px ink border, each a row with the title at 600 over its category in body small graphite, hairlines between them, the active one (arrows, hover) on Pink Wash. None comes first, in graphite at 400. Once a parent is chosen, the Category field gives way to a hint ("It goes where **Thesis** is.").
- **Safety margin:** a settings section opened by the 2px rule, SAFETY MARGIN, a sentence on what it does, then the table: a body-small graphite line "Below 40 h: no margin.", then a 44px row per range with a hairline below: "From", an hours box with "h", a percentage box with "%", "of what's left" (or "no margin" at 0 %) in graphite, and a quiet Remove on the right. The boxes have the plain Field Grey border, since every one of them is set. "Add a range" (led by the plus) adds a row 20 h above the highest. Without ranges a dashed graphite box says "No margin. Every deadline stays as it is."; without free time a second one says there is nothing to count it through yet. A box it can't read turns dashed, and a sentence in ink names the problem ("**Two ranges start at 20 h.** Change one of them."). Then "Soft deadlines get it too" and "Recurring tasks get it too" as checkboxes, a hint that categories are switched on their own edit pages. Under 760px "of what's left" drops out of the row.
- **Pacing:** a section PACING with one line each, the boxes inline: "**Tight** from [80] % of your free time", "**Stalled** with [8] h or more left", "and nothing logged for [7] days", "**Not paced:** recurring tasks under [4] h", a hint that their hours still count towards the load, then "**Smallest part** of a task on a day: [30] min", with a hint that a small task takes fewer days instead.
- **The app:** a settings section THE APP, before Notifications, says what installing gives (a window of its own, adding tasks from its icon, the digests on this device) and how, by what the browser allows: "Install the app" where it offers to install; on an iPhone or iPad, a numbered list of Safari's steps (Tap **Share**, Choose **Add to Home Screen**, open it from there and turn notifications on), since that's the only way to get notifications there; elsewhere, where browsers keep it in their menu. Installed, it says "**You're in the installed app.** Long-press or right-click its icon for **Add a task**."
- **Notifications:** a settings section NOTIFICATIONS, a sentence that everything waits for the next digest, then this device's line: whether the digests come here, in ink with a bold lead-in ("**On here.** Your digests come to this device as notifications, and to the others below.", "**Not on this device.** Your digests go to the devices below.", "Notifications are **off**: no device gets your digests.", or plain sentences when the browser blocks them, can't show them, or is Safari on an iPhone, which needs the app installed first) and its action ("Turn them on here" or "Turn them on here too", led by the bell, or "Turn them off here"); the browser asks for permission only when one of these is chosen. Then the devices, as rows like the members of a category: the name at 600 (the browser and system, such as "Chrome · Android", until renamed), "THIS DEVICE" in label style beside this one, "Added 30 Oct" in body small graphite, and Rename and Remove on the right. Rename turns the row into a box with Save and a quiet Cancel; a removed device is named once in a status line. Under the list "Send a test notification", with "To every device above, quiet hours or not." beside it until it says "**Sent to 2 devices.** Each should show it within a minute." Logging out turns them off on the device logged out of. Under it a line each, the boxes inline: a checkbox "**Morning digest**" then "at [08:00]", "**Evening digest** at [18:00]", "**Quiet hours** from [22:00] to [07:00]". The time boxes are the hours box with the plain Field Grey border and centred figures, taking 24-hour times typed as text ("8", "8:30", "1830"); a switched-off box is greyed out, and a box it can't read, or two digests in the wrong order, or quiet hours that start where they end, turn dashed with a sentence in ink naming the problem. A hint says a digest in the quiet hours is skipped.
- **Webhooks:** a settings section WEBHOOKS, after Notifications, says what they are for (each change the reader can read in the history, sent to an address of theirs as it happens), then the webhooks as rows like the members of a category: the name at 600 with a dashed PAUSED tag in label style while paused, the address in body small graphite, then what it sends and how the last delivery went ("Every change · delivered Today 14:02", "Completed · **failed** Wed 28 Oct", "… · nothing sent yet"), and Open on the right. Without any, a dashed graphite box says "None yet." Under them "Add a webhook", led by the plus. A category's webhooks are the same section on its Sharing page, for its owner only, and the server's are the admin page Webhooks.
- **Reminders:** a section REMINDERS, a sentence on what it sets, the due-soon line ("A deadline is **due soon** from [1] days before your own date"), then a ruled list of the kinds (Due soon, Overdue, Tight, Over, Stalled), each a row with its name at 650 in an 88px column and the cadences as text tabs: Each digest, Daily, Every 3 days, Weekly, Never. Under 760px the tabs drop under the name. A hint says overdue is for hard deadlines and where a shared category's choices are.
- **A category's safety margin:** on the category's edit page, "Safety margin" as text tabs: "As University" (or "As usual" for a top-level category), On, Off; the hint says what that means for the reader ("It follows **University**, where it's on. Only for you."), or links to the settings while they have no margin. It is saved with the category.
- **Quick wins:** a checkbox "Show a Quick wins list" and the limit as the estimate field (5 min, 15 min, 30 min, or whole hours).
- **Repeats:** after the start date, "Repeats" as text tabs: Doesn't repeat, Daily, Weekly, Monthly, Yearly, After it's done. The kind opens its controls as a sentence in 14px graphite with the boxes and selects inline: "Every [1] week on" over the weekdays as text tabs (Mon to Sun, any number chosen, at least one); "Every [1] month", then On a date or On a weekday as text tabs, then "On the [15]th" or "On the [first ▾] [Friday ▾]"; "Every [1] year on [14] [February ▾]"; "[5] days / weeks / months after the last time it's done", the unit as text tabs. The boxes are the hours box without a suffix and with the plain Field Grey border, since they are always set; a box it can't read turns dashed, the line under them says so ("**That isn't a schedule yet.** Each box takes a whole number, and the day has to be in its month."), and the form isn't sent. The selects are 36px, raised paper, Field Grey border, 600 weight. Under them a body-small graphite line gives the days the server works out, the first in ink at 650 ("The first one is for **Mon 2 Nov**, then Mon 9 Nov, Mon 16 Nov and Mon 23 Nov. It shows up in your lists on its day."; on a task that already recurs "This one is for **Mon 9 Nov**, then ..."; for After it's done, the day the next one comes if it's done that day or today). In a shared category a checkbox "Give the next one to the same person" follows, with the hint that otherwise each new one is up for grabs.
- **Resolved soft window:** under the phrases, a body-small graphite line names the window the phrase covers, the phrase in italic ink at 600 ("*next week*: Mon 2 Nov – Sun 8 Nov. Counts as due Sun 8 Nov.").

### Navigation

- **Sidebar (desktop):** wordmark "eventually" in lowercase, set in the headline role (24px, 750, 80% width; 20px on phones in the top bar); quick add, then the search field under it; groups under label headings: LISTS (Next up, Whenever, Quick wins while it's turned on, Up for grabs once a category is shared, with its count right-aligned in body small graphite, Notifications, with the count of unread digests the same way, History and Statistics) and CATEGORIES; items 34px tall at 14.5px; the current item is 700 weight; hover underlines. Sub-categories indent 20px. At the foot, in body small graphite, Admin (for admins) over Settings. Next up is the home page; the Inbox has a page of its own.
- **Top bar and tab bar (under 1100px):** paper bars bounded by a hairline (top bar) and a 1px ink rule (tab bar). The top bar holds the wordmark, then Search, a bell for Notifications and Settings as 44px icon buttons; while a digest is unread the bell turns ink and carries a 7px solid ink square at its top right, ringed in paper, and its name says how many. The tab bar holds Next up, Whenever, Add (the Add screen), Inbox and Categories. Tab items stack an 18px stroked icon over a 12px label in graphite; the current tab is ink with a 3px inset ink bar on top. Add uses a larger 26px plus. Quick wins, which has no tab, is an action beside the filters of Next up and Whenever while it's turned on. Up for grabs, which has none either, is a body-small line at the top of Next up while something is waiting ("3 tasks up for grabs in categories you share."), hidden where the sidebar shows; the admin pages, History, Statistics and the user's own history are actions in the Account section of Settings.
- **Skip link:** the first stop for the keyboard, "Skip to content", out of sight until it has the focus, then at the top left on raised paper in a 1px ink border with the action's underline. It takes the focus to the page's title.
- **Focus after a navigation:** going to another page takes the focus to its title (the `<h1>`, focusable from script, with no ring of its own), so a screen reader names the page and the next Tab starts in it; a page that puts the focus in a field of its own, such as Add, keeps it. A change of view or filter in the address stays on the same page and leaves the focus where it is.

### The profile (signature component)

An SVG between a 2px ink rule above and a hairline below, with fourteen days to the column's width. It opens on today at the left, a sliver of the day before showing where there is one, and scrolls sideways through time, with a thin scrollbar and the arrow keys once focused: back to the first day with time logged and on to the last with anything planned, at least fourteen days ahead, fetching more as it nears the days it has and staying on the same day when they arrive. "Back to today" at the right of the key shows once it has moved away. Each day's logged time is stacked from the axis in Logged Grey, one piece per task, separated by 0.75px paper strokes, on past days alone and on today under its plan. Each task's daily hours are stacked over that as stepped Load Grey areas separated by 0.75px paper strokes, in two layers (F11): first, solid, the hours of each task that can't wait for a later day, then, in the same order, the hours that could, as 45° stripes (2px of Load Grey in every 5px, on paper) outlined in a 0.75px Load Grey stroke, so the day's must-do reads as one height and what is striped above it only gets the reader ahead; the selected and pointed-at task keep the same split in pink, solid and striped; the free-time line runs over them as a 1.5px ink dash (5 4); days where the planned hours go over the free time are filled with the ink cross-hatch (10px, 0.75px lines) above the line and carry a haloed "+0.5 h" label. Logged time is never hatched, since it has already happened. Where there are days before it, today starts at a 1px ink line, and under the axis it reads "Today" at 800 in ink. Vertical ink markers mark the reader's own deadlines at the end of their day, solid for hard, dashed for soft, dash-dot where the margin moved it; tasks due the same day share a marker labelled with the first title and "+1". Labels sit at the top on a paper halo, each in the first of up to three rows where it doesn't run into the one before, and turn Deep Raspberry with the marker in pink for the selected task. For the task under the pointer, on its row or by a piece of its share, the marker and the pin turn Preview Pink at 2px and the label keeps its ink on a Preview Pink halo; a shared marker lights up for any of its tasks. On a phone the labels become numbered pins, numbered with the task's rank in the list. Under the axis, each day shows its name and its logged and planned hours "of free". Selecting a task picks out its share and its sub-tasks', logged and planned alike. The task under the pointer, on its row or by a piece of its share here, previews its share in Preview Pink; pointing at a share also lights up the task's row in the list (its parent's, where the sub-task is folded away) and names the task in the key, even one closed since and no longer listed. Only the shares take the pointer; what is drawn over them lets it through. The days and each task's share come from the server (`GET /me/pacing`): the earliest deadlines get the free time first, each task's remaining effort spread over its days in proportion to the free time left on each, or in parts no smaller than the reader's smallest on the soonest days. What doesn't fit goes on top of the days it has room on, which is where the hatch comes from. Time logged today uses up that much of today's free time, so the plan hands out only what is left of it. A key below names the selected task with a pink chip, then the task pointed at with a Preview Pink chip, then the logged (when anything is logged), solid grey "to stay on time", striped "could wait", dashed and hatched meanings; without free time there is no split, dashed line or hatch, and the grey reads "everything else". Band fills transition over 150ms ease-out; transitions are dropped under `prefers-reduced-motion`.

### People (members, accounts, invitations)

- **List:** opened by the 2px ink rule, at most 46rem wide; each person a row of at least 56px with a hairline below: the name at 600 with the role beside it as a label (OWNER, EDITOR, ADMIN), "(you)" after the reader's own name, and under it a body-small graphite line ("@ben · since Wed 28 Oct", "@ben · through **House**", "Made Wed 28 Oct · works until **Wed 4 Nov**"). The actions sit on the right as underlined words ("Make owner", "Remove", "Make admin", "Deactivate", "Password link", "Delete", "Withdraw"); under 760px they wrap under the name. A deactivated account, or a used or expired invitation, sets its name at 450 in graphite.
- **Asking first:** handing over, removing, leaving and deleting an account open a sentence with a bold lead-in under the row ("**Make Ben the owner of House?** You stay on as an editor."), then the action and a quiet "Keep it".
- **A link to send:** a sentence on what the link does and until when, then the link in a read-only field (raised paper, body small) with "Copy link" beside it; "Copied." follows once it is copied. eventually sends no email, so the sentence says to send it yourself.
- **Sharing page:** the category's title, a lede on who it is shared with and who owns it, "Back to House", the members list, then for the owner "Share with" (a username field, and on the first share of a category with open tasks the choice "Keep them mine" or "Put them up for grabs") and a LEAVING section. A category inside a shared one says who it is shared with through its parent and sends handing over and leaving there.
- **Your notifications:** on a shared category's sharing page, before Leaving, a section YOUR NOTIFICATIONS: a sentence saying it's only for the reader, then checkboxes: "**Mute House**: nothing from it, not even reminders about your own tasks in it", the lead "When someone else" in 14px graphite over an indented group (gives you a task, adds a task, completes a task), and "Reminders about tasks nobody has claimed yet". Muting greys out and disables the rest. A hint says where the choices come from while the category has none of its own ("These are the usual choices.", "They follow **House**."), then, once it has its own, a quiet "Back to the usual choices" (or "Follow House again").
- **Admin pages:** Accounts, Invitations, Ranking and Webhooks as text tabs under the title, the current one ink at 700 with the 2px bar. The ranking weights are inline boxes in sentences, like the pacing nudges ("Deadline pressure counts [1] ×").
- **Joining and new passwords:** the login page's layout (the wordmark, then a narrow form): "Set up your account" with Username, Your name and Password, and the device's time zone named in a hint; "New password" for a reset link. A link that doesn't work any more says why (expired, used, withdrawn) and offers Log in.
- **Logging in automatically:** when the server logs browsers in as one user, the login page shows nothing but the wordmark while it does that, then goes on to the page asked for. After logging out it shows the form, with "Continue as Ann" as an underlined action below it, like Log in after a dead link.

### Recurring tasks

- **On a row:** an open occurrence's title is followed, after the assignee, by the schedule in body small graphite led by a 14px repeat icon (two arrows chasing each other, stroke 2): "every Mon", "every first Fri of the month", "5 days after the last time". In the quick-add preview it is the part REPEATS.
- **Skip:** "Skip this one" (led by the skip icon, play to a bar) sits between Complete and Reject on a recurring task's row, and in the Not started yet view on its own, since an occurrence can be skipped ahead of its day. It takes open sub-tasks along without asking. After Complete or Skip the line after closing says where the routine went: "Skipped **Vacuum**. The next one is for **Mon 9 Nov**." with "Show it" linking to the new occurrence.
- **Closed:** a skipped occurrence is closed like the others (graphite at 500) and its date column says "skipped Fri 30 Oct"; it isn't struck through, since it wasn't refused.
- **On the task page:** the line under the title says "Repeats **every Mon**; this one is for **Mon 9 Nov**." The close section offers Complete, Skip this one, Reject and Delete, and a sentence under them says what each does to the routine ("Completing or skipping it today brings the next one, for **Mon 16 Nov**. Rejecting or deleting it stops the repeats."). Complete or Skip there opens the next occurrence's page. A closed occurrence says "Skipped Fri 30 Oct." and "The next one is for **Mon 9 Nov**." with "Show it".

### Assignees and Up for grabs

- **Who it's for:** in a shared category's list, each open task's title is followed by a small square box with the assignee's initials (12px, 700, 80% width, uppercase, 1px graphite border), "you" for the reader, or "up for grabs" in body-small graphite inside a dotted border when nobody has it. The lists across categories hold only the reader's own tasks and show none.
- **On the task page:** the line under the title says who has it ("Assigned to **Ben**.", "**It's yours.**") or "Nobody has claimed it yet." with "Claim it"; the form has an "Assigned to" select: "Nobody yet: up for grabs", then the members, the reader as "Anna (you)".
- **Up for grabs page:** the title, a lede with the count, then WITH A DEADLINE and WHENEVER sections, each opened by the 2px rule: rows of at least 56px with the title (linking to the task) over its category in body small, the due date, what's left, and Claim. Under 760px a row stacks the title and what's left over the date and Claim. A claimed task leaves the list, and a status line says where it went ("**Pay the bills** is yours now, in your Next up.") with Undo.

### Notification feed

The Notifications page (`/notifications`): the title, a lede with the count of unread digests ("**2 digests** you haven't read.", "All read.", "Nothing yet."), "Mark all read" led by the check while any is unread, then the digests, newest first, at most 46rem wide. Digests stay unread until marked read.

- **Digest:** a section opened by the 2px ink rule, headed in label style by its slot and day ("MORNING · MON 2 NOV") with the time it went out and how many things it has on the right in body small graphite ("08:00 · 6 things"). An unread digest's head is ink and led by an 8px solid ink square, so unread isn't told by colour alone.
- **Notice:** a row like a Needs attention row, with a hairline above: a 76px lead column, a sentence in body text with the titles and figures in bold, the category's name after it in body small graphite (kept whole, on its own line when it doesn't fit, and broken only when it's wider than the line), and "Show it" (or "Next up" for all tasks together) as a small action on the right. The lead is the status mark for a pacing nudge, otherwise a label-style word: OVERDUE in ink, DUE, MOVED, YOURS, NEW and DONE in graphite. The sentences state the facts and keep the voice: "**Pay the rent** was due **Sun 1 Nov**. This one doesn't slide.", "**Problem set 5** is due **tomorrow**." (counted from the day the digest went out), "**Over.** Everything due by **Fri 6 Nov** needs more than your free time.", the Needs attention sentences for a task, "**Clean the garage** slid to *this week*. It was due by Sun 1 Nov.", "**Ben** gave you **Fix the sink**.", "**Ben** added **Buy bin bags**. Nobody has claimed it yet.", "**Ben** completed **Vacuum the stairs**." Under 760px the lead sits on its own line above the sentence.
- **Older:** "Older digests" as an action under the list while there may be more.
- **Empty:** a dashed graphite box in body small: the digests come morning and evening when there's something to say, and while you're on track there usually isn't.
- **The offer:** while the digests don't come to this browser, once, between the head and the digests: a line between two hairlines, "Get these as browser notifications too? They come at the same times, in this browser." with "Turn them on" (led by the bell) and a quiet "Not now", which the browser remembers. Turning them on replaces it with "**Browser notifications are on.** … Change it in Settings."
- **The browser notification:** "Morning digest" or "Evening digest", with the app icon and the first few task titles as its text ("Pay the rent, Problem set 5 and Thesis, and more: 6 things in all."); clicking it opens the digest in the feed. A test is "Test notification", "Your digests will show up like this on Work laptop.", and opens Settings.

### Statistics

How the work went over time (R1–R9), at `/statistics`, in the main column's usual width: a head and filters, a line of links to each section, then the sections one under another, each under its heading in body size (15px, 700): Created and closed, Time against the estimate, How long tasks take, Deadlines, Categories, Age of open tasks, Days of the week. Every chart below follows the first one's rules for scale, figures, pointer, key and table.

- **Head:** the title, a line saying what it counts ("Tasks with sub-tasks count by their sub-tasks."), and beside them the period's figures in the style of Next up's: created, closed, and open now.
- **Filters:** "SHOW" as the lead, the periods as text tabs (4 weeks, 3 months, Year, Everything; 3 months unless asked), then three selects in the filters' style: By week or By month, a category in tree order with its sub-categories, and Everyone's or Mine (Next up's tasks). All kept in the page's query.
- **Chart:** two SVGs between a 2px ink rule and a hairline, like the profile, each under a title in label style ("TASKS CREATED AND CLOSED", "OPEN AT THE END OF EACH WEEK") and over a key of its own, which stay at the left while the two scroll together, its weeks or months filling the column's width down to 48px each (24px on a phone) and scrolling sideways past that, opening on the latest. Each week or month has a pair of columns at most 22px wide (12px on a phone): on the left the tasks created, in Load Grey; on the right those closed, stacked from the axis as completed in ink, skipped in Logged Grey and rejected as a paper box in a 1px ink line drawn inside it, so it is no wider than the others, separated by 0.75px paper strokes. Hairline gridlines at round steps (1, 2 or 5 times a power of ten, at most four gaps) carry their figures at the left in 12px graphite at 80% width, pinned there on paper (down to the axis) while the weeks scroll under them; the axis is a 1px ink line, with each week's Monday ("16 Nov") or each month's short name under it, every so many when they would crowd, the latest always named. Under it, on a strip of its own with the same weeks or months and its own scale from 0, its hairlines at round steps up to six gaps (a figure on every other one where they would come closer than 16px), the tasks open at the end of each run as a 1.5px ink line through 3px ink dots. There is no second scale on one chart.
- **Pointer:** the week or month under it takes the pink wash across both the columns and the strip, its name turns ink, and a line under the chart names it with its figures ("Week of 26 Oct: 4 created, 1 completed, 1 rejected, 1 skipped, 23 open"). The line is one line high, empty or not, cut short with an ellipsis where it doesn't fit, so nothing under it moves. Only the weeks and months take the pointer.
- **Keys and table:** the key under the columns names created, completed, skipped and rejected, the one under the strip the line of open tasks; "Show as a table", at the right of the line that names the week or month under the pointer, which opens every figure as a read-only table in the Table view's style (numbers right-aligned, the week or month as each row's heading); the sentence for screen readers says the period's totals and how the open tasks changed since its start.
- **Outline:** from 1280px a rail beside the page, as beside Next up (sticky, a hairline at its left, "ON THIS PAGE" as its heading): each section's name in 600 graphite and under it the titles of its charts that are drawn, in body small graphite, each a link that scrolls to it; the section being read has a 2px ink line at its left and its name in ink. Below 1280px it gives way to a line of links under the filters, the sections' names in body small graphite.
- **Time against the estimate:** "AGAINST" as a lead, then First estimate (the default) and Current estimate as text tabs, kept in the query as `?estimate=current`. One drawing with the weeks' names under it: the median of the time logged divided by the estimate as the 1.5px ink line through dots, broken across a week with nothing to count, on a scale from 0× that always reaches 1×, where a dotted 1px ink line marks "as estimated". Under it, BY CATEGORY: a table row for each category with any, sub-categories indented under their parent, the median as an 8px ink dot on a short hairline scale with a dotted 1× tick, its figure ("0.9×"), and how many were over ("4 of 12").
- **How long tasks take:** one drawing of the days from start to done for the tasks completed in each week or month: the median as the ink line through dots, the average as a 1.5px dashed graphite line without them.
- **Deadlines:** one column a week or month, stacked from the axis as done by the deadline in ink and done late as the outlined paper box, like rejected.
- **Categories:** a table in the Table view's style, a row per category in tree order (sub-categories indented and added into their parent), with three columns of bars, each on its own scale: open tasks and hours left in Load Grey, completed in the period in ink, each bar beside its figure, and under 760px above it, as wide as the column.
- **Age of open tasks:** the median and average age as figures in the style of the head's, then six columns in Load Grey (under a week, 1–4 weeks, 1–3, 3–6, 6–12 months, a year or more) up to 30rem wide, which take the pointer and open as a table like the others.
- **Days of the week:** two such drawings side by side (one under the other on a phone): the tasks completed on each day in ink, and the hours logged on each in Logged Grey.
- **Empty:** a body line in graphite when nothing was created or closed and nothing is open; each section has its own line when it has nothing to show ("No task with a deadline was completed in this time.").

### History

The history of changes (H2): `/history` for everything the reader can read (for an admin, the whole server), a category's at `/categories/:id/history` (linked as History beside Sharing and Edit on the category's page, the Inbox's too), the reader's own settings and account at `/settings/history`, and a HISTORY section at the foot of a task's page. At most 46rem wide.

- **Filters (`/history`):** "SHOW" as the filters' lead, then three selects in the filters' style, kept in the page's query: what (Every change, or under Tasks and Categories a kind such as Completed or Shared), where ("in every category" or one, its sub-categories included) and who ("by anyone", "by you", "by Ben"; an admin can pick any account).
- **Day:** a section opened by the 2px ink rule, headed in label style by its day ("TODAY · FRI 30 OCT", "YESTERDAY · THU 29 OCT", "THU 28 MAY"), newest first.
- **Change:** a row with a hairline above: the time in a 52px column (body small, 600, 85% width, graphite), then a sentence in body text with who in bold and what it was about as a 650-weight link to it ("**Ben** completed **Clean the gutters**.", "**You** shared **House** with **Ben**.", "**You** changed your free time."). The server's own changes are signed "eventually", a deleted account's "Someone". In the feed the category follows in body small graphite, kept whole like a notice's.
- **Fields changed:** under the sentence, a two-column list in body small: the field's name in graphite, then what it was in graphite, an arrow, and what it became in ink ("Deadline Fri 6 Nov → *next week*", "Assigned to nobody → Ben"); something just made shows only what it was made with. Values read as they do elsewhere: dates and soft deadlines as next to tasks, estimates in hours, people and categories by name, "a category you can't see" for one the reader can't. Whole settings (a week of free time, the margin's ranges) say only "changed". Under 760px the name sits above its value.
- **On a task's page:** no day headings; the time column is 76px and gives the day over the time, and the title isn't a link to where it already is. It's read again whenever the task changes on the page.
- **More and empty:** "Older changes" under the list while there are more; a dashed graphite box in body small when there's nothing ("No changes here yet.").

### Search

Search (H3) across every task the reader can see, closed ones included.

- **The field:** in the sidebar under quick add, styled like it (40px, raised paper, Field Grey border, ink on focus) with a stroked magnifier and a small boxed "/" key hint that hides on focus. "/" anywhere outside a field focuses it, or the search page's field, or opens the search page on a phone, where the top bar has the magnifier instead. Typing in the sidebar and pressing Enter opens the page; on the page both fields follow the words.
- **The page (`/search?q=`):** the title SEARCH, then the field at most 46rem wide, 48px with an ink border and 16px text, focused as the page opens; results come as the words are typed. Under it the filters: All, Open, Not started yet, Closed as text tabs and the category as a select, all kept in the query.
- **Results:** a body-small graphite line ("**2 tasks** with “dent”, open ones first.", or "The first 50 tasks…" while there are more, with More under the list), then rows opened by the 2px ink rule with a hairline below: the title at 600 linking to the task, the starts of the words typed in it at 800, its category under it in body small graphite, and on the right where it stands ("due *next week*", "starts Mon 2 Nov", "completed Tue 13 Oct", "rejected Thu 28 May"). A closed task's title is graphite at 500, a rejected one's struck through. Under 760px the right-hand part drops under the title.
- **Empty:** a dashed graphite box: before typing, how it works; with nothing found, "Nothing has **dentsit** in its title or description. Every word has to be there; the last one can be the start of a word."

### Webhooks

A webhook's page, `/webhooks/:id`, and a new one at `/webhooks/new` (`?category=` for a category's, `?server` for the server's).

- **Head:** the webhook's name as the title (NEW WEBHOOK for a new one), and a lede saying whose it is and what that sends, with the way back ("Yours: it sends the changes you can read in the history. Back to Settings").
- **The secret:** once, right after it's made or replaced, between two hairlines: "**Its secret.** Copy it now: it isn't shown again." with the `webhook-signature` header named, the secret in a read-only field and "Copy secret" beside it, like an invitation link.
- **Form:** Name, Address (with a hint that each change is sent as a signed POST, to any address), then "Sends" as text tabs, Every change or Only some; Only some shows two groups, each a 650-weight checkbox for all of a kind ("Every change to tasks") over its kinds as checkboxes in a grid of 10rem columns (Added, Changed, Moved, Completed, …), greyed out while all are ticked. Nothing ticked turns into a sentence in ink ("**Nothing to send.** …") and the form isn't sent. A new one of the reader's own adds From (every category or one), the server's From and By; once made, a hint names what it was narrowed to. A made one has the checkbox "**Paused:** send nothing for now.".
- **Deliveries:** a section DELIVERIES with "Send a test" and a line beside it like the notifications test, then rows with a hairline above: an 84px column with what became of it in label style (WAITING and DELIVERED in graphite, RETRYING in ink, FAILED in ink led by a solid 8px square), the kind of change at 600, when on the right, and under them in body small graphite the answer and the tries ("204 · first try", "**503** · tried 3 times, trying again soon", "**Timed out** · gave up after 8 tries").
- **Signing and Deleting:** sections with "Make a new secret" and "Delete this webhook", each asking first with a bold question and a quiet "Keep it".

### Installing and the phone

- **App icon:** the wordmark's lowercase "e" (750, 80% width) in ink, centred on paper and inside the maskable safe zone, so the system's mask never cuts it; the favicon's glyph fills more of its square.
- **The nudge:** on a phone's Next up, under the head, until the app is installed or "Not now" is chosen: a line between two hairlines like the feed's offer, "**Install eventually on this phone** to add tasks from its icon and get your digests as notifications." with "Install" where the browser offers it; on an iPhone "**Add eventually to your Home Screen** …" with "Show me how", which opens the steps in Settings; elsewhere the same line says it's in the browser's menu. In the installed app the same place offers notifications on this device once instead ("Get your digests as notifications on this device? They come at the same times as in the app.").
- **Offline:** the app opens without a connection, from the shell the service worker keeps; where a page would show what the server said, it says "**You're offline.** eventually picks up again once you're back online." instead of blaming the server.

### Icons

18px stroked line icons (1.75 stroke, round caps and joins, `currentColor`, no fill), inline SVG. Never glyphs. The drag grip is six small stroked circles in two columns; notifications are a bell with its clapper as a short arc under it.

## Do's and Don'ts

### Do:

- **Do** keep pink for the selected task and for interaction focus (focus ring, caret, hovered action underline), and use Deep Raspberry whenever pink has to be text.
- **Do** separate with hairlines (1px rule) and open each section with a 2px ink rule.
- **Do** set figures, ranks, hours a day and labels condensed and heavy, and set sentences at full width.
- **Do** keep tabular figures on and right-align numeric columns.
- **Do** distinguish deadline kinds and task states by line form: solid, dashed, dash-dot, hatch, italic, weight.
- **Do** make actions underlined words at least 44px tall.
- **Do** offer one of a few short choices (presets, kinds, phrases) as text tabs with the 2px inset ink bar under the chosen one.
- **Do** show a problem with what was typed as a dashed ink border and a sentence in ink saying why.
- **Do** show category only as a 10px square swatch beside its name.
- **Do** start a drag only from a row's grip, and offer every move it makes as underlined words in the selected task's note.
- **Do** show a tie as the ink bracket around the tied rows, never as repeated rank numbers.
- **Do** use the tokens on `:root` and component-prefixed class names, so the CSS moves into Leptos components unchanged.

### Don't:

- **Don't** use drop shadows, cards, or raised panels to group content.
- **Don't** use filled buttons.
- **Don't** colour priority, urgency or lateness; there are no coloured flags or levels, and over capacity is hatched in ink, not red.
- **Don't** use pink for categories, decoration, headings or status.
- **Don't** let category colour tint text, rows, chart areas or backgrounds.
- **Don't** round corners; the only circles are the compact profile's deadline pins.
- **Don't** set reading text condensed or uppercase.
- **Don't** put a small uppercase label above a heading; labels head lists and columns only.
- **Don't** use emoji or text glyphs as icons.
- **Don't** add dark-theme values until the dark theme is decided.
