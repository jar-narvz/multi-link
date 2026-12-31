//! Board 7c home: words, attention cards, idle sentences and a quiet line.
use crate::{theme::Theme, view};
use multi_link_model::{
    Convention, Harness, LinksReport, MergedRow, OverviewReport, RepoGroup, Row, SessionRow,
};
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
};
use std::collections::HashSet;
use time::UtcOffset;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target<'a> {
    Session(&'a SessionRow),
    Merged(&'a MergedRow),
    Repo(&'a RepoGroup),
    Hidden(&'a RepoGroup),
}
pub fn selectable(report: &OverviewReport) -> Vec<(&str, Target<'_>)> {
    let mut out = Vec::new();
    for g in &report.repos {
        for r in &g.rows {
            match r {
                Row::Session(r) => {
                    out.push((g.repo.as_str(), Target::Session(r)));
                    out.extend(
                        r.children
                            .iter()
                            .map(|c| (g.repo.as_str(), Target::Session(c))),
                    );
                }
                Row::Merged(r) => out.push((g.repo.as_str(), Target::Merged(r))),
            }
        }
    }
    out
}
/// Deterministic home presentation state. The CLI supplies its theme and per-refresh offset.
pub struct HomeOptions<'a> {
    pub links: Option<&'a LinksReport>,
    pub hide_footer: bool,
    pub theme: Theme,
    pub offset: UtcOffset,
    /// Report window; omitted options retain the default two hours.
    pub window: Option<crate::TimeWindow>,
}
impl Default for HomeOptions<'_> {
    fn default() -> Self {
        Self {
            links: None,
            hide_footer: false,
            theme: Theme::from_env(Some("truecolor"), None),
            offset: UtcOffset::UTC,
            window: None,
        }
    }
}
/// Home keeps each session's own Codex rows together before its started-session
/// families. Both drawing and navigation consume this order; folds add no target.
fn all_home_rows(group: &RepoGroup, now: multi_link_model::Timestamp) -> Vec<(&SessionRow, usize)> {
    let rows = view::attention_depth(group, now);
    let owns = |parent: &SessionRow, child: &SessionRow| {
        parent.harness == Harness::Claude
            && child.harness == Harness::Codex
            && parent.children.iter().any(|c| c.id == child.id)
    };
    let mut ordered = Vec::with_capacity(rows.len());
    for &(row, depth) in &rows {
        if rows.iter().any(|(parent, _)| owns(parent, row)) {
            continue;
        }
        ordered.push((row, depth));
        ordered.extend(rows.iter().copied().filter(|(child, _)| owns(row, child)));
    }
    ordered
}

fn home_rows<'a>(
    group: &'a RepoGroup,
    now: multi_link_model::Timestamp,
    folded: &HashSet<String>,
) -> Vec<(&'a SessionRow, usize)> {
    // A folded row takes everything under it along: only folded or ended rows can be
    // there, and an ended one left behind would look like another session's child.
    let mut under = None;
    all_home_rows(group, now)
        .into_iter()
        .filter(|(r, depth)| {
            if under.is_some_and(|top| *depth > top) {
                return false;
            }
            under = folded.contains(&r.id).then_some(*depth);
            under.is_none()
        })
        .collect()
}

/// Restore a folded selection to the nearest retained row in the same home order.
pub(crate) fn nearest_shown<'a>(
    report: &'a OverviewReport,
    repo: &str,
    id: &str,
) -> Option<&'a str> {
    let group = report.repos.iter().find(|g| g.repo == repo)?;
    let folded = view::idle_folds(group, report.now);
    if !folded.contains(id) {
        return None;
    }
    let rows = all_home_rows(group, report.now);
    let from = rows.iter().position(|(r, _)| r.id == id)?;
    let shown = home_rows(group, report.now, &folded);
    rows.iter()
        .enumerate()
        .filter(|(_, (r, _))| shown.iter().any(|(s, _)| s.id == r.id))
        .min_by_key(|(i, _)| (i.abs_diff(from), *i))
        .map(|(_, (r, _))| r.id.as_str())
}

/// Targets follow the rendered blocks: cards, idle sentences, then quiet repos.
pub fn home_targets<'a>(
    report: &'a OverviewReport,
    _: &HomeOptions<'_>,
) -> Vec<(&'a str, Target<'a>)> {
    let mut out = Vec::new();
    for group in ordered_groups(report) {
        let folded = view::idle_folds(group, report.now);
        let rows = home_rows(group, report.now, &folded);
        if rows.is_empty() {
            out.push((group.repo.as_str(), Target::Repo(group)));
        } else {
            out.extend(
                rows.iter()
                    .map(|(r, _)| (group.repo.as_str(), Target::Session(r))),
            );
            // Family links are read from every row, so a folded child still ties its parent.
            let family = all_home_rows(group, report.now);
            if view::sessions(group).any(|r| {
                !folded.contains(&r.id)
                    && !view::folded_run(group, r, report.now)
                    && other_session(r, &family, report.now)
            }) {
                out.push((group.repo.as_str(), Target::Hidden(group)));
            }
        }
    }
    out
}
pub fn selectable_home<'a>(
    report: &'a OverviewReport,
    _expanded: &HashSet<String>,
) -> Vec<(&'a str, Target<'a>)> {
    home_targets(report, &HomeOptions::default())
}
/// Drawn rows, idle folds and finished-run lines never count as hidden sessions.
fn other_session(
    row: &SessionRow,
    shown: &[(&SessionRow, usize)],
    now: multi_link_model::Timestamp,
) -> bool {
    !row.imported
        && multi_link_model::rules::row_visible(row, now)
        && !shown.iter().any(|(r, _)| r.id == row.id)
}

