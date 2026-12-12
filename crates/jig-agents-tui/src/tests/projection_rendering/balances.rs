use ratatui::{Terminal, backend::TestBackend};
use serde_json::json;

use crate::tests::{app, homes, projected_update, ready_update};
use crate::{model::Projection, render};

#[test]
fn two_line_table_preserves_distinct_accounts_before_extra_pace_text() {
    const NOW: u64 = 2_000_000_000;
    for emails in [
        ["person@example.com", "person@example.net"],
        [
            "first.last.testing@example.com",
            "first.last.testing@example.net",
        ],
    ] {
        let mut app = app(homes());
        for (index, email) in emails.iter().enumerate() {
            let mut update = projected_update(index, 25.0, 10080, 0.5, NOW);
            update.details["account"]["email"] = json!(email);
            app.apply_update_at(update, NOW);
        }
        for width in [60, 61, 64, 80, 103] {
            let mut terminal = Terminal::new(TestBackend::new(width, 12)).unwrap();
            terminal
                .draw(|frame| render::draw_at(frame, &app, NOW))
                .unwrap();
            let screen = terminal.backend().to_string();
            for email in emails {
                assert!(screen.contains(email), "{width}: {screen}");
            }
            assert_eq!(screen.matches("25%").count(), 2, "{width}: {screen}");
            assert_eq!(screen.matches("~50% left").count(), 2, "{width}: {screen}");
        }
    }
}

#[test]
fn an_invalid_window_keeps_the_other_balance_visible_without_a_recommendation() {
    const NOW: u64 = 2_000_000_000;
    let mut app = app(homes());
    let mut update = projected_update(0, 10.0, 300, 0.5, NOW);
    update.details["rate_limits"][0]["primary"]["remaining_amount"] = json!(42);
    update.details["rate_limits"][0]["secondary"] = json!({
        "duration_minutes":10080,"used_percent":10,"resets_at":NOW + 7 * 12 * 3600,"invalid":true
    });
    app.apply_update_at(update, NOW);
    let assessment = app.rows[0].usage_snapshot_assessment_at(NOW);
    assert!(matches!(
        assessment.projection(),
        Projection::Remaining { partial: true, .. }
    ));
    assert!(assessment.recommendation().is_none());
    let mut terminal = Terminal::new(TestBackend::new(168, 40)).unwrap();
    terminal
        .draw(|frame| render::draw_at(frame, &app, NOW))
        .unwrap();
    let screen = terminal.backend().to_string();
    let (list, details) = screen
        .split_once("╭ homes")
        .unwrap()
        .1
        .split_once('╰')
        .unwrap();
    for pane in [list, details] {
        assert!(pane.contains("42 left (90%)"), "{screen}");
    }
    assert!(details.contains("partial data"), "{screen}");
}

#[test]
fn details_distinguish_not_started_from_unknown_and_preserve_partial_balances() {
    const NOW: u64 = 2_000_000_000;
    let mut app = app(homes());
    let mut update = ready_update(0);
    update.details["rate_limits"][0]["primary"] = json!({
        "duration_minutes":300,"used_percent":0,"started":false,"resets_at":null
    });
    update.details["rate_limits"][0]["secondary"] = json!({
        "duration_minutes":10080,"used_percent":0,"remaining_amount":42,
        "resets_at":null,"invalid":true
    });
    app.apply_update_at(update, NOW);
    let mut terminal = Terminal::new(TestBackend::new(168, 40)).unwrap();
    terminal
        .draw(|frame| render::draw_at(frame, &app, NOW))
        .unwrap();
    let screen = terminal.backend().to_string();
    let details = screen
        .split_once("╭ homes")
        .unwrap()
        .1
        .split_once('╰')
        .unwrap()
        .1;
    assert!(details.contains("not started"), "{screen}");
    assert!(details.contains("42 left (100%)"), "{screen}");
    assert!(details.contains("reset unknown · partial data"), "{screen}");
}

#[test]
fn quota_counts_and_percentages_are_visible_in_the_list_and_details() {
    const NOW: u64 = 2_000_000_000;
    let mut app = app(homes());
    let mut update = projected_update(0, 24.5, 300, 0.5, NOW);
    update.details["rate_limits"][0]["primary"]["remaining_amount"] = json!(42);
    update.details["rate_limits"][0]["secondary"] = json!({
        "used_percent": 10, "duration_minutes": 10_080, "resets_at": NOW + 7 * 12 * 3600,
    });
    app.apply_update_at(update, NOW);
    for width in [46, 60, 80, 120, 168] {
        let mut terminal = Terminal::new(TestBackend::new(width, 40)).unwrap();
        terminal
            .draw(|frame| render::draw_at(frame, &app, NOW))
            .unwrap();
        let screen = terminal.backend().to_string();
        let (_, homes) = screen.split_once("╭ homes").unwrap();
        let (list, details) = homes.split_once('╰').unwrap();
        for pane in [list, details] {
            assert!(pane.contains("42 left (75.5%)"), "{width}: {screen}");
        }
        assert!(list.contains("~51% left"), "{width}: {screen}");
        if width == 60 {
            assert!(list.contains("~80% left"), "{width}: {screen}");
        }
        assert!(details.contains("~51% left at reset"), "{width}: {screen}");
    }
}

#[test]
fn list_keeps_stale_with_the_balance_when_identity_or_projection_is_long() {
    const NOW: u64 = 2_000_000_000;
    for (count, label) in [(42, "42 left (75.5%)"), (12345, "12345 left (75.5%)")] {
        let mut homes = homes();
        homes[0].name = "/tmp/ExampleProject/long-profile-name".into();
        let mut app = app(homes);
        let mut update = projected_update(0, 24.5, 300, 0.5, NOW);
        update.details["account"]["email"] = json!("long-example-account@example.com");
        update.details["rate_limits"][0]["primary"]["remaining_amount"] = json!(count);
        app.apply_update_at(update, NOW);
        for width in [46, 59, 60, 64, 80, 104, 120, 168] {
            let mut terminal = Terminal::new(TestBackend::new(width, 12)).unwrap();
            terminal
                .draw(|frame| render::draw_at(frame, &app, NOW + 15 * 60))
                .unwrap();
            let screen = terminal.backend().to_string();
            let list = screen
                .split_once("╭ homes")
                .unwrap()
                .1
                .split('╰')
                .next()
                .unwrap();
            assert!(
                list.lines()
                    .any(|line| line.contains(label) && line.contains("stale")),
                "{width}: {screen}"
            );
        }
    }
}

#[test]
fn count_only_balances_are_visible_for_each_home_in_the_list() {
    const NOW: u64 = 2_000_000_000;
    let mut app = app(homes());
    for (index, count) in [0, 42].into_iter().enumerate() {
        let mut update = ready_update(index);
        update.details["rate_limits"][0]["primary"] =
            json!({"remaining_amount":count,"duration_minutes":300});
        app.apply_update_at(update, NOW);
        assert!(matches!(
            app.rows[index].projection(),
            Projection::Unavailable
        ));
    }
    for width in [46, 80, 120, 168] {
        let mut terminal = Terminal::new(TestBackend::new(width, 30)).unwrap();
        terminal
            .draw(|frame| render::draw_at(frame, &app, NOW))
            .unwrap();
        let rendered = terminal.backend().to_string();
        let list = rendered
            .split("╭ homes")
            .nth(1)
            .unwrap()
            .split('╰')
            .next()
            .unwrap();
        assert!(
            list.contains("0 left") && list.contains("42 left"),
            "{width}: {rendered}"
        );
        assert!(!list.contains("?%"), "{width}: {rendered}");
    }
}
