use multi_link_model::{
    Status, Timestamp,
    rules::{aged_status, box_status, visible},
};

fn at(seconds: i64) -> Timestamp {
    Timestamp::from_epoch_ms(seconds * 1000).unwrap()
}

#[test]
fn done_ages_only_after_fifteen_minutes_using_status_clock_or_activity() {
    for (now, since, last, expected) in [
        (900, Some(0), 0, Status::YourTurn),
        (901, Some(0), 900, Status::Idle),
        (901, None, 0, Status::Idle),
        (901, Some(900), 0, Status::YourTurn),
        (0, Some(421), 0, Status::YourTurn),
    ] {
        assert_eq!(
            aged_status(Status::YourTurn, since.map(at), at(last), at(now)),
            expected
        );
    }
    for status in [
        Status::NeedsYou,
        Status::Working,
        Status::Stuck,
        Status::Ended,
        Status::Unknown,
    ] {
        assert_eq!(aged_status(status, Some(at(0)), at(0), at(10800)), status);
    }
}

#[test]
fn dashboard_quiet_boundary_uses_later_clock_and_keeps_active_statuses() {
    for (status, last, since, now, expected) in [
        (Status::Idle, 0, Some(0), 3600, true),
        (Status::Idle, 0, Some(0), 3601, false),
        (Status::NeedsYou, 0, Some(0), 10800, true),
        (Status::Working, 0, None, 10800, true),
        (Status::Stuck, 0, None, 3601, false),
        (Status::Ended, 3600, Some(0), 3601, true),
        (Status::Unknown, 0, Some(3600), 3601, true),
        (Status::Idle, 0, Some(5000), 3601, true),
    ] {
        assert_eq!(visible(status, at(last), since.map(at), at(now)), expected);
    }
}

#[test]
fn box_uses_latest_activity_working_now_and_urgency_only_for_ties() {
    assert_eq!(
        box_status(
            [(Status::YourTurn, at(1)), (Status::Working, at(0))],
            at(100)
        ),
        Status::Working
    );
    assert_eq!(
        box_status([(Status::NeedsYou, at(1)), (Status::Idle, at(2))], at(100)),
        Status::NeedsYou
    );
    assert_eq!(
        box_status(
            [(Status::Working, at(0)), (Status::NeedsYou, at(100))],
            at(100)
        ),
        Status::NeedsYou
    );
    assert_eq!(
        box_status([(Status::Idle, at(1)), (Status::YourTurn, at(1))], at(100)),
        Status::YourTurn
    );
    assert_eq!(box_status([], at(100)), Status::Unknown);
}

#[test]
fn box_active_statuses_outrank_more_recent_inactive_rows() {
    for (active, last, inactive) in [
        (Status::NeedsYou, 0, Status::Ended),
        (Status::YourTurn, 300, Status::Unknown),
        (Status::Stuck, 0, Status::Idle),
    ] {
        let rows = [(active, at(last)), (inactive, at(540))];
        assert_eq!(box_status(rows, at(600)), active);
        assert_eq!(box_status(rows.into_iter().rev(), at(600)), active);
    }
}

#[test]
fn box_inactive_rows_use_recency_then_urgency() {
    for (idle_last, ended_last, expected) in [
        (0, 60, Status::Ended),
        (60, 0, Status::Idle),
        (60, 60, Status::Idle),
    ] {
        let rows = [
            (Status::Idle, at(idle_last)),
            (Status::Ended, at(ended_last)),
        ];
        assert_eq!(box_status(rows, at(600)), expected);
        assert_eq!(box_status(rows.into_iter().rev(), at(600)), expected);
    }
    assert_eq!(
        box_status(
            [(Status::Ended, at(60)), (Status::Unknown, at(60))],
            at(600)
        ),
        Status::Unknown
    );
}

#[test]
fn families_follow_earliest_member_and_preserve_sibling_order() {
    use multi_link_model::rules::nesting;
    // Child appears before its parent; the grandchild brings its branch forward.
    assert_eq!(
        nesting(&[
            ("g", Some("c")),
            ("x", None),
            ("p", None),
            ("s", Some("p")),
            ("c", Some("p")),
            ("y", Some("x"))
        ]),
        vec![(2, 0), (4, 1), (0, 2), (3, 1), (1, 0), (5, 1)]
    );
}

#[test]
fn nesting_missing_cross_repo_self_and_cycles_are_safe() {
    use multi_link_model::rules::nesting;
    assert_eq!(
        nesting(&[
            ("a", Some("other-repo")),
            ("b", Some("hidden")),
            ("c", Some("c")),
            ("d", Some("e")),
            ("e", Some("d")),
            ("f", Some("d"))
        ]),
        vec![(0, 0), (1, 0), (2, 0), (3, 0), (5, 1), (4, 0)]
    );
    assert_eq!(
        nesting(&[("z", None), ("a", None), ("b", None)]),
        vec![(0, 0), (1, 0), (2, 0)]
    );
}

#[test]
fn nesting_keeps_wire_depth_beyond_the_display_cap() {
    use multi_link_model::rules::nesting;
    assert_eq!(
        nesting(&[
            ("e", Some("d")),
            ("d", Some("c")),
            ("c", Some("b")),
            ("b", Some("a")),
            ("a", None)
        ]),
        vec![(4, 0), (3, 1), (2, 2), (1, 3), (0, 4)]
    );
}