fn category(g: &RepoGroup, now: multi_link_model::Timestamp) -> u8 {
    if !view::attention(g, now).is_empty() {
        0
    } else if view::sessions(g)
        .any(|r| multi_link_model::rules::row_visible(r, now) && !r.activity.is_empty())
    {
        1
    } else {
        2
    }
}
/// Quiet lines last; before them, repos where only ended sessions are left (K8, as the
/// menu ranks them). An ended parent stays drawn for its run but is nothing to follow up.
fn place(g: &RepoGroup, now: multi_link_model::Timestamp) -> u8 {
    use multi_link_model::{Status, rules::box_status};
    match category(g, now) {
        2 => 3,
        _ if matches!(
            box_status(view::box_rows(g, now), now),
            Status::Ended | Status::Unknown
        ) =>
        {
            2
        }
        kind => kind,
    }
}
fn ordered_groups(report: &OverviewReport) -> Vec<&RepoGroup> {
    (0..4)
        .flat_map(|kind| {
            report.repos.iter().filter(move |g| {
                view::sessions(g).any(|r| multi_link_model::rules::row_visible(r, report.now))
                    && place(g, report.now) == kind
            })
        })
        .collect()
}
/// Word-boundary truncation, measuring terminal cells rather than bytes.
pub fn fit(text: &str, width: usize) -> String {
    if Span::raw(text).width() <= width {
        return text.into();
    }
    if width == 0 {
        return String::new();
    }
    let mut end = 0;
    for (index, ch) in text.char_indices() {
        if ch.is_whitespace() && Span::raw(text[..index].trim_end()).width() < width {
            end = index;
        }
    }
    // No space to cut at, or one so early that most of the width would stay empty.
    if Span::raw(text[..end].trim_end()).width() * 2 < width {
        return crate::graph::cut(text, width);
    }
    let mut prefix = text[..end].trim_end();
    while let Some(trimmed) = prefix
        .strip_suffix('·')
        .or_else(|| prefix.strip_suffix('→'))
    {
        prefix = trimmed.trim_end();
    }
    format!("{prefix}…")
}
#[cfg(test)]
pub(crate) fn plan(g: &RepoGroup) -> String {
    let (base, suffix) = plan_parts(g);
    base + suffix.as_deref().unwrap_or("")
}
/// U5: the header fitted to `width` cells, cutting the step title before the hand-off suffix.
pub(crate) fn plan_fit(g: &RepoGroup, width: usize) -> String {
    let (base, suffix) = plan_parts(g);
    let Some(suffix) = suffix else {
        return fit(&base, width);
    };
    let whole = format!("{base}{suffix}");
    let suffix_width = Span::raw(suffix.as_str()).width();
    if Span::raw(whole.as_str()).width() <= width || suffix_width + 2 > width {
        return fit(&whole, width);
    }
    fit(&base, width - suffix_width) + &suffix
}
fn plan_parts(g: &RepoGroup) -> (String, Option<String>) {
    let label = match g.plan.convention {
        Convention::Missing => "no PLAN.md".into(),
        Convention::Unsupported => "PLAN.md not in the step format".into(),
        Convention::Supported => g.plan.latest_step.as_ref().map_or_else(
            || "no step logged yet".into(),
            |s| {
                format!(
                    "step {}{}",
                    s.id,
                    s.title.as_ref().map_or(String::new(), |t| format!(" {t}"))
                )
            },
        ),
    };
    if let Some(step) = g
        .latest_tagged_handoff
        .as_ref()
        .or(g.latest_handoff.as_ref())
        .and_then(|l| l.step.as_deref())
        && g.plan.latest_step.as_ref().map(|s| s.id.as_str()) != Some(step)
    {
        return (label, Some(format!(" · latest hand-off step {step}")));
    }
    (label, None)
}
fn segment(s: impl Into<String>, fg: Color, bg: Color, bold: bool) -> Span<'static> {
    Span::styled(
        s.into(),
        Style::default().fg(fg).bg(bg).add_modifier(if bold {
            Modifier::BOLD
        } else {
            Modifier::empty()
        }),
    )
}
fn write(buf: &mut Buffer, x: u16, y: u16, text: &str, width: u16, fg: Color, bg: Color) {
    buf.set_stringn(
        x,
        y,
        fit(text, usize::from(width)),
        usize::from(width),
        Style::default().fg(fg).bg(bg),
    );
}

fn label_fit(text: &str, width: usize) -> String {
    if let Some(title) = text.strip_suffix(" · likely") {
        let suffix = " · likely";
        let suffix_width = Span::raw(suffix).width();
        if width >= suffix_width {
            return label_fit(title, width - suffix_width) + suffix;
        }
    }
    if let Some(prompt) = text.strip_prefix('“').and_then(|s| s.strip_suffix('”')) {
        if width < 3 {
            return fit(text, width);
        }
        format!("“{}”", fit(prompt, width - 2))
    } else {
        fit(text, width)
    }
}
fn draw_spans(buf: &mut Buffer, x: u16, y: u16, spans: Vec<Span<'static>>, width: u16) {
    buf.set_line(x, y, &Line::from(spans), width);
}

