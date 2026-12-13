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
        (Status::Working, "●", 0x4f9bff, 0x0f1522),
        (Status::YourTurn, "◇", 0x5fd38a, 0x0f1712),
        (Status::NeedsYou, "◆", 0xe8c468, 0x17150e),
        (Status::Stuck, "!", 0xe86f6f, 0x1a1111),
        (Status::Ended, "○", 0x8a919c, 0x0e1014),
        (Status::Unknown, "?", 0x8a919c, 0x0e1014),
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
