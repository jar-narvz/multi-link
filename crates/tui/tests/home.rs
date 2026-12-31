//! Home screen snapshots (design T4): render the overview answer keys and compare with reviewed
//! goldens in `fixtures/expected/tui/`. `UPDATE_SNAPSHOTS=1` rewrites the goldens instead.

mod support;

use std::{fs, path::PathBuf};

use multi_link_model::OverviewReport;
use multi_link_tui::{HomeOptions, render_home_with_options};
use ratatui::{buffer::Buffer, layout::Rect, text::Span};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn load(path: &str) -> OverviewReport {
    let text = fs::read_to_string(repo_root().join(path)).expect("read overview fixture");
    serde_json::from_str(&text).expect("overview fixture is an OverviewReport")
}

/// One line per buffer row, trailing spaces trimmed. A wide character's trailing cell is
/// skipped so the text reads as the terminal shows it.
fn text(buf: &Buffer) -> String {
    let mut out = String::new();
    for y in 0..buf.area.height {
        let mut line = String::new();
        let mut x = 0;
        while x < buf.area.width {
            let symbol = buf[(x, y)].symbol();
            line.push_str(symbol);
            x += Span::raw(symbol).width().max(1) as u16;
        }
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out
}

fn check_snapshot(fixture: &str, golden: &str, width: u16, height: u16) {
    let report = load(fixture);
    let links_path = if fixture.contains("hook") {
        "fixtures/expected/hook/links.json"
    } else {
        "fixtures/expected/links.json"
    };
    let links = if fixture.contains("phase4") {
        // The isolated Phase 4 fixture has no hand-offs (output-schema.md).
        multi_link_model::LinksReport {
            links: vec![],
            unparented: vec![],
        }
    } else {
        serde_json::from_str(&fs::read_to_string(repo_root().join(links_path)).unwrap()).unwrap()
    };
    let options = HomeOptions {
        links: Some(&links),
        ..HomeOptions::default()
    };
    let area = Rect::new(0, 0, width, height);
    let mut buf = Buffer::empty(area);
    render_home_with_options(&report, None, &options, area, &mut buf);
    support::check_styles(
        &buf,
        &repo_root()
            .join("fixtures/expected/tui")
            .join(golden.replace(".txt", ".styles.txt")),
    );
    let rendered = text(&buf);
    let path = repo_root().join("fixtures/expected/tui").join(golden);
    if std::env::var_os("UPDATE_SNAPSHOTS").is_some_and(|value| value == "1") {
        fs::write(&path, &rendered).expect("write golden");
        return;
    }
    let expected = fs::read_to_string(&path)
        .unwrap_or_else(|_| panic!("missing golden {golden}; run with UPDATE_SNAPSHOTS=1"));
    assert_eq!(
        rendered,
        support::phase29_expected(golden, &expected),
        "{golden} differs from the render"
    );
}

#[test]
fn home_snapshot_100x30() {
    check_snapshot("fixtures/expected/overview.json", "home.txt", 100, 30);
}

#[test]
fn home_hook_snapshot_100x30() {
    check_snapshot(
        "fixtures/expected/hook/overview.json",
        "home-hook.txt",
        100,
        30,
    );
}

#[test]
fn home_phase4_snapshot_160x30() {
    check_snapshot(
        "fixtures/expected/phase4/overview.json",
        "home-phase4.txt",
        160,
        30,
    );
}

#[test]
fn home_full_snapshot_100x80() {
    check_snapshot("fixtures/expected/overview.json", "home-full.txt", 100, 80);
}

#[test]
fn home_hook_full_snapshot_100x80() {
    check_snapshot(
        "fixtures/expected/hook/overview.json",
        "home-hook-full.txt",
        100,
        80,
    );
}

fn phase6() -> OverviewReport {
    load("fixtures/expected/phase6/overview.json")
}
fn options() -> HomeOptions<'static> {
    HomeOptions {
        offset: time::UtcOffset::from_hms(-8, 0, 0).unwrap(),
        ..HomeOptions::default()
    }
}
fn render(report: &OverviewReport, width: u16, height: u16, selection: Option<usize>) -> Buffer {
    let links = multi_link_model::LinksReport {
        links: report
            .repos
            .iter()
            .filter_map(|g| g.latest_handoff.clone())
            .collect(),
        unparented: vec![],
    };
    let area = Rect::new(0, 0, width, height);
    let mut buf = Buffer::empty(area);
    render_home_with_options(
        report,
        selection,
        &HomeOptions {
            links: Some(&links),
            ..options()
        },
        area,
        &mut buf,
    );
    buf
}

fn assert_card_status(
    states: &[(multi_link_model::State, multi_link_model::Status)],
    glyph: &str,
    border: ratatui::style::Color,
    tint: ratatui::style::Color,
) {
    use multi_link_model::Row;
    let mut report = phase6();
    report.repos.truncate(1);
    let group = &mut report.repos[0];
    let template = multi_link_tui::view::sessions(group)
        .next()
        .unwrap()
        .clone();
    group.latest_handoff = None;
    group.rows = states
        .iter()
        .enumerate()
        .map(|(i, &(state, status))| {
            let mut row = template.clone();
            row.id = format!("row-{i}");
            row.state = state;
            row.status = status;
            row.last_activity = if status == multi_link_model::Status::NeedsYou {
                report.now
            } else {
                multi_link_model::Timestamp::from_epoch_ms(report.now.epoch_ms() - 60_000).unwrap()
            };
            row.status_since = Some(row.last_activity);
            row.title = Some(format!("session {i}"));
            row.children.clear();
            Row::Session(row)
        })
        .collect();
    let expected_order: Vec<_> = (0..states.len()).map(|i| format!("row-{i}")).collect();
    assert_eq!(
        multi_link_tui::view::attention(group, report.now)
            .iter()
            .map(|row| row.id.clone())
            .collect::<Vec<_>>(),
        expected_order
    );
    let buf = render(&report, 120, 40, None);
    assert_eq!(buf[(1, 3)].fg, border, "card border");
    assert_eq!(buf[(2, 4)].bg, tint, "card tint");
    assert_eq!(buf[(3, 4)].symbol(), glyph, "header glyph");
    assert_eq!(buf[(3, 4)].fg, border, "header glyph colour");
    for i in 0..states.len() {
        let line = text(&buf).lines().nth(6 + i).unwrap().to_owned();
        assert!(line.contains(&format!("session {i}")), "{line}");
    }
}

#[test]
fn card_status_working_is_active_now_with_a_done_row() {
    use multi_link_model::{State::*, Status::*};
    let t = options().theme;
    assert_card_status(
        &[(Busy, Working), (multi_link_model::State::Idle, YourTurn)],
        "●",
        t.working,
        t.busy_card,
    );
}