pub fn render_home(
    report: &OverviewReport,
    selection: Option<usize>,
    area: Rect,
    buf: &mut Buffer,
) {
    render_home_with_options(report, selection, &HomeOptions::default(), area, buf);
}
pub fn render_home_with_options(
    report: &OverviewReport,
    selection: Option<usize>,
    o: &HomeOptions<'_>,
    area: Rect,
    buf: &mut Buffer,
) {
    let area = area.intersection(buf.area);
    if area.is_empty() {
        return;
    }
    let (w, h, t) = (area.width, area.height, o.theme);
    let capacity = report
        .repos
        .iter()
        .map(|g| {
            // A session with running subagents draws one more line.
            10 + view::sessions(g)
                .map(|r| 1 + usize::from(r.subagents_running.is_some()))
                .sum::<usize>()
        })
        .sum::<usize>()
        + 1;
    let mut body = Buffer::empty(Rect::new(0, 0, w, capacity.min(65500) as u16));
    body.set_style(body.area, Style::default().bg(t.screen));
    let mut y = 0;
    let mut cursor = SelectionCursor {
        requested: selection,
        ..SelectionCursor::default()
    };
    if w >= 10 {
        let groups = ordered_groups(report);
        for g in groups
            .iter()
            .copied()
            .filter(|g| category(g, report.now) < 2)
        {
            y = draw_group(&mut body, y, g, report, o, &mut cursor);
        }

        let quiet: Vec<_> = groups
            .into_iter()
            .filter(|g| category(g, report.now) == 2)
            .collect();
        if !quiet.is_empty() {
            write(&mut body, 3, y, "quiet", 5, t.secondary, t.screen);
            let mut x = 9;
            for (i, g) in quiet.iter().enumerate() {
                let words = if view::sessions(g).all(|r| r.imported) {
                    format!("{} (only Codex Desktop imports)", basename(&g.repo))
                } else {
                    format!(
                        "{} (last active {})",
                        basename(&g.repo),
                        view::clock(g.last_activity, report.now, o.offset)
                    )
                };
                let separator = if i > 0 { " · " } else { "" };
                let words = if x > 9
                    && usize::from(x) + Span::raw(separator).width() + Span::raw(&words).width()
                        > usize::from(w.saturating_sub(2))
                {
                    y += 1;
                    x = 9;
                    words
                } else {
                    format!("{separator}{words}")
                };
                let first = x.min(w - 1);
                let length =
                    Span::raw(fit(&words, usize::from(w.saturating_sub(x + 2)))).width() as u16;
                if cursor.requested == Some(cursor.index) {
                    cursor.columns = Some((first, first + length));
                }
                cursor.mark(y);
                write(
                    &mut body,
                    first,
                    y,
                    &words,
                    w.saturating_sub(x + 2),
                    t.secondary,
                    t.screen,
                );
                x = x.saturating_add(Span::raw(words).width() as u16);
            }
        }
    }
    let mut screen = Buffer::empty(Rect::new(0, 0, w, h));
    screen.set_style(screen.area, Style::default().bg(t.screen));
    draw_header(&mut screen, report, o);
    if h > 1 {
        rule(&mut screen, 1, t);
    }
    let footer_rows = if o.hide_footer { 0 } else { 2 };
    let body_height = h.saturating_sub(3 + footer_rows);
    let offset = cursor.line.map_or(0, |sy: u16| {
        let row_last = sy.saturating_sub(body_height.saturating_sub(1));
        // Nothing below the last target can be selected, so show the end with it.
        if cursor.requested.map(|index| index + 1) == Some(cursor.index) {
            row_last.max((y + 1).saturating_sub(body_height)).min(sy)
        } else {
            row_last
        }
    });
    for dy in 0..body_height {
        if offset + dy >= body.area.height {
            break;
        }
        for x in 0..w {
            screen[(x, dy + 3)] = body[(x, offset + dy)].clone();
            if cursor.line == Some(offset + dy)
                && cursor
                    .columns
                    .is_none_or(|(first, end)| x >= first && x < end)
            {
                screen[(x, dy + 3)].set_bg(t.selected);
            }
        }
    }
    if !o.hide_footer && h >= 2 {
        draw_footer(&mut screen, report, o);
    }
    for dy in 0..h {
        for dx in 0..w {
            buf[(area.x + dx, area.y + dy)] = screen[(dx, dy)].clone();
        }
    }
}
#[derive(Default)]
struct SelectionCursor {
    requested: Option<usize>,
    index: usize,
    line: Option<u16>,
    columns: Option<(u16, u16)>,
}
impl SelectionCursor {
    fn mark(&mut self, y: u16) {
        if self.requested == Some(self.index) {
            self.line = Some(y);
        }
        self.index += 1;
    }
}
fn draw_group(
    body: &mut Buffer,
    mut y: u16,
    g: &RepoGroup,
    report: &OverviewReport,
    o: &HomeOptions<'_>,
    cursor: &mut SelectionCursor,
) -> u16 {
    let (w, t) = (body.area.width, o.theme);
    let folded = view::idle_folds(g, report.now);
    let nested = home_rows(g, report.now, &folded);
    let rows: Vec<_> = nested.iter().map(|(row, _)| *row).collect();
    let card = !rows.is_empty();
    let counted = view::box_rows(g, report.now);
    let status = multi_link_model::rules::box_status(counted.clone(), report.now);
    let bg = t.status_background(status);
    let border = if card {
        t.status_color(status)
    } else {
        t.border
    };
    let inside = if card {
        3 + rows.len()
            + usize::from(!folded.is_empty())
            + rows
                .iter()
                .filter(|r| !view::finished_runs(r, report.now).is_empty())
                .count()
            + rows
                .iter()
                .filter(|r| r.subagents_running.is_some())
                .count()
            + usize::from(g.latest_handoff.is_some())
            + usize::from(!g.concurrency.is_empty())
    } else {
        1
    };
    box_rows(
        body,
        y,
        inside as u16,
        border,
        bg,
        status == multi_link_model::Status::Idle,
    );
    y += 1;
    let name = basename(&g.repo);
    body.set_string(
        3,
        y,
        view::status_glyph(status),
        t.text_style(t.status_color(status), bg),
    );
    // H6 and K6: a long name yields to the counts, but never below 12 cells.
    let name_min = Span::raw(name).width().min(12) as u16;
    let counts = counts_fit(&counted, w.saturating_sub(11 + name_min), t, bg);
    let count_width = spans_width(&counts) as u16;
    let name_budget = if card && count_width > 0 {
        w.saturating_sub(11 + count_width)
    } else {
        w.saturating_sub(12)
    };
    let name = crate::graph::cut(name, usize::from(name_budget));
    body.set_string(
        5,
        y,
        &name,
        t.text_style(t.text, bg).add_modifier(Modifier::BOLD),
    );
    let px = 7 + Span::raw(&name).width() as u16;
    if card {
        draw_counts_and_plan(body, y, g, counts, o, bg, px);
        y += 2;
        let sx = status_column(w, &rows, report, o);
        let mut pending_fold: Option<(&SessionRow, usize)> = None;
        for &(row, depth) in &nested {
            if let Some((parent, parent_depth)) = pending_fold
                && !parent
                    .children
                    .iter()
                    .any(|c| c.harness == Harness::Codex && c.id == row.id)
            {
                y = draw_finished_runs(body, y, (parent, parent_depth), report, o, bg);
                pending_fold = None;
            }
            cursor.mark(y);
            let mut label = view::home_label(g, row);
            if depth > 0
                && row.harness == Harness::Codex
                && view::sessions(g)
                    .find(|p| p.children.iter().any(|c| c.id == row.id))
                    .and_then(|parent| view::placing(row, Some(&parent.id)))
                    .is_some_and(|link| link.r#match == multi_link_model::Match::Heuristic)
            {
                label.push_str(" · likely");
            }
            draw_session(body, y, (row, &label, depth), report, o, bg, sx);
            y += 1;
            if let Some(running) = &row.subagents_running {
                draw_subagents(body, y, (running, depth + 1), report, o, bg, sx);
                y += 1;
            }
            if !view::finished_runs(row, report.now).is_empty() {
                pending_fold = Some((row, depth));
            }
        }
        if let Some(parent) = pending_fold {
            y = draw_finished_runs(body, y, parent, report, o, bg);
        }
        if !g.concurrency.is_empty() {
            let names = g
                .concurrency
                .iter()
                .map(|warning| basename(&warning.cwd))
                .collect::<Vec<_>>()
                .join(", ");
            write(
                body,
                5,
                y,
                &format!("⚠ shared checkout: {names}"),
                w - 9,
                t.warning,
                bg,
            );
            y += 1;
        }
        let family = all_home_rows(g, report.now);
        let rest: Vec<_> = view::sessions(g)
            .filter(|r| {
                !folded.contains(&r.id)
                    && !view::folded_run(g, r, report.now)
                    && other_session(r, &family, report.now)
            })
            .collect();
        if !rest.is_empty() {
            cursor.mark(y);
        }
        let mut summary = activity_summary(&rows, &rest, period(report, o));
        if g.latest_handoff.is_none() {
            summary.push_str(" · no hand-offs");
        }
        write(body, 5, y, &summary, w - 9, t.secondary, bg);
        y += 1;
        if let Some(link) = &g.latest_handoff {
            let words = format!(
                "last hand-off  {} · claude {} · {}",
                view::clock(link.at, report.now, o.offset),
                view::handed(link),
                view::outcome(link, report)
            );
            write(body, 5, y, &words, w - 9, t.secondary, bg);
            y += 1;
        }
        if !folded.is_empty() {
            write(
                body,
                5,
                y,
                &format!("{} more idle", folded.len()),
                w - 9,
                t.secondary,
                bg,
            );
            y += 1;
        }
    } else {
        cursor.mark(y);
        let last = view::sessions(g)
            .filter(|r| !r.imported && multi_link_model::rules::row_visible(r, report.now))
            .flat_map(|r| &r.activity)
            .map(|b| b.to)
            .max();
        let handoff = g.latest_handoff.as_ref().map_or_else(
            || "no hand-offs".into(),
            |l| {
                format!(
                    "claude {} at {}, {}",
                    view::handed(l),
                    view::clock(l.at, report.now, o.offset),
                    view::outcome(l, report)
                )
            },
        );
        write(
            body,
            px,
            y,
            &format!(
                "{} · {} · {handoff}",
                match status {
                    multi_link_model::Status::Unknown => "state unknown",
                    multi_link_model::Status::Ended => "ended",
                    _ => "idle",
                },
                last.map_or_else(
                    || format!("no activity in the last {}", period(report, o)),
                    |at| format!(
                        "last active {}",
                        view::last_active(at, report.now, o.offset)
                    )
                )
            ),
            w.saturating_sub(px + 4),
            t.secondary,
            bg,
        );
        y += 1;
    }
    y += 2;
    y
}
fn draw_finished_runs(
    body: &mut Buffer,
    y: u16,
    (row, depth): (&SessionRow, usize),
    report: &OverviewReport,
    o: &HomeOptions<'_>,
    bg: Color,
) -> u16 {
    let finished = view::finished_runs(row, report.now);
    let latest = finished.iter().filter_map(|r| r.status_since).max();
    let clock = latest
        .map(|at| format!(", last {}", view::clock(at, report.now, o.offset)))
        .unwrap_or_default();
    let likely = finished
        .iter()
        .filter(|r| {
            view::placing(r, Some(&row.id))
                .is_some_and(|l| l.r#match != multi_link_model::Match::Exact)
        })
        .count();
    let uncertain = if likely > 0 {
        format!(" ({likely} likely)")
    } else {
        String::new()
    };
    let text = format!(
        "{} codex run{} finished{uncertain}{clock}",
        finished.len(),
        if finished.len() == 1 { "" } else { "s" }
    );
    let x = 5 + (depth.min(3) * 2) as u16;
    write(
        body,
        x,
        y,
        &text,
        body.area.width.saturating_sub(x + 4),
        o.theme.secondary,
        bg,
    );
    y + 1
}

/// S1: a fact about the session above, not a session: no selection target, no count.
fn draw_subagents(
    buf: &mut Buffer,
    y: u16,
    (running, depth): (&multi_link_model::SubagentsRunning, usize),
    report: &OverviewReport,
    o: &HomeOptions<'_>,
    bg: Color,
    sx: u16,
) {
    let (w, t) = (buf.area.width, o.theme);
    let working = multi_link_model::Status::Working;
    let fg = t.status_color(working);
    let x = 3 + (depth.min(3) * 2) as u16;
    write(buf, x, y, "└", 1, t.secondary, bg);
    write(buf, x + 2, y, view::status_glyph(working), 1, fg, bg);
    write(
        buf,
        x + 4,
        y,
        &view::subagent_words(running.count),
        sx.saturating_sub(x + 6),
        t.text,
        bg,
    );
    let available = usize::from(w.saturating_sub(4 + sx));
    buf.set_stringn(
        sx,
        y,
        fit(&view::subagent_phrase(running.since, report.now), available),
        available,
        t.text_style(fg, bg).add_modifier(Modifier::BOLD),
    );
}

fn count_spans(
    rows: &[(multi_link_model::Status, multi_link_model::Timestamp)],
    t: Theme,
    bg: Color,
) -> Vec<Span<'static>> {
    let mut counts = Vec::new();
    for (status, words) in [
        (multi_link_model::Status::NeedsYou, "needs you"),
        (multi_link_model::Status::Working, "working"),
        (multi_link_model::Status::YourTurn, "done"),
        (multi_link_model::Status::Idle, "idle"),
        (multi_link_model::Status::Stuck, "stuck"),
    ] {
        let n = rows.iter().filter(|(s, _)| *s == status).count();
        if n > 0 {
            if !counts.is_empty() {
                counts.push(segment(" · ", t.secondary, bg, false));
            }
            counts.push(segment(
                format!("{n} {words}"),
                t.status_color(status),
                bg,
                false,
            ));
        }
    }
    counts
}

/// The counts that fit, dropping the least urgent status first.
fn counts_fit(
    rows: &[(multi_link_model::Status, multi_link_model::Timestamp)],
    width: u16,
    t: Theme,
    bg: Color,
) -> Vec<Span<'static>> {
    use multi_link_model::Status;
    let mut rows = rows.to_vec();
    let mut spans = count_spans(&rows, t, bg);
    for status in [
        Status::Idle,
        Status::YourTurn,
        Status::Stuck,
        Status::Working,
        Status::NeedsYou,
    ] {
        if spans_width(&spans) <= usize::from(width) {
            break;
        }
        rows.retain(|(s, _)| *s != status);
        spans = count_spans(&rows, t, bg);
    }
    spans
}

