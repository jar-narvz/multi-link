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
    assert!(screen.contains("2 other sessions, 2 active in the last 2h"));
    assert!(!screen.contains("repo-t (only Codex Desktop imports)"));
    assert!(screen.contains("2 Codex Desktop imports hidden"));
    assert!(screen.contains("✓ 1 done · ◌ 2 idle · 2 done or unknown"));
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
    assert_eq!(targets.len(), 8);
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
                "2 other sessions, 2 active in the last {hours}h · enter shows all"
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
    // The count line also names the window when none of the hidden rows was active.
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
    assert!(text(&buf).contains("2 older sessions, none active in the last 16h · enter shows all"));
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
        assert!(!rendered.contains("other session"));
    }
}
