use multi_link_model::{OverviewReport, State, Status};
use multi_link_tui::{HomeOptions, render_home_with_options};
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier},
};

#[test]
fn home_looks_follow_status_even_when_state_disagrees() {
    let baseline: OverviewReport = serde_json::from_str(include_str!(
        "../../../fixtures/expected/phase29/overview.json"
    ))
    .unwrap();
    for (status, glyph, rgb, tint) in [
        (Status::Working, "●", 0xcb7f45, 0x181410),
        (Status::YourTurn, "✓", 0x76b08a, 0x101713),
        (Status::NeedsYou, "◆", 0xd4bb6a, 0x171610),
        (Status::Stuck, "!", 0xd17f7a, 0x191213),
        (Status::Ended, "○", 0x8b9099, 0x0e1014),
        (Status::Idle, "◌", 0x8b9099, 0x0e1014),
        (Status::Unknown, "?", 0x8b9099, 0x0e1014),
    ] {
        let mut report = baseline.clone();
        report.repos.truncate(1);
        let group = &mut report.repos[0];
        group.rows.truncate(1);
        let multi_link_model::Row::Session(row) = &mut group.rows[0] else {
            panic!("session")
        };
        row.children.clear();
        row.state = State::Busy;
        row.status = status;
        let mut buf = Buffer::empty(Rect::new(0, 0, 160, 40));
        render_home_with_options(&report, None, &HomeOptions::default(), buf.area, &mut buf);
        let color = |n| Color::Rgb((n >> 16) as u8, (n >> 8) as u8, n as u8);
        assert!(
            buf.content
                .iter()
                .any(|c| c.symbol() == glyph && c.fg == color(rgb) && c.bg == color(tint)),
            "{status:?}"
        );
        assert!(
            buf.content
                .iter()
                .all(|c| !c.modifier.contains(Modifier::DIM))
        );
    }
}

#[test]
fn idle_home_outline_is_dotted_and_untinted() {
    let mut report: OverviewReport = serde_json::from_str(include_str!(
        "../../../fixtures/expected/phase29/overview.json"
    ))
    .unwrap();
    report.repos.truncate(1);
    report.repos[0].rows.truncate(1);
    let multi_link_model::Row::Session(row) = &mut report.repos[0].rows[0] else {
        panic!()
    };
    row.children.clear();
    row.status = Status::Idle;
    row.last_activity = report.now;
    row.status_since = Some(report.now);
    let mut buf = Buffer::empty(Rect::new(0, 0, 120, 40));
    render_home_with_options(&report, None, &HomeOptions::default(), buf.area, &mut buf);
    assert!(
        buf.content
            .iter()
            .any(|c| c.symbol() == "┊" && c.fg == Color::Rgb(139, 144, 153))
    );
    assert!(buf.content.iter().any(|c| c.symbol() == "┄"));
    assert!(!buf.content.iter().any(|c| c.bg == Color::Rgb(16, 23, 19)));
}