#[test]
fn card_status_working_is_active_now_with_stuck_and_done_rows() {
    use multi_link_model::{State::*, Status::*};
    let t = options().theme;
    assert_card_status(
        &[
            (Busy, Working),
            (Stale, Stuck),
            (multi_link_model::State::Idle, YourTurn),
        ],
        "●",
        t.working,
        t.busy_card,
    );
}

#[test]
fn card_status_needs_you_outranks_every_other_attention_status() {
    use multi_link_model::{State::*, Status::*};
    let t = options().theme;
    assert_card_status(
        &[
            (Waiting, NeedsYou),
            (Busy, Working),
            (Stale, Stuck),
            (multi_link_model::State::Idle, YourTurn),
        ],
        "◆",
        t.needs_you,
        t.waiting_card,
    );
}

#[test]
fn card_status_working_only_stays_working() {
    use multi_link_model::{State::*, Status::*};
    let t = options().theme;
    assert_card_status(&[(Busy, Working)], "●", t.working, t.busy_card);
}
#[test]
fn phase6_matches_immutable_text_and_styles() {
    let buf = render(&phase6(), 120, 40, None);
    let dir = repo_root().join("fixtures/expected/tui");
    assert_eq!(
        text(&buf),
        support::snapshot(&dir.join("home-phase6.txt"), &text(&buf))
    );
    assert_eq!(
        support::dump_styles(&buf),
        support::snapshot(
            &dir.join("home-phase6.styles.txt"),
            &support::dump_styles(&buf)
        )
    );
}
#[test]
fn widths_keep_words_quotes_and_scroll_selected_rows() {
    let report = phase6();
    for width in [120, 100, 80, 60] {
        let buf = render(&report, width, 40, None);
        let screen = text(&buf);
        assert!(screen.contains("q quit"));
        assert!(!screen.contains("·…"));
        assert!(!screen.contains(['█', '━']));
        assert!(!screen.contains("step ?"));
        for line in screen.lines() {
            assert!(Span::raw(line).width() <= usize::from(width));
            assert_eq!(
                line.matches('“').count(),
                line.matches('”').count(),
                "{line}"
            );
        }
        let scrolled = render(&report, width, 10, Some(3));
        assert!(text(&scrolled).contains("claude"));
        assert!((3..8).any(|y| scrolled[(3, y)].bg == options().theme.selected));
    }
}
#[test]
fn imports_yesterday_waiting_and_rest_counts() {
    let screen = text(&render(&phase6(), 120, 80, None));
    assert!(screen.contains("approve · 29 h"));
    assert!(screen.contains("active about 19 min in the last 2h, in 5 stretches"));
    assert!(!screen.contains("other sessions"));
    assert!(!screen.contains("repo-t (only Codex Desktop imports)"));
    assert!(screen.contains("2 Codex Desktop imports hidden"));
    assert!(screen.contains("✓ 2 done · ◌ 2 idle"));
    assert!(!screen.contains("or unknown"));
}
#[test]
fn no_color_preserves_every_word_and_glyph() {
    let report = phase6();
    let area = Rect::new(0, 0, 120, 40);
    let mut buf = Buffer::empty(area);
    let color = render(&report, 120, 40, None);
    let links = multi_link_model::LinksReport {
        links: report
            .repos
            .iter()
            .filter_map(|g| g.latest_handoff.clone())
            .collect(),
        unparented: vec![],
    };
    render_home_with_options(
        &report,
        None,
        &HomeOptions {
            links: Some(&links),
            theme: multi_link_tui::theme::Theme::from_env(
                Some("truecolor"),
                Some(std::ffi::OsStr::new("1")),
            ),
            ..options()
        },
        area,
        &mut buf,
    );
    assert_eq!(text(&buf), text(&color));
    assert!(
        buf.content
            .iter()
            .all(|c| c.fg == ratatui::style::Color::Reset && c.bg == ratatui::style::Color::Reset)
    );
}
#[test]
fn small_and_offset_areas_are_safe() {
    for (w, h) in [
        (0, 0),
        (0, 5),
        (1, 1),
        (2, 2),
        (3, 3),
        (5, 10),
        (7, 3),
        (10, 1),
        (10, 10),
        (40, 10),
        (60, 3),
    ] {
        let area = Rect::new(7, 3, w, h);
        let mut buf = Buffer::empty(Rect::new(0, 0, 140, 50));
        render_home_with_options(&phase6(), Some(0), &options(), area, &mut buf);
        assert_eq!(buf[(0, 0)].symbol(), " ");
    }
}

#[test]
fn every_target_scrolls_into_view_and_quiet_selection_identifies_one_repo() {
    let report = phase6();
    let targets = multi_link_tui::selectable_home(&report, &Default::default());
    assert_eq!(targets.len(), 7);
    for width in [120, 100, 80, 60] {
        for i in 0..targets.len() {
            let buf = render(&report, width, 10, Some(i));
            assert!(
                (3..8).any(|y| (0..width).any(|x| buf[(x, y)].bg == options().theme.selected)),
                "width {width}, target {i}"
            );
        }
    }
    let selected_words = |buf: &Buffer| {
        (0..buf.area.height)
            .flat_map(|y| (0..buf.area.width).map(move |x| (x, y)))
            .filter(|&(x, y)| buf[(x, y)].bg == options().theme.selected)
            .map(|(x, y)| buf[(x, y)].symbol())
            .collect::<String>()
    };
    assert!(
        targets
            .iter()
            .all(|(repo, _)| !repo.ends_with("repo-s") && !repo.ends_with("repo-t"))
    );
    let done = targets
        .iter()
        .position(|(_, target)| {
            matches!(target,
        multi_link_tui::Target::Session(row) if row.status == multi_link_model::Status::YourTurn)
        })
        .unwrap();
    assert!(selected_words(&render(&report, 120, 40, Some(done))).contains("done · 1 min"));
}
#[test]
fn unknown_labels_and_untagged_handoffs_do_not_generate_question_marks() {
    let mut report = phase6();
    for group in &mut report.repos {
        for row in &mut group.rows {
            let rows = match row {
                multi_link_model::Row::Session(s) => std::slice::from_mut(s),
                multi_link_model::Row::Merged(m) => m.rows.as_mut_slice(),
            };
            for row in rows {
                row.asked = None;
                row.last_asked = None;
                row.made.clear();
                row.handoffs.clear();
                for child in &mut row.children {
                    child.asked = None;
                    child.last_asked = None;
                    child.handoffs.clear();
                }
            }
        }
        if let Some(link) = &mut group.latest_handoff {
            link.step = None;
        }
    }
    for width in [120, 100, 80, 60] {
        assert!(!text(&render(&report, width, 40, None)).contains('?'));
    }
}