fn draw_counts_and_plan(
    body: &mut Buffer,
    y: u16,
    g: &RepoGroup,
    counts: Vec<Span<'static>>,
    o: &HomeOptions<'_>,
    bg: Color,
    px: u16,
) {
    let (w, t) = (body.area.width, o.theme);
    let rw = spans_width(&counts) as u16;
    let rx = w.saturating_sub(4 + rw);
    if rx > px + 3 {
        let fg = if g.plan.latest_step.is_some() {
            t.text
        } else {
            t.secondary
        };
        let width = rx - px - 2;
        write(body, px, y, &plan_fit(g, usize::from(width)), width, fg, bg);
    }
    if rx >= px {
        draw_spans(body, rx, y, counts, rw);
    }
}
fn period(report: &OverviewReport, o: &HomeOptions<'_>) -> String {
    crate::timeline::period(
        o.window
            .unwrap_or_else(|| crate::TimeWindow::default_for(report)),
    )
}

fn activity_summary(rows: &[&SessionRow], rest: &[&SessionRow], period: String) -> String {
    if rest.is_empty() {
        let bursts: Vec<_> = rows.iter().flat_map(|r| &r.activity).collect();
        if bursts.is_empty() {
            return format!("no activity in the last {period}");
        }
        let ms = bursts
            .iter()
            .map(|b| b.to.epoch_ms() - b.from.epoch_ms())
            .sum();
        format!(
            "active about {} min in the last {period}, in {} stretch{}",
            view::minutes(ms),
            bursts.len(),
            if bursts.len() == 1 { "" } else { "es" }
        )
    } else {
        let active = rest.iter().filter(|r| !r.activity.is_empty()).count();
        let n = rest.len();
        let plural = if n == 1 { "" } else { "s" };
        if active == 0 {
            format!("{n} older session{plural}, none active in the last {period} · enter shows all")
        } else {
            format!(
                "{n} other session{plural}, {active} active in the last {period} · enter shows all"
            )
        }
    }
}
fn box_rows(buf: &mut Buffer, y: u16, inside: u16, border: Color, bg: Color, idle: bool) {
    let horizontal = if idle { "┄" } else { "─" };
    let vertical = if idle { "┊" } else { "│" };
    let w = buf.area.width;
    for (dy, left, right) in [(0, "╭", "╮"), (inside + 1, "╰", "╯")] {
        buf.set_string(
            1,
            y + dy,
            format!("{left}{}{right}", horizontal.repeat(usize::from(w - 4))),
            Style::default().fg(border),
        );
    }
    for dy in 1..=inside {
        buf.set_style(Rect::new(2, y + dy, w - 4, 1), Style::default().bg(bg));
        for x in [1, w - 2] {
            buf[(x, y + dy)].set_symbol(vertical).set_fg(border);
        }
    }
}
fn session_branch(row: &SessionRow, w: u16, phrase_width: u16) -> String {
    let branch = if w >= 80 { view::place(row) } else { "" };
    // Three label cells retain a quoted ellipsis; only then may the branch shrink.
    let branch_budget = w.saturating_sub(4 + 20 + phrase_width + 2);
    let width = usize::from((w / 6).min(branch_budget));
    place_fit(branch, width)
}
/// U6: a worktree place keeps its folder name when cut (`worktree x` › `wt x` › `wt x…`).
pub(crate) fn place_fit(place: &str, width: usize) -> String {
    let Some(folder) = place.strip_prefix("worktree ") else {
        return fit(place, width);
    };
    if Span::raw(place).width() <= width {
        return place.into();
    }
    let short = format!("wt {folder}");
    if Span::raw(short.as_str()).width() <= width || width < 5 {
        return fit(&short, width);
    }
    let mut out = String::new();
    for ch in short.chars() {
        let next = format!("{out}{ch}");
        if Span::raw(next.as_str()).width() + 1 > width {
            break;
        }
        out = next;
    }
    out + "…"
}
fn status_column(
    w: u16,
    rows: &[&SessionRow],
    report: &OverviewReport,
    o: &HomeOptions<'_>,
) -> u16 {
    let preferred = if w >= 120 {
        66
    } else if w >= 80 {
        w / 2 + 6
    } else {
        w / 2
    };
    // Reserve every row's phrase and branch before assigning one label budget to the card.
    rows.iter().fold(preferred, |sx, row| {
        let phrase_width = Span::raw(view::status(row, report.now, o.offset)).width() as u16;
        let branch = session_branch(row, w, phrase_width);
        let end = w.saturating_sub(
            4 + Span::raw(&branch).width() as u16 + u16::from(!branch.is_empty()) * 2,
        );
        let sx = sx.min(end.saturating_sub(phrase_width).max(20.min(end)));
        let Some(running) = &row.subagents_running else {
            return sx;
        };
        let phrase = view::subagent_phrase(running.since, report.now);
        let end = w.saturating_sub(4);
        sx.min(
            end.saturating_sub(Span::raw(phrase).width() as u16)
                .max(20.min(end)),
        )
    })
}
fn draw_session(
    buf: &mut Buffer,
    y: u16,
    (row, label, depth): (&SessionRow, &str, usize),
    report: &OverviewReport,
    o: &HomeOptions<'_>,
    bg: Color,
    sx: u16,
) {
    let (w, t) = (buf.area.width, o.theme);
    let fg = t.status_color(row.status);
    let indent = (depth.min(3) * 2) as u16;
    if depth > 0 {
        write(buf, 3 + indent, y, "└", 1, t.secondary, bg);
    }
    let shift = indent + if depth > 0 { 2 } else { 0 };
    write(buf, 3 + shift, y, view::status_glyph(row.status), 1, fg, bg);
    let harness = if row.harness == Harness::Claude {
        "claude"
    } else {
        "codex"
    };
    write(
        buf,
        5 + shift,
        y,
        harness,
        6,
        if row.harness == Harness::Claude {
            t.claude
        } else {
            t.codex
        },
        bg,
    );
    let phrase = view::status(row, report.now, o.offset);
    let branch = session_branch(row, w, Span::raw(&phrase).width() as u16);
    let bw = Span::raw(&branch).width() as u16;
    let bx = w.saturating_sub(4 + bw);
    let label = label_fit(label, usize::from(sx.saturating_sub(17 + shift)));
    write(
        buf,
        15 + shift,
        y,
        &label,
        sx.saturating_sub(17 + shift),
        t.text,
        bg,
    );
    let available = bx.saturating_sub(sx + u16::from(!branch.is_empty()) * 2);
    let phrase = fit(&phrase, usize::from(available));
    buf.set_stringn(
        sx,
        y,
        phrase,
        usize::from(available),
        t.text_style(fg, bg).add_modifier(Modifier::BOLD),
    );
    if !branch.is_empty() {
        write(buf, bx, y, &branch, bw, t.secondary, bg);
    }
}
fn rule(buf: &mut Buffer, y: u16, t: Theme) {
    let w = buf.area.width;
    if w > 2 {
        buf.set_string(
            1,
            y,
            "─".repeat(usize::from(w - 2)),
            t.text_style(t.border, t.screen),
        );
    }
}
pub(crate) fn basename(path: &str) -> &str {
    path.trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or(path)
}
/// A header part is indivisible; related counts share a separator when both survive.
struct HeaderPart {
    span: Span<'static>,
    group: u8,
    drop_priority: u8,
}
fn header_spans(parts: &[HeaderPart], theme: Theme) -> Vec<Span<'static>> {
    let mut spans = Vec::new();
    for (index, part) in parts.iter().enumerate() {
        if index > 0 {
            spans.push(segment(
                if parts[index - 1].group == part.group {
                    " · "
                } else {
                    "   "
                },
                theme.secondary,
                theme.screen,
                false,
            ));
        }
        spans.push(part.span.clone());
    }
    spans
}
fn spans_width(spans: &[Span<'_>]) -> usize {
    spans.iter().map(Span::width).sum()
}
fn draw_header(screen: &mut Buffer, report: &OverviewReport, o: &HomeOptions<'_>) {
    let w = screen.area.width;
    let t = o.theme;
    let all: Vec<_> = report
        .repos
        .iter()
        .flat_map(|g| view::box_rows(g, report.now))
        .collect();
    use multi_link_model::Status;
    let n = |s| all.iter().filter(|(status, _)| *status == s).count();
    let mut parts = Vec::new();
    let mut add = |text: String, fg, bold, group, drop_priority| {
        parts.push(HeaderPart {
            span: segment(text, fg, t.screen, bold),
            group,
            drop_priority,
        })
    };
    add(
        format!("All repos · last {}", period(report, o)),
        t.text,
        true,
        0,
        6,
    );
    if n(Status::NeedsYou) > 0 {
        add(
            format!("◆ {} need you", n(Status::NeedsYou)),
            t.needs_you,
            false,
            1,
            8,
        );
    }
    add(
        format!("● {} working", n(Status::Working)),
        t.working,
        false,
        1,
        if n(Status::Working) > 0 { 5 } else { 0 },
    );
    let warnings: usize = report.repos.iter().map(|g| g.concurrency.len()).sum();
    if warnings > 0 {
        add(
            format!("⚠ {warnings} shared checkouts"),
            t.warning,
            false,
            3,
            4,
        );
    }
    add(
        format!("✓ {} done", n(Status::YourTurn)),
        t.done,
        false,
        4,
        if n(Status::YourTurn) > 0 { 3 } else { 0 },
    );
    if n(Status::Idle) > 0 {
        add(format!("◌ {} idle", n(Status::Idle)), t.ended, false, 4, 2);
    }
    if n(Status::Stuck) > 0 {
        add(
            format!("! {} stuck", n(Status::Stuck)),
            t.warning,
            false,
            2,
            7,
        );
    }
    let ended = n(Status::Ended) + n(Status::Unknown);
    if ended > 0 {
        add(
            format!("{ended} ended or unknown"),
            t.secondary,
            false,
            4,
            2,
        );
    }
    add(
        format!("{} repos", ordered_groups(report).len()),
        t.secondary,
        false,
        5,
        1,
    );
    if w >= 80 {
        add(
            format!("{} hand-offs", o.links.map_or(0, |l| l.links.len())),
            t.secondary,
            false,
            5,
            0,
        );
    }
    let needs = if report.hook.records == 0 && n(Status::NeedsYou) == 0 {
        "◆ needs-you partial: no hook records seen".into()
    } else {
        String::new()
    };
    // Compact wording keeps the evidence note readable even when the full sentence cannot fit.
    let needs = if Span::raw(&needs).width() > usize::from(w.saturating_sub(2)) {
        [
            "◆ partial: no hook records",
            "◆ needs-you partial",
            "◆ partial",
            "◆",
        ]
        .into_iter()
        .find(|text| Span::raw(*text).width() <= usize::from(w))
        .unwrap_or("")
        .to_string()
    } else {
        needs
    };
    let nw = Span::raw(&needs).width() as u16;
    let hx = w.saturating_sub(nw + 1);
    let available = if needs.is_empty() {
        w.saturating_sub(2)
    } else {
        hx.saturating_sub(3)
    };
    let mut spans = header_spans(&parts, t);
    while spans_width(&spans) > usize::from(available) && !parts.is_empty() {
        let index = parts
            .iter()
            .enumerate()
            .min_by_key(|(_, p)| p.drop_priority)
            .unwrap()
            .0;
        parts.remove(index);
        spans = header_spans(&parts, t);
    }
    screen.set_line(1.min(w - 1), 0, &Line::from(spans), available);
    if nw > 0 {
        screen.set_stringn(
            hx,
            0,
            needs,
            usize::from(nw),
            t.text_style(t.needs_you, t.screen),
        );
    }
}

fn draw_footer(buf: &mut Buffer, report: &OverviewReport, o: &HomeOptions<'_>) {
    let (w, h, t) = (buf.area.width, buf.area.height, o.theme);
    rule(buf, h - 2, t);
    let imports = report
        .repos
        .iter()
        .flat_map(view::sessions)
        .filter(|r| r.imported)
        .count();
    let tz = format!("times {}", view::offset_label(o.offset));
    let mut note = if imports > 0 {
        format!(
            "{imports} Codex Desktop import{} hidden · {tz}",
            if imports == 1 { "" } else { "s" }
        )
    } else {
        tz.clone()
    };
    let mut keys = vec![
        ("↑↓", "move"),
        ("enter", "repo view"),
        ("o", "open session"),
        ("l", "live"),
        ("q", "quit"),
    ];
    if Span::raw(&note).width() + spans_width(&footer_spans(&keys, t)) + 5 > usize::from(w) {
        note = tz;
    }
    let minimum_keys = footer_spans(&[("↑↓", "move"), ("q", "quit")], t);
    if Span::raw(&note).width() + spans_width(&minimum_keys) + 5 > usize::from(w) {
        note.clear();
    }
    let nw = Span::raw(&note).width() as u16;
    let available = w.saturating_sub(if note.is_empty() { 2 } else { nw + 5 });
    let mut spans = footer_spans(&keys, t);
    while spans_width(&spans) > usize::from(available) && keys.len() > 2 {
        keys.remove(keys.len() - 2);
        spans = footer_spans(&keys, t);
    }
    if spans_width(&spans) <= usize::from(available) {
        buf.set_line(1, h - 1, &Line::from(spans), available);
    }
    if nw + 2 <= w {
        buf.set_string(w - nw - 1, h - 1, note, t.text_style(t.secondary, t.screen));
    }
}
fn footer_spans(keys: &[(&str, &str)], t: Theme) -> Vec<Span<'static>> {
    let mut spans = Vec::new();
    for (i, (key, words)) in keys.iter().enumerate() {
        if i > 0 {
            spans.push(segment("   ", t.secondary, t.screen, false));
        }
        spans.push(segment(*key, t.text, t.screen, false));
        spans.push(segment(format!(" {words}"), t.secondary, t.screen, false));
    }
    spans
}

