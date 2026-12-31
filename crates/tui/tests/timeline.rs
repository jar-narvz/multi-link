//! Board 8c contract tests. Immutable targets have no snapshot update path.
#[allow(dead_code)]
mod support;
use multi_link_model::{LinksReport, OverviewReport, Row, Timestamp};
use multi_link_tui::{RepoOptions, TimeWindow, render_repo};
use ratatui::{buffer::Buffer, layout::Rect, text::Span};
use std::path::PathBuf;
use time::UtcOffset;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}
fn report() -> OverviewReport {
    serde_json::from_str(include_str!(
        "../../../fixtures/expected/phase6/overview.json"
    ))
    .unwrap()
}
fn links(report: &OverviewReport) -> LinksReport {
    let mut links: Vec<_> = report
        .repos
        .iter()
        .flat_map(multi_link_tui::view::sessions)
        .flat_map(|r| r.handoffs.clone())
        .collect();
    links.sort_by_key(|l| (l.at, l.invocation.clone()));
    links.dedup_by_key(|l| l.invocation.clone());
    LinksReport {
        links,
        unparented: vec![],
    }
}
fn options() -> RepoOptions {
    RepoOptions {
        offset: UtcOffset::from_hms(-8, 0, 0).unwrap(),
        ..RepoOptions::default()
    }
}
fn render(r: &OverviewReport, o: RepoOptions, window: TimeWindow, width: u16) -> Buffer {
    let mut b = Buffer::empty(Rect::new(0, 0, width, 40));
    render_repo(
        r,
        &links(r),
        "/home/dev/repo-r",
        window,
        Some(0),
        &o,
        b.area,
        &mut b,
    );
    b
}
fn text(b: &Buffer) -> String {
    let mut out = String::new();
    for y in 0..b.area.height {
        let mut line = String::new();
        let mut x = 0;
        while x < b.area.width {
            let s = b[(x, y)].symbol();
            line.push_str(s);
            x += Span::raw(s).width().max(1) as u16;
        }
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out
}
fn normal() -> Buffer {
    let r = report();
    render(&r, options(), TimeWindow::default_for(&r), 120)
}
#[test]
fn phase6_repo_matches_immutable_text_and_styles() {
    let b = normal();
    let dir = root().join("fixtures/expected/tui");
    assert_eq!(
        text(&b),
        support::snapshot(&dir.join("repo-phase6.txt"), &text(&b))
    );
    assert_eq!(
        support::dump_styles(&b),
        support::snapshot(
            &dir.join("repo-phase6.styles.txt"),
            &support::dump_styles(&b)
        )
    );
}
#[test]
fn fold_on_off() {
    let r = report();
    let w = TimeWindow::default_for(&r);
    assert!(text(&normal()).contains("42m"));
    let b = render(
        &r,
        RepoOptions {
            fold: false,
            ..options()
        },
        w,
        120,
    );
    assert!(!text(&b).contains("42m"));
    assert!(!text(&b).lines().nth(5).unwrap().contains('≈'));
}
#[test]
fn empty_window() {
    let mut r = report();
    let g = r
        .repos
        .iter_mut()
        .find(|g| g.repo.ends_with("repo-r"))
        .unwrap();
    g.rows.clear();
    let b = render(&r, options(), TimeWindow::default_for(&r), 120);
    assert_eq!(
        text(&b).lines().nth(6).unwrap(),
        "  no recorded activity in the last 2h"
    );
    let w = TimeWindow::new(r.now, r.now);
    let b = render(
        &r,
        RepoOptions {
            fitted: false,
            ..options()
        },
        w,
        120,
    );
    assert_eq!(text(&b).lines().nth(3).unwrap().trim(), "session");
    for y in 5..29 {
        for x in 44..118 {
            assert!(
                !matches!(b[(x, y)].symbol(), "█" | "◆" | "○"),
                "bar at ({x}, {y})"
            );
        }
    }
}
#[test]
fn confirmed_vs_matched_link_lines() {
    let mut r = report();
    let b = normal();
    assert_eq!(b[(113, 9)].symbol(), "╎");
    assert_eq!(b[(113, 9)].symbol(), "╎");
    let g = r
        .repos
        .iter_mut()
        .find(|g| g.repo.ends_with("repo-r"))
        .unwrap();
    let Row::Session(parent) = &mut g.rows[0] else {
        panic!()
    };
    parent.children[0].handoffs[0].r#match = multi_link_model::Match::Exact;
    let b = render(&r, options(), TimeWindow::default_for(&r), 120);
    assert_eq!(b[(113, 9)].symbol(), "│");
    assert!(text(&b).contains("confirmed · 12 s after the call"));
}
#[test]
fn ambiguous_child_top_level() {
    let mut r = report();
    let g = r
        .repos
        .iter_mut()
        .find(|g| g.repo.ends_with("repo-r"))
        .unwrap();
    let Row::Session(parent) = &mut g.rows[0] else {
        panic!()
    };
    let mut child = parent.children.remove(0);
    let mut link = child.handoffs[0].clone();
    link.r#match = multi_link_model::Match::Ambiguous;
    link.child = None;
    link.candidates = vec![multi_link_model::Candidate {
        id: child.id.clone(),
        gap_ms: 12000,
    }];
    child.handoffs.clear();
    parent.handoffs.push(link);
    g.rows.push(Row::Session(child));
    let b = render(&r, options(), TimeWindow::default_for(&r), 120);
    let s = text(&b);
    assert!(s.lines().nth(6).unwrap().starts_with("▌│ codex"));
    assert!(s.lines().nth(6).unwrap().contains("1 possible runs"));
    assert!(!s.contains("└▸"));
}
#[test]
fn bar_clipped_at_window_start() {
    let r = report();
    let w = TimeWindow::new(Timestamp::parse("2026-11-03T06:20:00Z").unwrap(), r.now);
    let b = render(
        &r,
        RepoOptions {
            fitted: false,
            ..options()
        },
        w,
        120,
    );
    assert_eq!(b[(44, 7)].symbol(), "█");
    assert_eq!(b[(44, 17)].symbol(), "│");
}
#[test]
fn imports_on_off() {
    let r = report();
    let w = TimeWindow::default_for(&r);
    assert!(text(&normal()).contains("1 Codex Desktop import at 10:13pm hidden"));
    let s = text(&render(
        &r,
        RepoOptions {
            imports: true,
            ..options()
        },
        w,
        120,
    ));
    assert!(!s.contains("hidden (copies"));
    assert!(s.contains("import ·"));
}
#[test]
fn below_80_columns_uses_list_form() {
    let r = report();
    let b = render(&r, options(), TimeWindow::default_for(&r), 79);
    let s = text(&b);
    assert!(s.contains("matched by time · 12 s after the call"));
    assert!(s.contains("Let's pick back up"));
    for y in 5..15 {
        assert!(!(0..79).any(|x| matches!(b[(x, y)].symbol(), "█" | "≈" | "│" | "╎")));
    }
}
#[test]
fn small_sizes_and_embedded_areas() {
    let r = report();
    let l = links(&r);
    for width in [0, 1, 3, 40, 79, 80, 120] {
        for height in [0, 1, 3, 8, 16, 40] {
            let mut b = Buffer::empty(Rect::new(7, 3, width, height));
            let a = b.area;
            render_repo(
                &r,
                &l,
                "/home/dev/repo-r",
                TimeWindow::default_for(&r),
                Some(2),
                &options(),
                a,
                &mut b,
            );
        }
    }
}

#[test]
fn no_color_keeps_repo_words_and_glyphs() {
    let r = report();
    let window = TimeWindow::default_for(&r);
    let color = render(&r, options(), window, 120);
    let plain = render(
        &r,
        RepoOptions {
            theme: multi_link_tui::theme::Theme::from_env(None, Some(std::ffi::OsStr::new("1"))),
            ..options()
        },
        window,
        120,
    );
    assert_eq!(text(&plain), text(&color));
    assert!(
        plain
            .content
            .iter()
            .all(|c| c.fg == ratatui::style::Color::Reset && c.bg == ratatui::style::Color::Reset)
    );
}

#[test]
fn waiting_mark_follows_the_last_recorded_burst() {
    let mut r = report();
    let group = r
        .repos
        .iter_mut()
        .find(|g| g.repo.ends_with("repo-r"))
        .unwrap();
    let Row::Session(parent) = &mut group.rows[0] else {
        panic!()
    };
    parent.state = multi_link_model::State::Waiting;
    parent.status = multi_link_model::Status::NeedsYou;
    let b = render(&r, options(), TimeWindow::default_for(&r), 120);
    assert_eq!(b[(116, 7)].symbol(), "◆");
    assert_eq!(b[(116, 7)].fg, options().theme.needs_you);
}

#[test]
fn empty_and_inverted_explicit_windows_have_no_bars() {
    let r = report();
    for window in [
        TimeWindow::new(r.now, r.now),
        TimeWindow::new(r.now, Timestamp::parse("2026-11-03T06:00:00Z").unwrap()),
    ] {
        let b = render(
            &r,
            RepoOptions {
                fitted: false,
                ..options()
            },
            window,
            120,
        );
        for y in 5..15 {
            assert!(!(44..118).any(|x| b[(x, y)].symbol() == "█"));
        }
    }
}

#[test]
fn selected_codex_opens_in_codex() {
    let r = report();
    let mut b = Buffer::empty(Rect::new(0, 0, 120, 40));
    render_repo(
        &r,
        &links(&r),
        "/home/dev/repo-r",
        TimeWindow::default_for(&r),
        Some(1),
        &options(),
        b.area,
        &mut b,
    );
    assert!(
        text(&b)
            .lines()
            .nth(30)
            .unwrap()
            .contains("selected  codex")
    );
    assert!(
        text(&b)
            .lines()
            .nth(31)
            .unwrap()
            .contains("o open in Codex")
    );
    assert!(
        text(&normal())
            .lines()
            .nth(31)
            .unwrap()
            .contains("o open in Claude")
    );
}

#[test]
fn fitted_range_crossing_local_midnight_uses_clock_labels() {
    let mut r = report();
    r.now = Timestamp::parse("2026-11-03T08:13:00Z").unwrap();
    let group = r
        .repos
        .iter_mut()
        .find(|g| g.repo.ends_with("repo-r"))
        .unwrap();
    let Row::Session(mut parent) = group.rows[0].clone() else {
        panic!()
    };
    parent.children.clear();
    parent.activity = vec![multi_link_model::Activity {
        from: Timestamp::parse("2026-11-03T07:40:00Z").unwrap(),
        to: Timestamp::parse("2026-11-03T08:10:00Z").unwrap(),
    }];
    group.rows = vec![Row::Session(parent)];
    let b = render(&r, options(), TimeWindow::default_for(&r), 120);
    let s = text(&b);
    assert!(
        s.lines()
            .next()
            .unwrap()
            .ends_with("active 11:40pm–12:10am")
    );
    let labels: Vec<_> = s.lines().nth(3).unwrap().split_whitespace().collect();
    assert_eq!(
        labels,
        ["session", "11:40pm", "11:50pm", "12:00am", "12:13am", "now"]
    );
}

fn completion_time(minute: i64) -> Timestamp {
    Timestamp::from_epoch_ms(
        Timestamp::parse("2026-11-03T05:00:00Z").unwrap().epoch_ms() + minute * 60_000,
    )
    .unwrap()
}
fn completion_report(end: i64) -> OverviewReport {
    let mut r = report();
    r.now = completion_time(74);
    let group = r
        .repos
        .iter_mut()
        .find(|g| g.repo.ends_with("repo-r"))
        .unwrap();
    let Row::Session(parent) = &group.rows[0] else {
        panic!()
    };
    let mut row = parent.children[0].clone();
    row.handoffs.clear();
    // This fixture explicitly exercises an ended row, independent of exec completion aging.
    row.status = multi_link_model::Status::Ended;
    row.activity = vec![multi_link_model::Activity {
        from: completion_time(0),
        to: completion_time(end),
    }];
    group.rows = vec![Row::Session(row)];
    r
}
// Exercise compact completion status without adding a label on the activity bar.
fn completion_render(r: &OverviewReport, mut o: RepoOptions) -> Buffer {
    o.fitted = false;
    let group = r.repos.iter().find(|g| g.repo.ends_with("repo-r")).unwrap();
    let count = multi_link_tui::view::sessions(group).count() as u16;
    let mut b = Buffer::empty(Rect::new(0, 0, 120, 17 + count * 3));
    render_repo(
        r,
        &links(r),
        "/home/dev/repo-r",
        TimeWindow::new(completion_time(0), completion_time(74)),
        Some(0),
        &o,
        b.area,
        &mut b,
    );
    b
}
fn cells(b: &Buffer, y: u16, from: u16, to: u16) -> String {
    (from..to).map(|x| b[(x, y)].symbol()).collect()
}

#[test]
fn compact_completion_status_uses_ended_colour_and_survives_no_color() {
    // The 74-minute window has exactly 74 bar cells, including an exact-fit case.
    for end in [10, 66] {
        let r = completion_report(end);
        let x = 44 + end as u16;
        let b = completion_render(&r, options());
        assert_eq!(b[(x, 6)].symbol(), "█");
        assert!(!(x + 1..118).any(|col| matches!(b[(col, 6)].symbol(), "○" | "✓" | "◌")));
        assert!(cells(&b, 7, 0, 42).contains("○ done"));
        assert_eq!(b[(4, 7)].fg, options().theme.ended);
        let plain = completion_render(
            &r,
            RepoOptions {
                theme: multi_link_tui::theme::Theme::from_env(
                    None,
                    Some(std::ffi::OsStr::new("1")),
                ),
                ..options()
            },
        );
        assert_eq!(text(&plain), text(&b));
        assert!(
            plain
                .content
                .iter()
                .all(|c| c.fg == ratatui::style::Color::Reset)
        );
    }
}

#[test]
fn compact_completion_at_edge_keeps_only_the_subline_status() {
    for end in [67, 68, 72] {
        let r = completion_report(end);
        let b = completion_render(&r, options());
        let x = 44 + end as u16;
        assert_eq!(cells(&b, 6, x, x + 2), if end == 72 { "█┃" } else { "█ " });
        assert!(cells(&b, 7, 0, 42).contains("○ done"));
        assert!(!cells(&b, 6, 44, 118).contains("done"));
    }
}

#[test]
fn compact_completion_keeps_following_bars_and_links_clear() {
    let mut r = completion_report(10);
    let group = r
        .repos
        .iter_mut()
        .find(|g| g.repo.ends_with("repo-r"))
        .unwrap();
    let Row::Session(row) = &mut group.rows[0] else {
        panic!()
    };
    // Preserve a later bar even if the bursts arrive out of order.
    row.activity.insert(
        0,
        multi_link_model::Activity {
            from: completion_time(14),
            to: completion_time(15),
        },
    );
    let b = completion_render(&r, options());
    assert_eq!(cells(&b, 6, 54, 60), "█   ██");

    // A link to a second child crosses the first child's completion label.
    for kind in [
        multi_link_model::Match::Exact,
        multi_link_model::Match::Heuristic,
    ] {
        let mut r = completion_report(10);
        let group = r
            .repos
            .iter_mut()
            .find(|g| g.repo.ends_with("repo-r"))
            .unwrap();
        let Row::Session(mut parent) = group.rows[0].clone() else {
            panic!()
        };
        let mut first = parent.clone();
        first.id = "first-child".into();
        first.started_at = completion_time(20);
        let mut second = first.clone();
        second.id = "second-child".into();
        second.started_at = completion_time(19);
        second.activity[0].from = completion_time(20);
        second.activity[0].to = completion_time(25);
        let template = report();
        let link = links(&template)
            .links
            .into_iter()
            .find(|l| l.child.is_some())
            .unwrap();
        let mut link = link;
        link.parent = parent.id.clone();
        link.child = Some(second.id.clone());
        link.at = completion_time(14);
        link.r#match = kind;
        second.handoffs = vec![link];
        parent.activity[0].to = completion_time(2);
        parent.children = vec![first, second];
        group.rows = vec![Row::Session(parent)];
        for o in [
            options(),
            RepoOptions {
                theme: multi_link_tui::theme::Theme::from_env(
                    None,
                    Some(std::ffi::OsStr::new("1")),
                ),
                ..options()
            },
        ] {
            let b = completion_render(&r, o);
            assert_eq!(
                cells(&b, 9, 54, 60),
                if kind == multi_link_model::Match::Exact {
                    "█   ││"
                } else {
                    "█   ╎│"
                }
            );
        }
    }
}

fn axis_report(now: i64, bursts: &[(i64, i64)]) -> OverviewReport {
    let mut r = completion_report(0);
    r.now = completion_time(now);
    let group = r
        .repos
        .iter_mut()
        .find(|g| g.repo.ends_with("repo-r"))
        .unwrap();
    let Row::Session(row) = &mut group.rows[0] else {
        panic!()
    };
    row.activity = bursts
        .iter()
        .map(|&(from, to)| multi_link_model::Activity {
            from: completion_time(from),
            to: completion_time(to),
        })
        .collect();
    r
}
fn axis_words(b: &Buffer) -> Vec<String> {
    cells(b, 3, 44, b.area.width - 2)
        .split_whitespace()
        .map(str::to_owned)
        .collect()
}

#[test]
fn fold_near_end_yields_to_full_now_label() {
    let r = axis_report(104, &[(0, 60), (100, 104)]);
    let b = render(&r, options(), TimeWindow::default_for(&r), 120);
    assert_eq!(cells(&b, 3, 110, 118), "44pm now");
    assert_eq!(
        axis_words(&b),
        ["9:00pm", "9:15pm", "9:30pm", "9:45pm", "10:44pm", "now"]
    );
}

#[test]
fn trailing_fold_with_zero_width_end_keeps_now_label() {
    let r = axis_report(102, &[(0, 60)]);
    let b = render(&r, options(), TimeWindow::default_for(&r), 120);
    assert_eq!(cells(&b, 3, 107, 118), "10:42pm now");
    assert_eq!(b[(117, 4)].symbol(), "▼");
    assert_eq!(b[(117, 7)].symbol(), "┃");
    assert_eq!(
        axis_words(&b),
        ["9:00pm", "9:15pm", "9:30pm", "9:45pm", "10:42pm", "now"]
    );
}

#[test]
fn ticks_in_end_minute_are_suppressed_in_fitted_and_explicit_ranges() {
    let mut r = axis_report(0, &[(0, 0)]);
    r.now = Timestamp::from_epoch_ms(completion_time(0).epoch_ms() + 30_000).unwrap();
    let w = TimeWindow::new(completion_time(0), r.now);
    for fitted in [true, false] {
        let b = render(
            &r,
            RepoOptions {
                fitted,
                ..options()
            },
            w,
            120,
        );
        assert_eq!(axis_words(&b), ["9:00pm", "now"]);
    }
}

#[test]
fn explicit_interior_now_precedes_ticks_and_end_clock() {
    // Now reserves its full label first, shifting left near the end.
    for (now, expected) in [
        (
            29,
            vec!["9:00pm", "9:15pm", "9:29pm", "now", "9:45pm", "10:14pm"],
        ),
        (
            30,
            vec!["9:00pm", "9:15pm", "9:30pm", "now", "9:45pm", "10:14pm"],
        ),
        (
            63,
            vec!["9:00pm", "9:15pm", "9:30pm", "9:45pm", "10:03pm", "now"],
        ),
        (
            65,
            vec!["9:00pm", "9:15pm", "9:30pm", "9:45pm", "10:05pm", "now"],
        ),
        (
            68,
            vec!["9:00pm", "9:15pm", "9:30pm", "9:45pm", "10:08pm", "now"],
        ),
    ] {
        let r = axis_report(now, &[(0, 74)]);
        let b = render(
            &r,
            RepoOptions {
                fitted: false,
                ..options()
            },
            TimeWindow::new(completion_time(0), completion_time(74)),
            120,
        );
        assert_eq!(axis_words(&b), expected, "now at minute {now}");
    }
}

#[test]
fn explicit_range_before_now_uses_plain_end_clock() {
    // The wider end clock suppresses the overlapping 10:00pm tick (P4).
    let r = axis_report(90, &[(0, 74)]);
    let b = render(
        &r,
        RepoOptions {
            fitted: false,
            ..options()
        },
        TimeWindow::new(completion_time(0), completion_time(74)),
        120,
    );
    assert_eq!(
        axis_words(&b),
        ["9:00pm", "9:15pm", "9:30pm", "9:45pm", "10:14pm"]
    );
}

// Phase 11: these tests catch incorrect presentation mapping and paint order.
#[test]
fn fitted_now_line_keeps_background_and_avoids_chrome() {
    let b = normal();
    let t = options().theme;
    assert_eq!(b[(117, 4)].symbol(), "▼");
    assert_eq!(b[(117, 4)].fg, ratatui::style::Color::Rgb(0xB0, 0x91, 0xB0));
    for y in [7, 9, 14, 17] {
        assert_eq!(b[(117, y)].symbol(), "┃", "row {y}");
        assert_eq!(b[(117, y)].fg, t.now);
    }
    assert_eq!(b[(117, 7)].bg, t.selected);
    assert_eq!(b[(117, 12)].bg, t.child);
    for y in [0, 1, 2, 3, 5, 6, 8, 10, 11, 13, 15, 16, 18, 19, 29, 35, 39] {
        assert_ne!(b[(117, y)].symbol(), "┃");
    }
}

#[test]
fn interior_now_overwrites_link_but_bar_wins_and_status_stays_on_subline() {
    let mut r = report();
    r.now = Timestamp::parse("2026-11-03T06:23:00Z").unwrap();
    let b = render(&r, options(), TimeWindow::default_for(&r), 120);
    assert_eq!(b[(117, 9)].symbol(), "┃");
    assert_eq!(b[(117, 7)].symbol(), "█");
    assert_eq!(b[(117, 7)].fg, options().theme.claude);

    let r = axis_report(14, &[(0, 10)]);
    let b = completion_render(&r, options());
    assert_eq!(b[(58, 4)].symbol(), "▼");
    assert_eq!(cells(&b, 6, 54, 62), "█   ┃│  ");
    assert_eq!(b[(58, 6)].fg, options().theme.now);
    assert!(cells(&b, 7, 0, 42).contains("○ done"));
    assert_eq!(b[(58, 7)].symbol(), "┃");
}

#[test]
fn now_line_modes_and_outside_windows() {
    use multi_link_tui::theme::Theme;
    use ratatui::style::Color;
    for theme in [
        Theme::from_env(None, None),
        Theme::from_env(None, Some(std::ffi::OsStr::new("1"))),
    ] {
        let r = report();
        let b = render(
            &r,
            RepoOptions { theme, ..options() },
            TimeWindow::default_for(&r),
            120,
        );
        assert_eq!(b[(117, 4)].symbol(), "▼");
        assert_eq!(b[(117, 7)].symbol(), "┃");
        assert_eq!(
            b[(117, 7)].fg,
            if theme.mode == multi_link_tui::theme::ColorMode::Indexed {
                Color::Indexed(139)
            } else {
                Color::Reset
            }
        );
    }
    let r = axis_report(90, &[(0, 60)]);
    for fitted in [false, true] {
        let b = render(
            &r,
            RepoOptions {
                fitted,
                ..options()
            },
            TimeWindow::new(completion_time(0), completion_time(74)),
            120,
        );
        assert!(!text(&b).contains('┃'));
        assert!(!text(&b).contains('▼'));
    }
    let r = report();
    let b = render(&r, options(), TimeWindow::default_for(&r), 79);
    assert!(!text(&b).contains('┃'));
    assert!(!text(&b).contains('▼'));
}

#[test]
fn short_scrolled_screen_limits_now_to_visible_lanes() {
    let r = report();
    let mut b = Buffer::empty(Rect::new(0, 0, 120, 12));
    render_repo(
        &r,
        &links(&r),
        "/home/dev/repo-r",
        TimeWindow::default_for(&r),
        Some(2),
        &options(),
        b.area,
        &mut b,
    );
    assert_eq!(b[(117, 4)].symbol(), "▼");
    for y in 7..8 {
        assert_eq!(b[(117, y)].symbol(), "┃");
    }
    assert_eq!(b[(117, 5)].symbol(), "┃");
    assert_ne!(b[(117, 10)].symbol(), "┃");
    assert_ne!(b[(117, 11)].symbol(), "┃");
    assert!(cells(&b, 6, 0, 44).contains("claude"));
}

#[test]
fn fixture_lane_reaching_now_matches_snapshot() {
    let mut r = report();
    r.now = Timestamp::parse("2026-11-03T06:24:00Z").unwrap();
    let b = render(&r, options(), TimeWindow::default_for(&r), 120);
    assert_eq!(b[(117, 12)].symbol(), "█");
    assert_eq!(b[(117, 12)].fg, options().theme.codex);
    assert_eq!(b[(117, 14)].symbol(), "┃");
    let dir = root().join("fixtures/expected/tui");
    assert_eq!(
        text(&b),
        support::snapshot(&dir.join("repo-now.txt"), &text(&b))
    );
    assert_eq!(
        support::dump_styles(&b),
        support::snapshot(&dir.join("repo-now.styles.txt"), &support::dump_styles(&b))
    );
}

#[test]
fn link_kind_survives_compact_truncation_and_outlines_keep_nearest_run() {
    use multi_link_model::{LinkEvidence, Match};
    for (confidence, evidence, words) in [
        (
            Match::Heuristic,
            Some(LinkEvidence::NearestRun),
            "matched by time · nearest run",
        ),
        (Match::Heuristic, None, "matched by time"),
        (
            Match::Heuristic,
            Some(LinkEvidence::ResumeTurn),
            "matched by time",
        ),
        (Match::Exact, Some(LinkEvidence::Stdout), "confirmed"),
    ] {
        let mut r = report();
        let g = r
            .repos
            .iter_mut()
            .find(|g| g.repo.ends_with("repo-r"))
            .unwrap();
        let Row::Session(parent) = &mut g.rows[0] else {
            panic!()
        };
        let link = &mut parent.children[0].handoffs[0];
        link.r#match = confidence;
        link.evidence = evidence;
        assert_eq!(multi_link_tui::view::link_words(link), words);
        for width in [120, 80] {
            let b = render(&r, options(), TimeWindow::default_for(&r), width);
            let screen = text(&b);
            if screen.contains('╭') {
                assert_eq!(
                    screen.contains("nearest run"),
                    evidence == Some(LinkEvidence::NearestRun)
                );
                assert!(
                    cells(&b, 11, 0, width).contains(&format!("{words} · 12 s after the call"))
                );
            } else {
                assert!(
                    cells(&b, 10, 0, 42).contains(if confidence == Match::Exact {
                        "confirmed"
                    } else {
                        "matched by time"
                    }),
                    "{width}:\n{screen}"
                );
            }
        }
    }
}

#[test]
fn compact_subline_uses_status_instead_of_history_state() {
    use multi_link_model::{State, Status};
    for (status, label) in [
        (Status::Ended, "○ done"),
        (Status::YourTurn, "✓ done"),
        (Status::Idle, "◌ idle"),
        (Status::Working, "● working"),
    ] {
        let mut r = completion_report(10);
        let group = r
            .repos
            .iter_mut()
            .find(|g| g.repo.ends_with("repo-r"))
            .unwrap();
        let Row::Session(row) = &mut group.rows[0] else {
            panic!("session")
        };
        row.state = State::Busy;
        row.status = status;
        row.state_evidence = if status == Status::Working {
            multi_link_model::StateEvidence::OpenTurn
        } else {
            multi_link_model::StateEvidence::TurnsComplete
        };
        let b = completion_render(&r, options());
        let sub = cells(&b, 7, 0, 42);
        assert!(sub.contains(label), "{sub}");
        assert_eq!(b[(4, 7)].fg, options().theme.status_color(status));
        assert_eq!(b[(56, 6)].symbol(), " ");
    }
}

#[test]
fn quiet_outlines_status_at_right_harness_bars_and_idle_dots() {
    use multi_link_model::Status;
    for status in [
        Status::Working,
        Status::NeedsYou,
        Status::YourTurn,
        Status::Idle,
    ] {
        let mut r = completion_report(10);
        let group = r
            .repos
            .iter_mut()
            .find(|g| g.repo.ends_with("repo-r"))
            .unwrap();
        let Row::Session(row) = &mut group.rows[0] else {
            panic!()
        };
        row.status = status;
        let b = render(&r, options(), TimeWindow::default_for(&r), 120);
        let t = options().theme;
        assert_eq!(b[(44, 7)].fg, t.codex);
        assert_eq!(
            b[(1, 7)].symbol(),
            if status == Status::Idle { "┊" } else { "│" }
        );
        assert_eq!(b[(1, 7)].fg, t.status_color(status));
        assert_eq!(
            cells(&b, 6, 1, 10),
            if status == Status::Idle {
                "┊ codex “"
            } else {
                "│ codex “"
            }
        );
        let title = cells(&b, 6, 2, 118);
        assert!(title.contains("codex"));
        assert!(
            title.contains(match status {
                Status::Working => "working",
                Status::NeedsYou => "needs you",
                Status::YourTurn => "done",
                _ => "idle",
            }),
            "{title}"
        );
        assert_eq!(b[(116, 6)].fg, t.status_color(status));
    }
}

#[test]
fn short_screen_drops_outlines_before_sessions() {
    let r = report();
    let mut b = Buffer::empty(Rect::new(0, 0, 120, 9));
    render_repo(
        &r,
        &links(&r),
        "/home/dev/repo-r",
        TimeWindow::default_for(&r),
        None,
        &options(),
        b.area,
        &mut b,
    );
    assert!(!text(&b).contains('╭'));
    assert!(text(&b).contains("claude"));
}

#[test]
fn narrow_link_legend_keeps_link_pair_in_no_color() {
    let r = report();
    let b = render(
        &r,
        RepoOptions {
            theme: multi_link_tui::theme::Theme::from_env(None, Some(std::ffi::OsStr::new("1"))),
            ..options()
        },
        TimeWindow::default_for(&r),
        80,
    );
    let legend = cells(&b, 36, 0, 80);
    for word in [
        "● working",
        "✓ done",
        "◌ idle",
        "│ confirmed link",
        "╎ matched by time",
    ] {
        assert!(legend.contains(word), "{legend}");
    }
}

#[test]
fn quiet_repo_fallback_palettes_match_styled_goldens() {
    let r = report();
    for (suffix, theme) in [
        ("256", multi_link_tui::theme::Theme::from_env(None, None)),
        (
            "nocolor",
            multi_link_tui::theme::Theme::from_env(None, Some(std::ffi::OsStr::new("1"))),
        ),
    ] {
        let b = render(
            &r,
            RepoOptions { theme, ..options() },
            TimeWindow::default_for(&r),
            120,
        );
        let dir = root().join("fixtures/expected/tui");
        let styles = support::dump_styles(&b);
        assert_eq!(
            styles,
            support::snapshot(
                &dir.join(format!("quiet-repo-{suffix}.styles.txt")),
                &styles
            )
        );
        assert_eq!(text(&b), text(&normal()));
    }
}

#[test]
fn narrow_nested_run_keeps_its_own_status_without_color() {
    let mut r = report();
    let group = r
        .repos
        .iter_mut()
        .find(|g| g.repo.ends_with("repo-r"))
        .unwrap();
    let Row::Session(row) = &mut group.rows[0] else {
        panic!()
    };
    row.children[0].status = multi_link_model::Status::NeedsYou;
    row.children[0].needs = Some(multi_link_model::Needs::Question);
    let b = render(
        &r,
        RepoOptions {
            theme: multi_link_tui::theme::Theme::from_env(None, Some(std::ffi::OsStr::new("1"))),
            ..options()
        },
        TimeWindow::default_for(&r),
        70,
    );
    assert!(
        cells(&b, 10, 0, 70).contains("◆ question · 1 min · matched by time"),
        "{}",
        text(&b)
    );
}

#[test]
fn quiet_boxes_have_four_clean_rows_at_review_sizes() {
    let r = report();
    for (width, height, outlined) in [(80, 24, false), (120, 40, true), (214, 57, true)] {
        let mut b = Buffer::empty(Rect::new(0, 0, width, height));
        render_repo(
            &r,
            &links(&r),
            "/home/dev/repo-r",
            TimeWindow::default_for(&r),
            Some(0),
            &options(),
            b.area,
            &mut b,
        );
        let screen = text(&b);
        assert_eq!(
            screen.contains('╭'),
            outlined,
            "{width}x{height}:\n{screen}"
        );
        if !outlined {
            continue;
        }
        for (i, top) in [5, 10, 15].into_iter().enumerate() {
            for (y, left, right) in [(top, "╭", "╮"), (top + 3, "╰", "╯")] {
                assert_eq!(b[(1, y)].symbol(), left);
                assert_eq!(b[(width - 2, y)].symbol(), right);
                for x in 2..width - 2 {
                    assert!(
                        matches!(b[(x, y)].symbol(), "─" | "┄"),
                        "border ({x}, {y}): {}\n{screen}",
                        b[(x, y)].symbol()
                    );
                }
            }
            let bg = if i == 0 {
                options().theme.selected
            } else if i == 1 {
                options().theme.child
            } else {
                options().theme.screen
            };
            for y in top + 1..=top + 2 {
                for x in 2..width - 2 {
                    assert_eq!(b[(x, y)].bg, bg, "({x}, {y})");
                }
                assert_eq!(b[(0, y)].symbol(), if i == 0 { "▌" } else { " " });
            }
            let contents = format!(
                "{} {}",
                cells(&b, top + 1, 2, width - 2),
                cells(&b, top + 2, 2, width - 2)
            );
            assert_eq!(
                contents
                    .matches(if i < 2 { "done" } else { "idle" })
                    .count(),
                1,
                "{contents}"
            );
        }
        assert!(cells(&b, 11, 0, width).contains("└▸"));
        assert!(cells(&b, 11, 0, width).contains("matched by time · 12 s after the call"));
        assert!(
            (44..width - 2).any(|x| b[(x, 9)].symbol() == "╎"),
            "parent link: {screen}"
        );
    }
}

#[test]
fn compact_scroll_reports_hidden_lanes_and_keeps_selection() {
    let r = report();
    for selected in [0, 2] {
        let mut b = Buffer::empty(Rect::new(0, 0, 80, 24));
        render_repo(
            &r,
            &links(&r),
            "/home/dev/repo-r",
            TimeWindow::default_for(&r),
            Some(selected),
            &options(),
            b.area,
            &mut b,
        );
        let screen = text(&b);
        assert!(!screen.contains('╭'));
        assert!(screen.contains("1 session hidden"), "{screen}");
        // The compact layout says each status once, on the sub line, in its own colour.
        let row = if selected == 0 { 7 } else { 10 };
        let want = if selected == 0 {
            "✓ done · 1 min"
        } else {
            "◌ idle · 57 min"
        };
        assert_eq!(
            screen.matches(&want[want.find(' ').unwrap()..]).count(),
            if selected == 0 { 2 } else { 1 },
            "{screen}"
        );
        assert!(cells(&b, row, 0, 42).contains(want), "{screen}");
        let color = if selected == 0 {
            options().theme.done
        } else {
            options().theme.ended
        };
        let glyph = if selected == 0 { "✓" } else { "◌" };
        let x = (0..42).find(|&x| b[(x, row)].symbol() == glyph).unwrap();
        assert_eq!(b[(x, row)].fg, color);
        assert_eq!(b[(0, if selected == 0 { 6 } else { 9 })].symbol(), "▌");
    }
}

#[test]
fn outlined_parent_link_wins_when_now_shares_its_column() {
    let mut r = report();
    let window = TimeWindow::default_for(&r);
    let group = r.repos.iter().find(|g| g.repo.ends_with("repo-r")).unwrap();
    let Row::Session(parent) = &group.rows[0] else {
        panic!()
    };
    r.now = parent.children[0].handoffs[0].at;
    let b = render(
        &r,
        RepoOptions {
            fitted: false,
            ..options()
        },
        window,
        120,
    );
    assert!((44..118).any(|x| b[(x, 9)].symbol() == "╎"), "{}", text(&b));
}

fn sized(r: &OverviewReport, width: u16, height: u16, selected: usize, imports: bool) -> Buffer {
    let mut b = Buffer::empty(Rect::new(0, 0, width, height));
    render_repo(
        r,
        &links(r),
        "/home/dev/repo-r",
        TimeWindow::default_for(r),
        Some(selected),
        &RepoOptions {
            imports,
            ..options()
        },
        b.area,
        &mut b,
    );
    b
}

#[test]
fn round2_short_windows_keep_the_selected_lane_and_status_before_notes() {
    let r = report();
    for (w, h, selected) in [
        (80, 18, 0),
        (60, 18, 0),
        (80, 19, 0),
        (80, 9, 0),
        (80, 20, 1),
        (80, 4, 0),
    ] {
        let b = sized(&r, w, h, selected, false);
        let s = text(&b);
        let status = "✓ done · 1 min";
        assert!(s.contains(status), "{w}x{h}, selected {selected}:\n{s}");
        assert!(
            s.lines().any(|l| l.starts_with('▌')
                && l.contains(if selected == 1 { "codex" } else { "claude" })),
            "{s}"
        );
        if h >= 4 {
            assert!(
                s.contains(if h == 9 {
                    "1 session hidden"
                } else {
                    "2 sessions hidden"
                }),
                "{s}"
            );
        }
    }
}

#[test]
fn round2_compact_has_no_completion_status_on_the_bar() {
    let r = report();
    let b = sized(&r, 80, 24, 2, false);
    for y in [6, 9] {
        assert!(!cells(&b, y, 44, 80).contains("done"), "{}", text(&b));
        assert!(
            !(44..80).any(|x| matches!(b[(x, y)].symbol(), "◌" | "✓" | "○")),
            "{}",
            text(&b)
        );
    }
}

#[test]
fn round2_compact_reserves_status_before_long_unicode_places() {
    for place in [
        "a-very-long-branch-name-that-fills-the-entire-sub-line-and-more",
        "功能分支功能分支功能分支功能分支功能分支功能分支",
    ] {
        let mut r = report();
        let g = r
            .repos
            .iter_mut()
            .find(|g| g.repo.ends_with("repo-r"))
            .unwrap();
        let Row::Session(parent) = &mut g.rows[0] else {
            panic!()
        };
        parent.branch = Some(place.into());
        let b = sized(&r, 80, 24, 0, false);
        let sub = text(&b).lines().nth(7).unwrap().to_owned();
        assert!(sub.contains("✓ done · 1 min"), "{sub}");
        assert!(sub.contains('…'), "{sub}");
        assert!(
            sub.contains(if place.starts_with('a') {
                "a-very-long"
            } else {
                "功能分支"
            }),
            "{sub}"
        );
    }
}

#[test]
fn round2_nested_status_precedes_link_words_and_keeps_routing_rows_clear() {
    let r = report();
    for w in [30, 39, 70, 80] {
        let b = sized(&r, w, 24, 1, false);
        let sub = cells(&b, 10, 0, w.min(42));
        assert!(sub.contains("✓ done · 1 min"), "{w}:\n{}", text(&b));
        if w >= 70 {
            assert!(sub.contains("matched by time"), "{sub}");
        }
        if w >= 80 {
            assert!(
                !(44..w).any(|x| b[(x, 11)].symbol().chars().any(char::is_alphabetic)),
                "{}",
                text(&b)
            );
        }
    }
}

#[test]
fn round2_outlined_import_note_uses_the_row_after_the_last_box() {
    let r = report();
    for h in 31..=33 {
        let b = sized(&r, 120, h, 0, false);
        let s = text(&b);
        assert!(s.contains('╭'), "{s}");
        assert!(
            s.contains("1 Codex Desktop import at 10:13pm hidden"),
            "{h}:\n{s}"
        );
    }
}

#[test]
fn round2_link_legend_precedes_less_urgent_statuses() {
    let r = report();
    let b = sized(&r, 80, 40, 0, false);
    let legend = cells(&b, 36, 0, 80);
    assert!(legend.contains("confirmed link"), "{legend}");
    assert!(legend.contains("matched by time"), "{legend}");
}

#[test]
fn round2_indexed_selected_ticks_remain_visible() {
    let t = multi_link_tui::theme::Theme::from_env(None, None);
    assert_ne!(t.track, t.selected);
    let r = report();
    let b = render(
        &r,
        RepoOptions {
            theme: t,
            ..options()
        },
        TimeWindow::default_for(&r),
        120,
    );
    assert!((44..118).any(|x| b[(x, 7)].symbol() == "│" && b[(x, 7)].fg != b[(x, 7)].bg));
}

#[test]
fn round2_size_sweep_keeps_selected_status_once() {
    for (count, nested, imports) in [
        (1, false, false),
        (3, true, false),
        (6, true, true),
        (3, false, true),
    ] {
        let mut r = report();
        let g = r
            .repos
            .iter_mut()
            .find(|g| g.repo.ends_with("repo-r"))
            .unwrap();
        let Row::Session(mut base) = g.rows[0].clone() else {
            panic!()
        };
        base.children.clear();
        base.handoffs.clear();
        base.status = multi_link_model::Status::Idle;
        let mut rows = Vec::new();
        for i in 0..count {
            let mut row = base.clone();
            row.id = format!("sweep-{i}");
            if i == count - 1 {
                row.status = multi_link_model::Status::NeedsYou;
                row.needs = Some(multi_link_model::Needs::Question);
            }
            rows.push(row);
        }
        if nested {
            let mut child = rows.pop().unwrap();
            while let Some(mut parent) = rows.pop() {
                child.started_by = Some(parent.id.clone());
                parent.children = vec![child];
                child = parent;
            }
            rows.push(child);
        }
        let mut imported = base;
        imported.imported = true;
        imported.id = "sweep-import".into();
        let selected = if imports && !nested {
            rows.last_mut().unwrap().status = multi_link_model::Status::Idle;
            imported.status = multi_link_model::Status::NeedsYou;
            imported.needs = Some(multi_link_model::Needs::Question);
            count
        } else {
            count - 1
        };
        g.rows = rows
            .into_iter()
            .map(Row::Session)
            .chain([Row::Session(imported)])
            .collect();
        for w in 1..=130 {
            for h in 1..=45 {
                let b = sized(&r, w, h, selected, imports);
                // Two body rows must retain selection and its status even when only
                // the glyph fits. Full phrases are checked whenever the width permits.
                if h < 2 {
                    continue;
                }
                let s = text(&b);
                let marker = (0..h).find(|&y| b[(0, y)].symbol() == "▌");
                let y =
                    marker.unwrap_or_else(|| panic!("{count}/{nested}/{imports} {w}x{h}:\n{s}"));
                let status_rows: Vec<_> = (y..(y + 3).min(h)).map(|y| cells(&b, y, 0, w)).collect();
                let lane = status_rows.join("\n");
                if w >= 20 {
                    assert_eq!(
                        s.matches("◆ question").count(),
                        1,
                        "{count}/{nested}/{imports} {w}x{h}:\n{s}"
                    );
                } else {
                    assert!(
                        lane.contains('◆'),
                        "{count}/{nested}/{imports} {w}x{h}:\n{s}"
                    );
                }
            }
        }
    }
}

#[test]
fn round2_deep_compact_links_keep_recognisable_words_before_column_42() {
    for (kind, words) in [
        (multi_link_model::Match::Exact, "confirmed"),
        (multi_link_model::Match::Heuristic, "matched by time"),
    ] {
        let mut r = report();
        let g = r
            .repos
            .iter_mut()
            .find(|g| g.repo.ends_with("repo-r"))
            .unwrap();
        let Row::Session(parent) = &mut g.rows[0] else {
            panic!()
        };
        let child = &mut parent.children[0];
        let mut grandchild = child.clone();
        grandchild.id = "grandchild".into();
        grandchild.handoffs[0].parent = child.id.clone();
        grandchild.handoffs[0].child = Some(grandchild.id.clone());
        grandchild.handoffs[0].r#match = kind;
        child.children = vec![grandchild];
        let b = sized(&r, 80, 28, 2, false);
        let sub = cells(&b, 13, 0, 42);
        assert!(sub.contains("✓ done · 1 min"), "{sub}");
        assert!(sub.contains(words), "{sub}");
        for y in [12, 13, 14] {
            assert!(
                !(42..80).any(|x| b[(x, y)].symbol().chars().any(char::is_alphabetic)),
                "{}",
                text(&b)
            );
        }
        assert_eq!(b[(77, 14)].symbol(), "┃");
    }
}

#[test]
fn h6_repo_header_reserves_the_window_before_fitting_a_long_name() {
    let mut r = report();
    let repo = format!("/synthetic/{}", "long-repository-name".repeat(8));
    r.repos[0].repo = repo.clone();
    let window = TimeWindow::default_for(&r);
    let mut b = Buffer::empty(Rect::new(0, 0, 100, 40));
    render_repo(
        &r,
        &links(&r),
        &repo,
        window,
        Some(0),
        &options(),
        b.area,
        &mut b,
    );
    let screen = text(&b);
    let header = screen.lines().next().unwrap();
    assert!(header.contains('…'), "{header}");
    assert!(header.contains("last 2h"), "{header}");
    let range_x = header.find("last 2h").unwrap() as u16;
    assert!(
        !b[(range_x, 0)]
            .modifier
            .contains(ratatui::style::Modifier::BOLD)
    );
}