#[test]
fn attention_status_phrases_survive_narrow_widths() {
    let report = phase6();
    for width in [120, 100, 80, 60] {
        let screen = text(&render(&report, width, 80, None));
        let mut lines: Vec<_> = screen
            .lines()
            .filter(|line| line.contains("claude") || line.contains("codex"))
            .collect();
        for row in report
            .repos
            .iter()
            .flat_map(|group| multi_link_tui::view::attention(group, report.now))
        {
            let phrase = multi_link_tui::view::status(row, report.now, options().offset);
            let index = lines
                .iter()
                .position(|line| line.contains(&phrase))
                .unwrap_or_else(|| panic!("width {width}: missing {phrase}"));
            lines.remove(index);
        }
    }
}

#[test]
fn shared_checkout_warnings_have_a_red_header_and_card_row() {
    let report = load("fixtures/expected/overview.json");
    let buf = render(&report, 160, 80, None);
    let screen = text(&buf);
    assert!(
        screen
            .lines()
            .next()
            .unwrap()
            .contains("⚠ 1 shared checkouts")
    );
    let warning_line = screen
        .lines()
        .position(|line| line.contains("⚠ shared checkout: repo-c"))
        .unwrap();
    assert!(
        screen
            .lines()
            .nth(warning_line - 1)
            .unwrap()
            .contains("claude")
    );
    for (y, words) in [
        (0, "⚠ 1 shared checkouts"),
        (warning_line, "⚠ shared checkout: repo-c"),
    ] {
        let line = screen.lines().nth(y).unwrap();
        let byte = line.find(words).unwrap();
        let x = Span::raw(&line[..byte]).width() as u16;
        assert_eq!(buf[(x, y as u16)].fg, options().theme.warning);
    }
    let clean = text(&render(&phase6(), 160, 80, None));
    assert!(!clean.contains("shared checkout"));
}

#[test]
fn footer_at_80_keeps_navigation_before_import_note() {
    let buf = render(&phase6(), 80, 40, None);
    let screen = text(&buf);
    let footer = screen.lines().last().unwrap();
    for words in [
        "↑↓ move",
        "enter repo view",
        "o open session",
        "q quit",
        "times UTC-8",
    ] {
        assert!(footer.contains(words), "missing {words}: {footer}");
    }
    assert!(!footer.contains("imports hidden"));
}

#[test]
fn header_at_100_keeps_working_now_before_shared_checkouts() {
    let report = load("fixtures/expected/overview.json");
    let screen = text(&render(&report, 100, 30, None));
    let header = screen.lines().next().unwrap();
    assert!(header.contains("● 2 working"), "{header}");
    assert!(!header.contains("shared checkouts"), "{header}");
}

#[test]
fn attention_status_columns_align_within_each_card() {
    let report = phase6();
    for width in [120, 80, 60] {
        let screen = text(&render(&report, width, 80, None));
        for group in &report.repos {
            let rows = multi_link_tui::view::attention(group, report.now);
            if rows.is_empty() {
                continue;
            }
            let name = group.repo.rsplit('/').next().unwrap();
            let mut card = screen
                .lines()
                .skip_while(|line| !line.contains(name))
                .take_while(|line| !line.contains('╰'));
            let mut columns = Vec::new();
            for row in rows {
                let phrase = multi_link_tui::view::status(row, report.now, options().offset);
                let line = card
                    .find(|line| line.contains(&phrase))
                    .unwrap_or_else(|| panic!("width {width}, {name}: missing {phrase}"));
                let byte = line.find(&phrase).unwrap();
                columns.push(Span::raw(&line[..byte]).width());
            }
            assert!(
                columns.iter().all(|x| *x == columns[0]),
                "width {width}, {name}: {columns:?}"
            );
            if width == 120 {
                assert_eq!(columns[0], 66, "{name}");
            }
        }
    }
}

#[test]
fn home_names_the_window_in_header_counts_and_activity_summary() {
    let mut report = phase6();
    for hours in [2, 16] {
        let options = HomeOptions {
            window: Some(multi_link_tui::TimeWindow::ending_at(
                report.now,
                std::time::Duration::from_secs(hours * 3600),
            )),
            ..options()
        };
        let area = Rect::new(0, 0, 160, 80);
        let mut buf = Buffer::empty(area);
        render_home_with_options(&report, None, &options, area, &mut buf);
        let screen = text(&buf);
        assert!(screen.contains(&format!("All repos · last {hours}h")));
        assert!(
            screen.contains(&format!(
                "active about 19 min in the last {hours}h, in 5 stretches"
            )),
            "{screen}"
        );
        assert!(
            screen.contains(&format!(
                "active about 13 min in the last {hours}h, in 3 stretches"
            )),
            "{screen}"
        );
        if hours == 16 {
            assert!(!screen.contains("last 2h"));
        }
    }
    // With no activity, drawn rows still do not become hidden sessions.
    for row in &mut report.repos[0].rows {
        if let multi_link_model::Row::Session(row) = row {
            row.activity.clear();
            for child in &mut row.children {
                child.activity.clear();
            }
        }
    }
    let area = Rect::new(0, 0, 160, 80);
    let mut buf = Buffer::empty(area);
    render_home_with_options(
        &report,
        None,
        &HomeOptions {
            window: Some(multi_link_tui::TimeWindow::ending_at(
                report.now,
                std::time::Duration::from_secs(16 * 3600),
            )),
            ..options()
        },
        area,
        &mut buf,
    );
    assert!(
        text(&buf).contains("no activity in the last 16h"),
        "{}",
        text(&buf)
    );
}

#[test]
fn quiet_home_fallback_palettes_match_styled_goldens() {
    use multi_link_tui::theme::Theme;
    let report = load("fixtures/expected/phase29/overview.json");
    for (suffix, theme) in [
        ("256", Theme::from_env(None, None)),
        (
            "nocolor",
            Theme::from_env(None, Some(std::ffi::OsStr::new("1"))),
        ),
    ] {
        let mut b = Buffer::empty(Rect::new(0, 0, 160, 60));
        render_home_with_options(
            &report,
            None,
            &HomeOptions {
                theme,
                ..HomeOptions::default()
            },
            b.area,
            &mut b,
        );
        let dir = repo_root().join("fixtures/expected/tui");
        let styles = support::dump_styles(&b);
        assert_eq!(
            styles,
            support::snapshot(
                &dir.join(format!("quiet-home-{suffix}.styles.txt")),
                &styles
            )
        );
    }
}

