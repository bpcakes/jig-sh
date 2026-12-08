use super::*;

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

#[test]
fn rendering_shows_loading_then_selected_account_and_usage() {
    let backend = TestBackend::new(120, 30);
    let mut terminal = Terminal::new(backend).unwrap();
    let mut app = app(homes());

    terminal.draw(|frame| render::draw(frame, &app)).unwrap();
    let loading = terminal.backend().to_string();
    let loading_text = loading
        .replace(['│', '"'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    assert!(loading.contains("Codex Home Picker"), "{loading}");
    assert!(loading.contains("loading"), "{loading}");
    assert!(loading_text.contains("You can launch now."), "{loading}");

    const NOW: u64 = 2_000_000_000;
    app.apply_update_at(projected_update(0, 25.0, 10_080, 0.5, NOW), NOW);
    terminal
        .draw(|frame| render::draw_at(frame, &app, NOW))
        .unwrap();
    let ready = terminal.backend().to_string();
    assert!(ready.contains("person@example.com"), "{ready}");
    assert!(ready.contains("25%"), "{ready}");
    // Selected, best at current pace, and current.
    assert!(ready.contains("›◆●"), "{ready}");
    assert!(ready.contains("◆ best projected headroom"), "{ready}");
    assert!(ready.contains("Usage sample"), "{ready}");
    assert!(ready.contains("just now"), "{ready}");
    assert!(
        ready.contains("At current pace: ~50% left at reset"),
        "{ready}"
    );
}

#[test]
fn rendering_marks_projection_as_an_aging_usage_snapshot() {
    const OBSERVED_AT: u64 = 2_000_000_000;
    let backend = TestBackend::new(120, 30);
    let mut terminal = Terminal::new(backend).unwrap();
    let mut app = app(homes());
    app.apply_update_at(
        projected_update(0, 25.0, 10_080, 0.5, OBSERVED_AT),
        OBSERVED_AT,
    );

    terminal
        .draw(|frame| render::draw_at(frame, &app, OBSERVED_AT + 3_600))
        .unwrap();

    let rendered = terminal.backend().to_string();
    assert!(rendered.contains("Usage sample"), "{rendered}");
    assert!(rendered.contains("1h ago"), "{rendered}");
    // Another home is still inspecting, so refresh waits for that round.
    let text = rendered
        .replace(['│', '"'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    assert!(
        text.contains("r refreshes once inspection finishes"),
        "{rendered}"
    );
}

#[test]
fn rendering_labels_sub_minute_reset_countdowns_without_zero_minutes() {
    const NOW: u64 = 2_000_000_000;
    let backend = TestBackend::new(120, 30);
    let mut terminal = Terminal::new(backend).unwrap();
    let mut app = app(homes());
    let mut update = ready_update(0);
    update.details["rate_limits"][0]["primary"]["resets_at"] = json!(NOW + 59);
    app.apply_update_at(update, NOW);

    terminal
        .draw(|frame| render::draw_at(frame, &app, NOW))
        .unwrap();

    let rendered = terminal.backend().to_string();
    assert!(rendered.contains("resets in <1m"), "{rendered}");
    assert!(!rendered.contains("resets in 0m"), "{rendered}");
}

#[test]
fn stale_projection_is_labeled_and_no_longer_recommended_in_the_list() {
    const OBSERVED_AT: u64 = 2_000_000_000;
    let backend = TestBackend::new(180, 30);
    let mut terminal = Terminal::new(backend).unwrap();
    let mut app = app(homes());
    app.apply_update_at(
        projected_update(0, 25.0, 10_080, 0.5, OBSERVED_AT),
        OBSERVED_AT,
    );
    let stale_at = OBSERVED_AT + 15 * 60;

    assert_eq!(app.best_projection_index_at(OBSERVED_AT), Some(0));
    assert_eq!(app.best_projection_index_at(stale_at), None);
    terminal
        .draw(|frame| render::draw_at(frame, &app, stale_at))
        .unwrap();

    let rendered = terminal.backend().to_string();
    assert!(rendered.contains("stale · wk ~50% left"), "{rendered}");
    assert!(
        rendered.contains("stale · 25% used · resets in"),
        "{rendered}"
    );
    assert!(
        rendered.contains("stale · At current pace: ~50% left at reset"),
        "{rendered}"
    );
    assert!(!rendered.contains("◆"), "{rendered}");
    assert!(rendered.contains("no rankable projection"), "{rendered}");
}

#[test]
fn stale_remaining_is_labeled_even_when_projection_metadata_is_unavailable() {
    const OBSERVED_AT: u64 = 2_000_000_000;
    let backend = TestBackend::new(168, 30);
    let mut terminal = Terminal::new(backend).unwrap();
    let mut app = app(homes());
    app.apply_update_at(ready_update(0), OBSERVED_AT);

    terminal
        .draw(|frame| render::draw_at(frame, &app, OBSERVED_AT + 15 * 60))
        .unwrap();

    let rendered = terminal.backend().to_string();
    assert!(
        rendered.contains("stale · projection unavailable"),
        "{rendered}"
    );
    assert!(rendered.contains("stale · 25% used"), "{rendered}");
    assert!(
        rendered.contains("stale · At current pace: projection unavailable"),
        "{rendered}"
    );
}

#[test]
fn common_width_lists_keep_stale_state_visible() {
    const OBSERVED_AT: u64 = 2_000_000_000;
    for width in [100, 120] {
        let backend = TestBackend::new(width, 30);
        let mut terminal = Terminal::new(backend).unwrap();
        let mut app = app(homes());
        app.apply_update_at(
            projected_update(0, 25.0, 10_080, 0.5, OBSERVED_AT),
            OBSERVED_AT,
        );

        terminal
            .draw(|frame| render::draw_at(frame, &app, OBSERVED_AT + 15 * 60))
            .unwrap();

        let rendered = terminal.backend().to_string();
        // The list names the stale outcome in text, not only in muted color.
        let list = rendered
            .split("╭ homes")
            .nth(1)
            .unwrap()
            .split("╰")
            .next()
            .unwrap();
        assert!(list.contains("stale · "), "{width}: {rendered}");
        assert!(list.contains("~50% left"), "{width}: {rendered}");
    }
}

#[test]
fn details_only_label_an_observed_usage_sample() {
    const NOW: u64 = 2_000_000_000;
    let cases = [
        json!({
            "account": null,
            "status": "not logged in",
            "rate_limits": [],
            "inspection_error": null,
            "usage_error": null
        }),
        json!({
            "account": null,
            "status": "unknown",
            "rate_limits": [],
            "inspection_error": "app-server unavailable",
            "usage_error": null
        }),
        json!({
            "account": {
                "type": "chatgpt",
                "email": "person@example.com",
                "plan_type": "pro"
            },
            "status": "authenticated",
            "rate_limits": [],
            "inspection_error": null,
            "usage_error": "usage unavailable"
        }),
    ];

    for details in cases {
        let backend = TestBackend::new(120, 30);
        let mut terminal = Terminal::new(backend).unwrap();
        let mut app = app(homes());
        app.apply_update_at(HomeUpdate { index: 0, details }, NOW);

        terminal
            .draw(|frame| render::draw_at(frame, &app, NOW))
            .unwrap();

        let rendered = terminal.backend().to_string();
        assert!(!rendered.contains("Usage sample"), "{rendered}");
    }
}

#[test]
fn usage_errors_are_not_mislabeled_as_stale_snapshots() {
    const OBSERVED_AT: u64 = 2_000_000_000;
    let backend = TestBackend::new(168, 30);
    let mut terminal = Terminal::new(backend).unwrap();
    let mut app = app(homes());
    let mut failed = ready_update(0);
    failed.details["usage_error"] = json!("usage unavailable");
    app.apply_update_at(failed, OBSERVED_AT);

    terminal
        .draw(|frame| render::draw_at(frame, &app, OBSERVED_AT + 15 * 60))
        .unwrap();

    let rendered = terminal.backend().to_string();
    assert!(rendered.contains("usage error"), "{rendered}");
    assert!(!rendered.contains("stale · usage error"), "{rendered}");
    assert!(
        !rendered.contains("stale · error: usage unavailable"),
        "{rendered}"
    );
}

#[test]
fn over_pace_recommendation_is_labeled_as_the_least_projected_overrun() {
    const NOW: u64 = 2_000_000_000;
    let backend = TestBackend::new(168, 30);
    let mut terminal = Terminal::new(backend).unwrap();
    let mut app = app(homes());
    app.apply_update_at(projected_update(0, 60.0, 10_080, 0.5, NOW), NOW);
    app.apply_update_at(projected_update(1, 70.0, 10_080, 0.5, NOW), NOW);

    terminal
        .draw(|frame| render::draw_at(frame, &app, NOW))
        .unwrap();

    let rendered = terminal.backend().to_string();
    assert!(rendered.contains("›◆●"), "{rendered}");
    assert!(rendered.contains("least projected overrun"), "{rendered}");
    assert!(rendered.contains("runs out early"), "{rendered}");
    assert!(!rendered.contains("best projected headroom"), "{rendered}");
}

#[test]
fn common_width_lists_keep_non_selected_projection_outcomes_visible() {
    const NOW: u64 = 2_000_000_000;
    for width in [100, 120] {
        let backend = TestBackend::new(width, 30);
        let mut terminal = Terminal::new(backend).unwrap();
        let mut app = app(homes());
        app.apply_update_at(projected_update(0, 25.0, 10_080, 0.5, NOW), NOW);
        app.apply_update_at(projected_update(1, 60.0, 10_080, 0.5, NOW), NOW);

        terminal
            .draw(|frame| render::draw_at(frame, &app, NOW))
            .unwrap();

        let rendered = terminal.backend().to_string();
        assert!(
            rendered.contains("person@example.com"),
            "{width}: {rendered}"
        );
        assert!(rendered.contains("60%"), "{width}: {rendered}");
        assert!(rendered.contains("runs out ~1.2d"), "{width}: {rendered}");
    }
}

#[test]
fn common_width_lists_keep_each_non_selected_account_visible() {
    const NOW: u64 = 2_000_000_000;
    let backend = TestBackend::new(120, 30);
    let mut terminal = Terminal::new(backend).unwrap();
    let mut app = app(homes());
    let mut second = projected_update(1, 60.0, 10_080, 0.5, NOW);
    second.details["account"]["email"] = json!("work@example.com");
    app.apply_update_at(projected_update(0, 25.0, 10_080, 0.5, NOW), NOW);
    app.apply_update_at(second, NOW);

    terminal
        .draw(|frame| render::draw_at(frame, &app, NOW))
        .unwrap();

    let rendered = terminal.backend().to_string();
    assert!(rendered.contains("work@example.com"), "{rendered}");
}

#[test]
fn compact_warmup_shows_current_remaining_instead_of_only_collecting() {
    const NOW: u64 = 2_000_000_000;
    let backend = TestBackend::new(50, 20);
    let mut terminal = Terminal::new(backend).unwrap();
    let mut app = app(homes());
    app.apply_update_at(projected_update(0, 95.0, 10_080, 0.03, NOW), NOW);

    terminal
        .draw(|frame| render::draw_at(frame, &app, NOW))
        .unwrap();

    let rendered = terminal.backend().to_string();
    assert!(rendered.contains("wk 5% left · collecting"), "{rendered}");
    assert_eq!(app.best_projection_index_at(NOW), None);
}

#[test]
fn full_table_breakpoint_keeps_long_projection_labels_visible() {
    const NOW: u64 = 2_000_000_000;
    let backend = TestBackend::new(180, 30);
    let mut terminal = Terminal::new(backend).unwrap();
    let mut app = app(homes());
    let mut exhausted = projected_update(1, 100.0, 10_080, 0.5, NOW);
    exhausted.details["account"]["email"] = json!("work@example.com");
    app.apply_update_at(projected_update(0, 25.0, 10_080, 0.5, NOW), NOW);
    app.apply_update_at(exhausted, NOW);

    terminal
        .draw(|frame| render::draw_at(frame, &app, NOW))
        .unwrap();

    let rendered = terminal.backend().to_string();
    assert!(rendered.contains("wk exhausted"), "{rendered}");
}

#[test]
fn compact_layout_keeps_the_projection_visible() {
    const NOW: u64 = 2_000_000_000;
    let backend = TestBackend::new(50, 20);
    let mut terminal = Terminal::new(backend).unwrap();
    let mut app = app(homes());
    app.apply_update_at(projected_update(0, 25.0, 10_080, 0.5, NOW), NOW);

    terminal
        .draw(|frame| render::draw_at(frame, &app, NOW))
        .unwrap();

    let rendered = terminal.backend().to_string();
    assert!(rendered.contains("projection"), "{rendered}");
    assert!(rendered.contains("person@example.com"), "{rendered}");
    assert!(rendered.contains("wk ~50% left"), "{rendered}");
}

#[test]
fn filtered_compact_layout_keeps_a_row_visible_at_the_minimum_size() {
    const NOW: u64 = 2_000_000_000;
    let backend = TestBackend::new(46, 12);
    let mut terminal = Terminal::new(backend).unwrap();
    let mut app = app(homes());
    app.apply_update_at(projected_update(0, 25.0, 10_080, 0.5, NOW), NOW);
    app.searching = true;
    app.push_filter('c');

    terminal
        .draw(|frame| render::draw_at(frame, &app, NOW))
        .unwrap();

    let rendered = terminal.backend().to_string();
    assert!(rendered.contains("person@example.com"), "{rendered}");
}

#[test]
fn compact_layout_names_inspection_errors_and_signed_out_accounts() {
    const NOW: u64 = 2_000_000_000;
    let backend = TestBackend::new(50, 20);
    let mut terminal = Terminal::new(backend).unwrap();
    let mut app = app(homes());
    let mut failed = ready_update(0);
    failed.details["inspection_error"] = json!("app-server failed");
    app.apply_update(failed);
    app.apply_update(HomeUpdate {
        index: 1,
        details: json!({
            "account": null,
            "status": "not logged in",
            "rate_limits": [],
            "inspection_error": null,
            "usage_error": null
        }),
    });

    terminal
        .draw(|frame| render::draw_at(frame, &app, NOW))
        .unwrap();

    let rendered = terminal.backend().to_string();
    assert!(rendered.contains("inspection error"), "{rendered}");
    assert!(rendered.contains("signed out"), "{rendered}");
}

#[test]
fn compact_layout_names_usage_errors() {
    const NOW: u64 = 2_000_000_000;
    let backend = TestBackend::new(50, 20);
    let mut terminal = Terminal::new(backend).unwrap();
    let mut app = app(homes());
    let mut failed = ready_update(0);
    failed.details["usage_error"] = json!("usage unavailable");
    app.apply_update(failed);

    terminal
        .draw(|frame| render::draw_at(frame, &app, NOW))
        .unwrap();

    let rendered = terminal.backend().to_string();
    assert!(rendered.contains("usage error"), "{rendered}");
}