#[test]
fn nested_work_defers_idle_without_changing_the_parents_own_clock() {
    use multi_link_model::rules::family_status;
    assert_eq!(
        family_status(
            Status::YourTurn,
            Some(at(0)),
            at(0),
            [(Status::Working, at(60))],
            at(1200)
        ),
        Status::YourTurn
    );
    for (now, expected) in [(2100, Status::YourTurn), (2101, Status::Idle)] {
        assert_eq!(
            family_status(
                Status::YourTurn,
                Some(at(0)),
                at(0),
                [(Status::YourTurn, at(1200))],
                at(now)
            ),
            expected
        );
    }
    assert_eq!(
        family_status(
            Status::Ended,
            Some(at(0)),
            at(0),
            [(Status::Working, at(60))],
            at(1200)
        ),
        Status::Ended
    );
}

#[test]
fn box_rows_count_nested_work_and_done_but_exclude_folded_runs() {
    use multi_link_model::rules::{box_rows, fold_run};
    for status in [
        Status::Working,
        Status::NeedsYou,
        Status::Stuck,
        Status::YourTurn,
    ] {
        let rows = box_rows([(Status::YourTurn, at(0), false), (status, at(1), true)]);
        assert_eq!(rows, vec![(Status::YourTurn, at(0)), (status, at(1))]);
        assert!(!fold_run(status));
    }
    for status in [Status::Idle, Status::Ended] {
        assert!(fold_run(status));
        assert_eq!(
            box_rows([(Status::YourTurn, at(0), false), (status, at(1), true)]),
            vec![(Status::YourTurn, at(0))]
        );
        assert_eq!(box_rows([(status, at(1), false)]), vec![(status, at(1))]);
    }
}

#[test]
fn idle_pick_caps_flat_rows_and_breaks_clock_ties_by_id() {
    use multi_link_model::rules::fold_idle;
    for count in [0, 3, 4, 8] {
        let ids: Vec<_> = (0..count).map(|i| format!("s{i}")).collect();
        let rows: Vec<_> = ids
            .iter()
            .enumerate()
            .map(|(i, id)| (id.as_str(), None, Status::Idle, Some(at(i as i64)), at(100)))
            .collect();
        assert_eq!(
            fold_idle(&rows),
            (0..count).map(|i| i + 3 < count).collect::<Vec<_>>()
        );
    }
    let rows = ["d", "b", "c", "a"].map(|id| (id, None, Status::Idle, None, at(1)));
    assert_eq!(fold_idle(&rows), [true, false, false, false]);
}

#[test]
fn idle_pick_retains_ancestors_bottom_up_without_spending_slots() {
    use multi_link_model::rules::fold_idle;
    let mut rows = vec![
        ("root", None, Status::Idle, Some(at(0)), at(0)),
        ("mid", Some("root"), Status::Idle, Some(at(0)), at(0)),
        ("leaf", Some("mid"), Status::Working, None, at(0)),
        ("a", None, Status::Idle, Some(at(4)), at(0)),
        ("b", None, Status::Idle, Some(at(3)), at(0)),
        ("c", None, Status::Idle, Some(at(2)), at(0)),
        ("d", None, Status::Idle, Some(at(1)), at(0)),
    ];
    assert_eq!(
        fold_idle(&rows),
        [false, false, false, false, false, false, true]
    );
    rows[2].2 = Status::Idle;
    rows[2].3 = Some(at(5));
    assert_eq!(
        fold_idle(&rows),
        [false, false, false, false, false, true, true]
    );
    rows[6].2 = Status::NeedsYou;
    assert_eq!(
        fold_idle(&rows),
        [false, false, false, false, false, true, false]
    );
    // Parent selected before its child becomes free when the child is picked.
    rows[0].3 = Some(at(6));
    assert_eq!(
        fold_idle(&rows),
        [false, false, false, false, false, true, false]
    );
}

#[test]
fn an_ended_child_does_not_keep_its_idle_parent_for_free() {
    use multi_link_model::rules::fold_idle;
    let ids: Vec<_> = (0..5).map(|i| (format!("p{i}"), format!("c{i}"))).collect();
    let family = |child: Status| {
        ids.iter()
            .enumerate()
            .flat_map(|(i, (parent, id))| {
                [
                    (
                        parent.as_str(),
                        None,
                        Status::Idle,
                        Some(at(i as i64)),
                        at(0),
                    ),
                    (id.as_str(), Some(parent.as_str()), child, None, at(0)),
                ]
            })
            .collect::<Vec<_>>()
    };
    // Only the parents fold; an ended row is never marked as an idle fold.
    assert_eq!(
        fold_idle(&family(Status::Ended)),
        [
            true, false, true, false, false, false, false, false, false, false
        ]
    );
    assert_eq!(fold_idle(&family(Status::Working)), [false; 10]);
    // An ended row that itself leads to a shown one still holds the chain.
    let mut rows = family(Status::Ended);
    rows.push(("run", Some("c0"), Status::Working, None, at(0)));
    assert!(!fold_idle(&rows)[0]);
}