#[test]
fn home_started_family_uses_shared_order_depth_and_single_selection() {
    use multi_link_model::{Row, State, Status};
    let mut report = load("fixtures/expected/overview.json");
    report.repos.truncate(1);
    let group = &mut report.repos[0];
    let mut parent = multi_link_tui::view::sessions(group)
        .next()
        .unwrap()
        .clone();
    parent.children.clear();
    parent.id = "parent".into();
    parent.title = Some("Family parent".into());
    parent.state = State::Unknown;
    parent.status = Status::Ended;
    parent.last_activity = report.now;
    parent.started_by = None;
    let mut child = parent.clone();
    child.id = "child".into();
    child.title = Some("Family child".into());
    child.started_by = Some("parent".into());
    let mut grandchild = child.clone();
    grandchild.id = "grandchild".into();
    grandchild.title = Some("Family grandchild".into());
    grandchild.started_by = Some("child".into());
    grandchild.state = State::Busy;
    grandchild.status = Status::Working;
    let mut run = grandchild.clone();
    run.id = "run".into();
    run.harness = multi_link_model::Harness::Codex;
    run.title = Some("Family run".into());
    run.started_by = None;
    grandchild.children.push(run);
    child.children.push(grandchild);
    parent.children.push(child);
    group.rows = vec![Row::Session(parent)];
    let rows = multi_link_tui::view::attention(group, report.now);
    assert_eq!(
        rows.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
        ["parent", "child", "grandchild", "run"]
    );
    let group = &report.repos[0];
    let targets = multi_link_tui::selectable_home(&report, &std::collections::HashSet::new());
    assert_eq!(targets.len(), 4);
    assert_eq!(
        multi_link_tui::view::attention_depth(group, report.now)
            .iter()
            .map(|(r, depth)| (r.id.as_str(), *depth))
            .collect::<Vec<_>>(),
        [("parent", 0), ("child", 1), ("grandchild", 2), ("run", 3)]
    );
    // Refresh moves the selected grandchild from flat urgency order into its
    // family without changing which id the open action addresses.
    use crossterm::event::KeyCode;
    use multi_link_tui::{App, Effect, Event, Refresh};
    let refresh = |overview| {
        Event::Refresh(Ok(Box::new(Refresh {
            overview,
            links: multi_link_model::LinksReport {
                links: vec![],
                unparented: vec![],
            },
            diagnostics: String::new(),
            live: None,
            graph: None,
            graph_live: vec![],
            graph_steps: vec![],
            codex_steps: Default::default(),
            started_steps: Default::default(),
        })))
    };
    let mut flat = report.clone();
    flat.repos[0].rows = multi_link_tui::view::sessions(&report.repos[0])
        .map(|row| {
            let mut row = row.clone();
            row.children.clear();
            row.started_by = None;
            multi_link_model::Row::Session(row)
        })
        .collect();
    let mut app = App::default();
    app.update(refresh(flat));
    app.update(refresh(report.clone()));
    assert_eq!(app.selection, 2);
    assert_eq!(
        app.update(Event::Key(KeyCode::Char('o'))),
        [Effect::FreshOpen {
            id: "grandchild".into(),
            fork: false
        }]
    );
    for width in [80, 120] {
        let area = Rect::new(0, 0, width, 30);
        let mut buf = Buffer::empty(area);
        render_home_with_options(&report, Some(2), &HomeOptions::default(), area, &mut buf);
        let rendered = text(&buf);
        assert!(rendered.contains("└ ○ claude"), "{rendered}");
        assert!(rendered.contains("└ ● claude"), "{rendered}");
        assert!(rendered.contains("└ ● codex"), "{rendered}");
        assert!(rendered.contains("working"));
        assert_eq!(
            buf[(1, 3)].fg,
            HomeOptions::default().theme.working,
            "nested work owns the border"
        );
        assert!(rendered.contains("2 working"), "{rendered}");
        assert!(!rendered.contains("other session"));
    }
}

#[test]
fn nested_codex_runs_share_counts_labels_and_fold_only_after_done() {
    use multi_link_model::{State, Status};
    for (status, words, glyph) in [
        (Status::Working, "1 working", "●"),
        (Status::NeedsYou, "1 needs you", "◆"),
        (Status::YourTurn, "2 done", "✓"),
        (Status::Idle, "1 done", "◌"),
        (Status::Ended, "1 done", "○"),
    ] {
        let mut report = phase6();
        report.repos.retain(|g| g.repo.ends_with("repo-r"));
        let group = &mut report.repos[0];
        let mut parent = multi_link_tui::view::sessions(group)
            .find(|r| r.id.ends_with("6011"))
            .unwrap()
            .clone();
        let mut run = parent.children.remove(0);
        parent.status = Status::YourTurn;
        parent.state = State::Idle;
        run.status = status;
        run.state = match status {
            Status::Working => State::Busy,
            Status::NeedsYou => State::Waiting,
            _ => State::Unknown,
        };
        group.rows = vec![multi_link_model::Row::Session(parent)];
        if let multi_link_model::Row::Session(parent) = &mut group.rows[0] {
            parent.children = vec![run];
        }
        for width in [80, 120] {
            let buf = render(&report, width, 24, None);
            let screen = text(&buf);
            assert!(screen.contains(words), "{screen}");
            if matches!(status, Status::Idle | Status::Ended) {
                assert!(screen.contains("1 codex run finished"), "{screen}");
                assert!(!screen.contains("└"), "{screen}");
            } else {
                assert!(screen.contains(&format!("└ {glyph} codex")), "{screen}");
                assert!(screen.contains(" · likely"), "{screen}");
            }
        }
    }
}