#[cfg(test)]
mod amendment_tests {
    use super::*;

    #[test]
    fn header_names_different_handoff_without_claiming_progress() {
        let report: OverviewReport = serde_json::from_str(include_str!(
            "../../../fixtures/expected/phase6/overview.json"
        ))
        .unwrap();
        let mut group = report
            .repos
            .into_iter()
            .find(|g| g.latest_handoff.is_some())
            .unwrap();
        group.plan = multi_link_model::Plan {
            convention: Convention::Supported,
            latest_step: Some(multi_link_model::LatestStep {
                id: "8.4a".into(),
                title: None,
                entry: None,
            }),
        };
        group.latest_handoff.as_mut().unwrap().step = Some("8.4b".into());
        assert_eq!(plan(&group), "step 8.4a · latest hand-off step 8.4b");
        group.latest_handoff.as_mut().unwrap().step = Some("8.4a".into());
        assert_eq!(plan(&group), "step 8.4a");
        group.latest_handoff.as_mut().unwrap().step = None;
        assert_eq!(plan(&group), "step 8.4a");
        let mut tagged = group.latest_handoff.clone().unwrap();
        tagged.step = Some("8.4b".into());
        group.latest_tagged_handoff = Some(tagged);
        assert_eq!(plan(&group), "step 8.4a · latest hand-off step 8.4b");
        group.latest_tagged_handoff = None;
        group.latest_handoff = None;
        assert_eq!(plan(&group), "step 8.4a");
    }