#[test]
fn finished_run_lines_follow_own_runs_before_started_sessions_at_every_depth() {
    use multi_link_model::{Harness, Row, State, Status};
    use multi_link_tui::Target;
    for depth in 0..=5 {
        let mut report = phase6();
        report.repos.truncate(1);
        let group = &mut report.repos[0];
        let template = multi_link_tui::view::sessions(group)
            .next()
            .unwrap()
            .clone();
        let make = |id: &str, harness, status, parent: Option<&str>| {
            let mut row = template.clone();
            row.id = id.into();
            row.title = Some(format!("[{id}]"));
            row.harness = harness;
            row.status = status;
            row.state = if status == Status::Working {
                State::Busy
            } else {
                State::Idle
            };
            row.started_by = parent.map(str::to_owned);
            row.last_activity = report.now;
            row.status_since = Some(report.now);
            row.children.clear();
            row.handoffs.clear();
            row.made.clear();
            row.imported = false;
            row
        };
        let mut child = make("child", Harness::Claude, Status::YourTurn, Some("parent"));
        child.children = vec![
            make("grand", Harness::Claude, Status::YourTurn, Some("child")),
            make("child-fold", Harness::Codex, Status::Idle, None),
            make("child-run", Harness::Codex, Status::Working, None),
        ];
        let mut parent = make("parent", Harness::Claude, Status::YourTurn, None);
        parent.children = vec![
            child,
            make("fold-a", Harness::Codex, Status::Idle, None),
            make("done-run", Harness::Codex, Status::YourTurn, None),
            make("fold-b", Harness::Codex, Status::Idle, None),
            make("work-run", Harness::Codex, Status::Working, None),
        ];
        for level in (0..depth).rev() {
            let mut wrapper = make(
                &format!("root-{level}"),
                Harness::Claude,
                Status::YourTurn,
                None,
            );
            parent.started_by = Some(wrapper.id.clone());
            wrapper.children = vec![parent];
            parent = wrapper;
        }
        group.rows = vec![Row::Session(parent)];
        group.latest_handoff = None;
        group.latest_tagged_handoff = None;
        group.concurrency.clear();
        let mut expected: Vec<String> = (0..depth).map(|i| format!("root-{i}")).collect();
        expected.extend(
            [
                "parent",
                "work-run",
                "done-run",
                "child",
                "child-run",
                "grand",
            ]
            .map(str::to_owned),
        );
        let targets = multi_link_tui::selectable_home(&report, &Default::default());
        let ids: Vec<_> = targets
            .iter()
            .map(|(_, target)| match target {
                Target::Session(row) => row.id.as_str(),
                _ => panic!("a fold must not add a target"),
            })
            .collect();
        // The expected order is independent of the original urgency order: the
        // parent's done run must precede the working started-child family too.
        for width in [80, 120] {
            let buf = render(&report, width, 100, None);
            let screen = text(&buf);
            let lines: Vec<_> = screen.lines().collect();
            let drawn: Vec<_> = lines
                .iter()
                .filter(|line| line.contains('['))
                .map(|line| line.split('[').nth(1).unwrap().split(']').next().unwrap())
                .collect();
            // Only row titles contain square brackets in this synthetic report.
            assert_eq!(drawn, expected, "depth {depth}, width {width}:\n{screen}");
            assert_eq!(ids, expected);
            let position =
                |token: &str| lines.iter().position(|line| line.contains(token)).unwrap();
            assert_eq!(
                position("2 codex runs finished"),
                position("[done-run]") + 1
            );
            assert_eq!(position("[child]"), position("2 codex runs finished") + 1);
            assert_eq!(
                position("1 codex run finished"),
                position("[child-run]") + 1
            );
            assert_eq!(position("[grand]"), position("1 codex run finished") + 1);
            assert_eq!(
                lines
                    .iter()
                    .filter(|line| line.contains("codex run") && line.contains("finished"))
                    .count(),
                2
            );
            assert_eq!(
                buf[(1, 15 + depth as u16)].symbol(),
                "╰",
                "box height must include each fold once"
            );
            for (index, id) in expected.iter().enumerate() {
                for height in [10, 100] {
                    let selected = render(&report, width, height, Some(index));
                    let selected_text = text(&selected);
                    let selected_lines: Vec<_> = (3..height - 2)
                        .filter(|&y| selected[(3, y)].bg == options().theme.selected)
                        .collect();
                    assert_eq!(selected_lines.len(), 1);
                    assert!(
                        selected_text
                            .lines()
                            .nth(selected_lines[0] as usize)
                            .unwrap()
                            .contains(&format!("[{id}]")),
                        "depth {depth}, width {width}, height {height}, target {id}:\n{selected_text}"
                    );
                }
            }
        }
    }
}

#[test]
fn idle_cap_draws_one_last_dim_line_and_skips_selection_and_other_sessions() {
    use multi_link_model::{Row, Status};
    let mut report = load("fixtures/expected/overview.json");
    report.repos.truncate(1);
    let base = multi_link_tui::view::sessions(&report.repos[0])
        .next()
        .unwrap()
        .clone();
    report.repos[0].rows = (0..8)
        .map(|i| {
            let mut row = base.clone();
            row.id = format!("idle-{i}");
            row.children.clear();
            row.started_by = None;
            row.state = multi_link_model::State::Idle;
            row.status = Status::Idle;
            row.status_since = Some(
                multi_link_model::Timestamp::from_epoch_ms(report.now.epoch_ms() - i * 60_000)
                    .unwrap(),
            );
            Row::Session(row)
        })
        .collect();
    let targets = multi_link_tui::selectable_home(&report, &Default::default());
    assert_eq!(targets.len(), 3);
    for width in [80, 120] {
        let buf = render(&report, width, 30, Some(2));
        let rendered = text(&buf);
        assert!(rendered.contains("8 idle"), "{rendered}");
        assert!(rendered.contains("5 more idle"), "{rendered}");
        assert!(!rendered.contains("older sessions"), "{rendered}");
        let line = rendered
            .lines()
            .position(|line| line.contains("5 more idle"))
            .unwrap() as u16;
        assert_eq!(buf[(5, line)].fg, HomeOptions::default().theme.secondary);
        assert!(
            rendered
                .lines()
                .nth(line as usize + 1)
                .unwrap()
                .contains('╰')
        );
    }
}

#[test]
fn folding_selected_idle_on_refresh_moves_to_nearest_shown_row() {
    use crossterm::event::KeyCode;
    use multi_link_model::{Row, Status};
    use multi_link_tui::{App, Effect, Event, Refresh};
    let mut report = load("fixtures/expected/overview.json");
    report.repos.truncate(1);
    let base = multi_link_tui::view::sessions(&report.repos[0])
        .next()
        .unwrap()
        .clone();
    report.repos[0].rows = (0..4)
        .map(|i| {
            let mut row = base.clone();
            row.id = format!("idle-{i}");
            row.children.clear();
            row.started_by = None;
            row.status = Status::Idle;
            row.state = multi_link_model::State::Idle;
            row.status_since = Some(
                multi_link_model::Timestamp::from_epoch_ms(report.now.epoch_ms() - i * 60_000)
                    .unwrap(),
            );
            Row::Session(row)
        })
        .collect();
    let event = |overview| {
        Event::Refresh(Ok(Box::new(Refresh {
            overview,
            links: multi_link_model::LinksReport {
                links: vec![],
                unparented: vec![],
            },
            diagnostics: String::new(),
            live: None,
            graph: None,
            graph_live: vec![],
            graph_steps: vec![],
            codex_steps: Default::default(),
            started_steps: Default::default(),
        })))
    };
    let mut before = report.clone();
    if let Row::Session(row) = &mut before.repos[0].rows[3] {
        row.status = Status::YourTurn;
    }
    let mut app = App::default();
    app.update(event(before));
    app.selection = 3;
    app.update(event(report.clone()));
    assert_eq!(app.selection, 2);
    assert_eq!(
        app.update(Event::Key(KeyCode::Char('o'))),
        [Effect::FreshOpen {
            id: "idle-2".into(),
            fork: false
        }]
    );
    app.update(Event::Opened(String::new()));
    // Waking up removes the fold and preserves the retained selection by id.
    if let Row::Session(row) = &mut report.repos[0].rows[3] {
        row.status = Status::Working;
    }
    app.update(event(report));
    assert_eq!(
        app.update(Event::Key(KeyCode::Char('o'))),
        [Effect::FreshOpen {
            id: "idle-2".into(),
            fork: false
        }]
    );
}

#[test]
fn idle_cap_zero_three_four_eight_keeps_working_and_full_totals() {
    use multi_link_model::{Row, Status};
    let original = load("fixtures/expected/overview.json");
    let base = multi_link_tui::view::sessions(&original.repos[0])
        .next()
        .unwrap()
        .clone();
    for count in [0, 3, 4, 8] {
        let mut report = original.clone();
        report.repos.truncate(1);
        report.repos[0].rows = (0..=count)
            .map(|i| {
                let mut row = base.clone();
                row.id = format!("row-{i}");
                row.children.clear();
                row.started_by = None;
                row.status = if i == 0 {
                    Status::Working
                } else {
                    Status::Idle
                };
                row.state = if i == 0 {
                    multi_link_model::State::Busy
                } else {
                    multi_link_model::State::Idle
                };
                row.status_since = Some(report.now);
                Row::Session(row)
            })
            .collect();
        let targets = multi_link_tui::selectable_home(&report, &Default::default());
        assert_eq!(
            targets
                .iter()
                .filter(|(_, t)| matches!(t, multi_link_tui::Target::Session(_)))
                .count(),
            1 + count.min(3)
        );
        let rendered = text(&render(&report, 120, 30, None));
        assert!(rendered.contains("1 working"));
        assert_eq!(rendered.contains("more idle"), count > 3);
        if count > 0 {
            assert!(rendered.contains(&format!("{count} idle")));
        }
        if count > 3 {
            assert!(rendered.contains(&format!("{} more idle", count - 3)));
        }
    }
}

#[test]
fn a_drawn_parent_is_not_an_older_session_once_its_child_folds() {
    use multi_link_model::{Row, Status};
    let mut report = load("fixtures/expected/overview.json");
    report.repos.truncate(1);
    let base = multi_link_tui::view::sessions(&report.repos[0])
        .next()
        .unwrap()
        .clone();
    let row = |id: &str, minutes: i64, parent: Option<&str>| {
        let mut row = base.clone();
        row.id = id.into();
        row.children.clear();
        row.started_by = parent.map(Into::into);
        row.state = multi_link_model::State::Idle;
        row.status = Status::Idle;
        row.status_since = Some(
            multi_link_model::Timestamp::from_epoch_ms(report.now.epoch_ms() - minutes * 60_000)
                .unwrap(),
        );
        row
    };
    let mut parent = row("parent", 16, None);
    parent.children = vec![row("child", 40, Some("parent"))];
    report.repos[0].rows = vec![
        Row::Session(parent),
        Row::Session(row("a", 20, None)),
        Row::Session(row("b", 21, None)),
    ];
    let rendered = text(&render(&report, 120, 30, None));
    assert!(rendered.contains("1 more idle"), "{rendered}");
    assert!(!rendered.contains("older sessions"), "{rendered}");
}

#[test]
fn an_ended_session_is_not_drawn_under_another_parent_when_its_own_folds() {
    use multi_link_model::{Harness, Row, Status};
    let mut report = load("fixtures/expected/overview.json");
    report.repos.truncate(1);
    let base = multi_link_tui::view::sessions(&report.repos[0])
        .next()
        .unwrap()
        .clone();
    let row = |id: &str, status: Status, minutes: i64, parent: Option<&str>| {
        let mut row = base.clone();
        row.id = id.into();
        row.harness = Harness::Claude;
        row.title = Some(id.into());
        row.children.clear();
        row.started_by = parent.map(Into::into);
        row.state = match status {
            Status::Working => multi_link_model::State::Busy,
            Status::Ended => multi_link_model::State::Finished,
            _ => multi_link_model::State::Idle,
        };
        row.status = status;
        let at =
            multi_link_model::Timestamp::from_epoch_ms(report.now.epoch_ms() - minutes * 60_000)
                .unwrap();
        row.status_since = Some(at);
        row.last_activity = at;
        row
    };
    let mut ended = row("ended-one", Status::Ended, 40, Some("old-parent"));
    ended.children = vec![row("old-child", Status::Idle, 40, Some("ended-one"))];
    let mut parent = row("old-parent", Status::Idle, 40, None);
    parent.children = vec![ended];
    report.repos[0].rows = vec![
        Row::Session(row("busy", Status::Working, 1, None)),
        Row::Session(row("a0", Status::Idle, 16, None)),
        Row::Session(row("a1", Status::Idle, 17, None)),
        Row::Session(row("a2", Status::Idle, 18, None)),
        Row::Session(parent),
    ];
    let rendered = text(&render(&report, 120, 30, None));
    assert!(rendered.contains("2 more idle"), "{rendered}");
    for hidden in ["old-parent", "ended-one", "old-child"] {
        assert!(!rendered.contains(hidden), "{rendered}");
    }
    let sessions = multi_link_tui::selectable_home(&report, &Default::default())
        .into_iter()
        .filter(|(_, t)| matches!(t, multi_link_tui::Target::Session(_)))
        .count();
    assert_eq!(sessions, 4);
}