    #[test]
    fn header_cuts_the_step_title_before_the_handoff_suffix() {
        let report: OverviewReport = serde_json::from_str(include_str!(
            "../../../fixtures/expected/phase6/overview.json"
        ))
        .unwrap();
        let mut group = report.repos.into_iter().next().unwrap();
        group.plan = multi_link_model::Plan {
            convention: Convention::Supported,
            latest_step: Some(multi_link_model::LatestStep {
                id: "8.4a".into(),
                title: Some("A long synthetic step title that will not fit in the header".into()),
                entry: None,
            }),
        };
        let mut tagged = serde_json::from_str::<multi_link_model::LinksReport>(include_str!(
            "../../../fixtures/expected/links-tagged.json"
        ))
        .unwrap()
        .links
        .remove(0);
        tagged.step = Some("8.4b".into());
        group.latest_tagged_handoff = Some(tagged);
        let fitted = plan_fit(&group, 50);
        assert!(fitted.ends_with(" · latest hand-off step 8.4b"), "{fitted}");
        assert!(fitted.starts_with("step 8.4a"), "{fitted}");
        assert!(Span::raw(fitted.as_str()).width() <= 50, "{fitted}");
        assert_eq!(plan_fit(&group, 200), plan(&group));
        assert!(Span::raw(plan_fit(&group, 10).as_str()).width() <= 10);
    }

    #[test]
    fn worktree_place_keeps_its_folder_when_cut() {
        assert_eq!(place_fit("worktree step-8.4b", 30), "worktree step-8.4b");
        assert_eq!(place_fit("worktree step-8.4b", 16), "wt step-8.4b");
        assert_eq!(place_fit("worktree step-8.4b", 9), "wt step-…");
        assert_eq!(place_fit("main", 16), "main");
        assert!(Span::raw(place_fit("worktree step-8.4b", 3).as_str()).width() <= 3);
    }
}