/// Step 29.11f S1: one row under its session, above its Codex rows, at every depth.
#[test]
fn running_subagents_draw_one_row_without_a_target_or_a_count() {
    use multi_link_model::{Harness, Row, State, Status, SubagentsRunning};
    use multi_link_tui::{Target, selectable_home};
    let mut report = load("fixtures/expected/overview.json");
    report.repos.truncate(1);
    let base = multi_link_tui::view::sessions(&report.repos[0])
        .next()
        .unwrap()
        .clone();
    let ago = |minutes: i64| {
        multi_link_model::Timestamp::from_epoch_ms(report.now.epoch_ms() - minutes * 60_000)
            .unwrap()
    };
    let session = |id: &str, parent: Option<&str>| {
        let mut row = base.clone();
        row.id = id.into();
        row.harness = Harness::Claude;
        row.title = Some(id.into());
        row.children.clear();
        row.started_by = parent.map(Into::into);
        // Its own turn is over: only the subagents make it working (S3).
        row.state = State::Idle;
        row.status = Status::Working;
        row.status_since = Some(ago(7));
        row
    };
    let codex = |id: &str, status| {
        let mut row = base.clone();
        row.id = id.into();
        row.harness = Harness::Codex;
        row.title = Some(id.into());
        row.children.clear();
        row.handoffs.clear();
        row.started_by = None;
        row.state = if status == Status::Working {
            State::Busy
        } else {
            State::Unknown
        };
        row.status = status;
        row.status_since = Some(ago(3));
        row
    };
    let running = |count, minutes| {
        Some(SubagentsRunning {
            count,
            since: ago(minutes),
            oldest_activity: None,
        })
    };
    let mut child = session("kid-s", Some("par-s"));
    child.subagents_running = running(1, 65);
    child.children = vec![codex("kid-r", Status::Working)];
    let mut parent = session("par-s", None);
    parent.subagents_running = running(4, 7);
    parent.children = vec![
        codex("par-r", Status::Working),
        codex("old-run", Status::Ended),
        child,
    ];
    let mut plain = session("pln-s", None);
    plain.status = Status::YourTurn;
    report.repos[0].rows = vec![Row::Session(parent), Row::Session(plain)];

    let sessions: Vec<_> = selectable_home(&report, &Default::default())
        .into_iter()
        .filter_map(|(_, t)| match t {
            Target::Session(row) => Some(row.id.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(sessions, ["par-s", "par-r", "kid-s", "kid-r", "pln-s"]);
    for width in [60, 80, 120] {
        let buf = render(&report, width, 40, None);
        let drawn = text(&buf);
        let lines: Vec<_> = drawn.lines().collect();
        let line = |needle: &str| {
            let found: Vec<_> = (0..lines.len())
                .filter(|i| lines[*i].contains(needle))
                .collect();
            assert_eq!(found.len(), 1, "{needle} at {width}\n{drawn}");
            found[0]
        };
        let first = line("par-s");
        assert_eq!(line("└ ● 4 subagents"), first + 1, "{drawn}");
        assert_eq!(line("par-r"), first + 2);
        assert_eq!(line("1 codex run finished"), first + 3);
        assert_eq!(line("kid-s"), first + 4);
        assert_eq!(line("└ ● 1 subagent "), first + 5);
        assert_eq!(line("kid-r"), first + 6);
        assert_eq!(line("pln-s"), first + 7);
        assert!(lines[first + 1].contains("working · 7 min"), "{drawn}");
        assert!(lines[first + 5].contains("working · 1 h"), "{drawn}");
        // One level deeper than its session, and aligned with the Codex row there.
        let column = |y: usize, symbol: &str| {
            (0..width)
                .find(|x| buf[(*x, y as u16)].symbol() == symbol)
                .unwrap()
        };
        assert_eq!(column(first + 1, "└"), column(first + 2, "└"));
        assert_eq!(column(first + 5, "└"), column(first + 6, "└"));
        assert_eq!(column(first + 5, "└"), column(first + 4, "└") + 2);
        let working = options().theme.status_color(Status::Working);
        assert_eq!(buf[(column(first + 1, "●"), first as u16 + 1)].fg, working);
        assert_eq!(buf[(1, first as u16)].fg, working, "box follows S3");
        // The box closes under everything it holds: same border column on every line.
        let bottom = (first..lines.len())
            .find(|y| lines[*y].contains('╰'))
            .unwrap();
        for y in first..bottom {
            assert_eq!(buf[(1, y as u16)].symbol(), "│", "{drawn}");
        }
        // Four sessions and runs work; the two subagent rows add nothing.
        if width == 120 {
            assert!(drawn.contains("4 working · 1 done"), "{drawn}");
        }
        // The highlight stays on the selected session, across the inserted rows.
        for (index, id) in sessions.iter().enumerate() {
            let buf = render(&report, width, 40, Some(index));
            let y = line(id) as u16;
            let selected = options().theme.selected;
            assert_eq!(buf[(4, y)].bg, selected, "{id}");
            assert_ne!(buf[(4, y + 1)].bg, selected, "{id}");
        }
    }
}

#[test]
fn many_subagent_rows_never_overflow_the_home_buffer() {
    use multi_link_model::{Row, State, Status, SubagentsRunning};
    let mut report = load("fixtures/expected/overview.json");
    report.repos.truncate(1);
    let base = multi_link_tui::view::sessions(&report.repos[0])
        .next()
        .unwrap()
        .clone();
    report.repos[0].rows = (0..40)
        .map(|i| {
            let mut row = base.clone();
            row.id = format!("row-{i}");
            row.title = Some(format!("title-{i} "));
            row.children.clear();
            row.started_by = None;
            row.state = State::Idle;
            row.status = Status::Working;
            row.subagents_running = Some(SubagentsRunning {
                count: 2,
                since: report.now,
                oldest_activity: None,
            });
            Row::Session(row)
        })
        .collect();
    let drawn = text(&render(&report, 100, 100, None));
    assert_eq!(drawn.matches("2 subagents").count(), 40);
    assert!(drawn.contains('╰'));
}

fn wording_report(statuses: &[multi_link_model::Status]) -> OverviewReport {
    use multi_link_model::{Row, State, Status};
    let mut r = phase6();
    r.repos.truncate(1);
    let base = multi_link_tui::view::sessions(&r.repos[0])
        .next()
        .unwrap()
        .clone();
    r.repos[0].latest_handoff = None;
    r.repos[0].concurrency.clear();
    r.repos[0].rows = statuses
        .iter()
        .enumerate()
        .map(|(i, &status)| {
            let mut row = base.clone();
            row.id = format!("session-{i}");
            row.title = Some(row.id.clone());
            row.started_by = None;
            row.children.clear();
            row.activity.clear();
            row.imported = false;
            row.started_at = multi_link_model::Timestamp::from_epoch_ms(
                r.now.epoch_ms() - (10 - i as i64) * 60_000,
            )
            .unwrap();
            row.last_activity = r.now;
            row.status_since = Some(r.now);
            row.status = status;
            row.state = match status {
                Status::NeedsYou => State::Waiting,
                Status::Working => State::Busy,
                Status::Stuck => State::Stale,
                Status::Ended => State::Finished,
                Status::Unknown => State::Unknown,
                _ => State::Idle,
            };
            Row::Session(row)
        })
        .collect();
    r
}

#[test]
fn h1_drawn_done_and_idle_are_not_hidden_targets() {
    use multi_link_model::Status::*;
    let r = wording_report(&[YourTurn, Idle]);
    let screen = text(&render(&r, 160, 30, None));
    assert!(
        !screen.contains("older session") && !screen.contains("other session"),
        "{screen}"
    );
    assert_eq!(
        multi_link_tui::selectable_home(&r, &Default::default()).len(),
        2
    );
}

#[test]
fn h2_h5_counts_follow_menu_order_and_omit_zero_ended() {
    use multi_link_model::Status::*;
    let r = wording_report(&[NeedsYou, Working, YourTurn, Idle, Stuck]);
    let screen = text(&render(&r, 200, 30, None));
    assert!(
        screen.contains("1 needs you · 1 working · 1 done · 1 idle · 1 stuck"),
        "{screen}"
    );
    let header = screen.lines().next().unwrap();
    let positions: Vec<_> = ["need you", "working", "done", "idle", "stuck"]
        .map(|s| header.find(s).unwrap())
        .into();
    assert!(positions.windows(2).all(|p| p[0] < p[1]), "{header}");
    assert!(!header.contains("or unknown"), "{header}");
    let r = wording_report(&[Ended, Unknown]);
    let screen = text(&render(&r, 200, 30, None));
    assert!(
        screen
            .lines()
            .next()
            .unwrap()
            .contains("2 ended or unknown"),
        "{screen}"
    );
}

#[test]
fn h3_home_urgency_then_newest_start_then_id() {
    use multi_link_model::Status::*;
    let mut r = wording_report(&[YourTurn, Working, NeedsYou, Stuck, Working, Idle]);
    if let multi_link_model::Row::Session(row) = &mut r.repos[0].rows[5] {
        row.started_at = r.now;
    }
    let ids: Vec<_> = multi_link_tui::view::attention(&r.repos[0], r.now)
        .iter()
        .map(|r| r.id.as_str())
        .collect();
    assert_eq!(
        ids,
        [
            "session-2",
            "session-4",
            "session-1",
            "session-3",
            "session-5",
            "session-0"
        ]
    );
}

#[test]
fn h4_one_line_repos_keep_unknown_and_ended_words() {
    use multi_link_model::Status::*;
    for (status, words) in [(Unknown, "state unknown"), (Ended, "ended")] {
        let mut r = wording_report(&[status]);
        if let multi_link_model::Row::Session(row) = &mut r.repos[0].rows[0] {
            row.activity.push(multi_link_model::Activity {
                from: r.now,
                to: r.now,
            });
        }
        let screen = text(&render(&r, 160, 30, None));
        assert!(
            screen
                .lines()
                .any(|line| line.contains(&format!("{words} ·"))),
            "{screen}"
        );
    }
}

#[test]
fn h6_long_home_repo_name_yields_before_counts() {
    use multi_link_model::Status::*;
    let mut r = wording_report(&[Working, YourTurn]);
    r.repos[0].repo = format!("/synthetic/{}", "long-repository-name".repeat(8));
    let screen = text(&render(&r, 80, 30, None));
    let header = screen.lines().nth(4).unwrap();
    assert!(
        header.contains('…') && header.contains("1 working · 1 done"),
        "{header}"
    );
}

#[test]
fn h7_no_stretches_means_no_activity() {
    let r = wording_report(&[multi_link_model::Status::Working]);
    let screen = text(&render(&r, 160, 30, None));
    assert!(screen.contains("no activity in the last 2h"), "{screen}");
    assert!(!screen.contains("0 stretches"));
}

#[test]
fn h5_ended_or_unknown_is_named_only_when_nonzero() {
    use multi_link_model::Status::*;
    for (statuses, expected) in [
        (vec![Working], None),
        (vec![Ended, Unknown], Some("2 ended or unknown")),
    ] {
        let r = wording_report(&statuses);
        let screen = text(&render(&r, 200, 30, None));
        let header = screen.lines().next().unwrap();
        if let Some(expected) = expected {
            assert!(header.contains(expected), "{header}");
        } else {
            assert!(!header.contains("or unknown"), "{header}");
        }
    }
}

/// A session that stopped to ask is idle by its own state; its shown status keeps it a row.
#[test]
fn a_session_that_stopped_to_ask_is_a_row_and_keeps_its_box_open() {
    let mut report = phase6();
    let mut group = report.repos[0].clone();
    let mut row = multi_link_tui::view::sessions(&group)
        .next()
        .unwrap()
        .clone();
    row.state = multi_link_model::State::Idle;
    row.status = multi_link_model::Status::NeedsYou;
    row.needs = Some(multi_link_model::Needs::Question);
    row.children.clear();
    row.subagents_running = None;
    row.started_by = None;
    row.last_activity = report.now;
    let id = row.id.clone();
    group.rows = vec![multi_link_model::Row::Session(row)];
    report.repos = vec![group];
    let rows = multi_link_tui::view::attention(&report.repos[0], report.now);
    assert_eq!(rows.iter().map(|r| &r.id).collect::<Vec<_>>(), [&id]);
    let screen = text(&render(&report, 120, 30, None));
    assert!(screen.contains("question"), "{screen}");
    assert!(!screen.contains("other session"), "{screen}");
}

#[test]
fn k3_a_long_title_without_spaces_keeps_its_start() {
    let mut r = wording_report(&[multi_link_model::Status::Working]);
    for (title, start) in [
        ("日本語のとても長いタイトル".repeat(12), "日本語のとても"),
        (
            format!("https://example.test/{}", "a".repeat(200)),
            "https://example",
        ),
        (format!("<img src=x{}", "y".repeat(200)), "<img src=xyyy"),
    ] {
        let multi_link_model::Row::Session(row) = &mut r.repos[0].rows[0] else {
            panic!()
        };
        row.title = Some(title);
        let screen = text(&render(&r, 100, 30, None)).replace(' ', "");
        assert!(screen.contains(&start.replace(' ', "")), "{screen}");
    }
}

#[test]
fn k5_the_end_of_the_list_is_reachable() {
    let r = wording_report(&[multi_link_model::Status::Idle; 8]);
    let last = 2; // Three idle rows are drawn.
    let screen = text(&render(&r, 90, 12, Some(last)));
    assert!(screen.contains("5 more idle"), "{screen}");
    assert!(screen.contains('╰'), "{screen}");
}

#[test]
fn k6_a_narrow_box_keeps_its_repo_name() {
    use multi_link_model::Status::*;
    let mut r = wording_report(&[NeedsYou, Working, YourTurn, Stuck, Idle]);
    r.repos[0].repo = "/synthetic/my-website-project".into();
    for (width, counts) in [
        (40, "1 needs you"),
        (52, "1 needs you · 1 working"),
        (100, "1 idle · 1 stuck"),
    ] {
        let screen = text(&render(&r, width, 30, None));
        let header = screen.lines().nth(4).unwrap();
        assert!(header.contains("my-website-"), "{width}: {header}");
        assert!(header.contains(counts), "{width}: {header}");
    }
}

#[test]
fn k7_zero_counts_leave_a_narrow_top_line_first() {
    let r = wording_report(&[multi_link_model::Status::Idle; 3]);
    let narrow = text(&render(&r, 80, 30, None));
    let line = narrow.lines().next().unwrap();
    assert!(
        line.contains("3 idle") && !line.contains("0 working"),
        "{line}"
    );
    let wide = text(&render(&r, 200, 30, None));
    assert!(wide.lines().next().unwrap().contains("0 working"));
}

/// K15: raised to working by a background command while its own state stays idle.
#[test]
fn a_session_with_only_a_background_command_is_drawn_working() {
    let mut r = wording_report(&[multi_link_model::Status::Working]);
    let multi_link_model::Row::Session(row) = &mut r.repos[0].rows[0] else {
        panic!("session")
    };
    row.state = multi_link_model::State::Idle;
    row.background_since = row.status_since.or(Some(r.now));
    let screen = text(&render(&r, 100, 30, None));
    assert!(screen.contains("background"), "{screen}");
    assert!(!screen.contains("other session"), "{screen}");
}
