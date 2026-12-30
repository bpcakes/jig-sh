use super::*;

#[test]
fn missing_duration_preserves_known_usage_with_or_without_reset() {
    let now = chrono::Utc::now().timestamp();
    for omit_duration in [false, true] {
        for reset in [None, Some(Value::Null), Some(json!(now + 60))] {
            for used in [0.0, 40.0, 100.0] {
                let mut details = usage(used, used);
                for key in ["primary", "secondary"] {
                    let window = details["rate_limits"][0][key].as_object_mut().unwrap();
                    window.insert("duration_minutes".into(), Value::Null);
                    if omit_duration {
                        window.remove("duration_minutes");
                    }
                    window.remove("resets_at");
                    if let Some(reset) = &reset {
                        window.insert("resets_at".into(), reset.clone());
                    }
                }
                let result = assessment::assess(&details, "example", now);
                assert_eq!(result.remaining_percent, Some(100.0 - used));
                assert_eq!(
                    result.reason,
                    if used < 100.0 {
                        Reason::Eligible
                    } else {
                        Reason::Exhausted
                    }
                );
                let serialized = serde_json::to_value(result).unwrap();
                assert!(serialized["limiting_window"]["duration_minutes"].is_null());
                assert_eq!(
                    serialized["limiting_window"]["resets_at"],
                    reset.clone().unwrap_or(Value::Null)
                );
            }
        }
    }
}

#[test]
fn absent_duration_does_not_disable_reset_or_utilization_validation() {
    let now = chrono::Utc::now().timestamp();
    for (field, value, reason) in [
        ("resets_at", json!(now), Reason::StaleUsage),
        ("resets_at", json!(now - 1), Reason::StaleUsage),
        ("resets_at", json!("invalid"), Reason::InvalidUsage),
        ("used_percent", Value::Null, Reason::InvalidUsage),
    ] {
        let mut details = usage(0.0, 0.0);
        details["rate_limits"][0]["primary"]["duration_minutes"] = Value::Null;
        details["rate_limits"][0]["primary"][field] = value;
        assert_eq!(assessment::assess(&details, "example", now).reason, reason);
    }
}

#[test]
fn malformed_durations_are_not_treated_as_absent_even_without_reset() {
    let now = chrono::Utc::now().timestamp();
    for duration in [
        json!(0),
        json!(-1),
        json!(1.5),
        json!("300"),
        json!(false),
        json!({}),
        json!(i64::MAX),
        json!(u64::MAX),
    ] {
        let mut details = usage(0.0, 0.0);
        details["rate_limits"][0]["primary"]["resets_at"] = Value::Null;
        details["rate_limits"][0]["primary"]["duration_minutes"] = duration;
        assert_eq!(
            assessment::assess(&details, "example", now).reason,
            Reason::InvalidUsage
        );
    }
}

#[test]
fn staggered_weeks_favor_the_higher_hourly_rate_before_and_after_reset() {
    let now = chrono::Utc::now().timestamp();
    // The second account resets tomorrow, then starts a new week.
    for (used, days, expected) in [(50, 1, 1), (95, 1, 0), (0, 7, 1), (40, 7, 0)] {
        let mut first = usage(95.0, 40.0);
        first["banked_resets"] = json!(4);
        first["rate_limits"][0]["secondary"]["resets_at"] = json!(now + 6 * 86400);
        let mut second = usage(0.0, used as f64);
        second["rate_limits"][0]["secondary"]["resets_at"] = json!(now + days * 86400);
        let provider = ExampleProvider {
            samples: vec![(0, first), (1, second)],
            wait_for_cancel: false,
        };
        let choice = select(&provider, &|| false).unwrap();
        assert_eq!(choice.report["selected_index"], expected, "{used} {days}");
    }
}

#[test]
fn weekly_in_primary_beats_short_only_unless_another_window_is_exhausted() {
    for (short, expected) in [(99.0, 1), (100.0, 0)] {
        let mut first = usage(0.0, 0.0);
        first["rate_limits"][0]["secondary"] = Value::Null;
        let mut second = usage(short, 80.0);
        let bucket = &mut second["rate_limits"][0];
        let weekly = bucket["secondary"].take();
        bucket["secondary"] = bucket["primary"].take();
        bucket["primary"] = weekly;
        let provider = ExampleProvider {
            samples: vec![(0, first), (1, second)],
            wait_for_cancel: false,
        };
        let choice = select(&provider, &|| false).unwrap();
        assert_eq!(choice.report["selected_index"], expected);
    }
}

#[test]
fn weekly_rate_uses_each_pools_own_reset_and_fractional_hours() {
    let now = chrono::Utc::now().timestamp();
    let mut sample = usage(10.0, 90.0);
    sample["rate_limits"][0]["secondary"]["resets_at"] = json!(now + 1800);
    let assess = |sample: &Value| assessment::assess(sample, "example", now).weekly.unwrap();
    assert_eq!(assess(&sample).percentage_points_per_hour, 20.0);

    sample["rate_limits"].as_array_mut().unwrap().push(json!({
        "id": "other",
        "primary": {"duration_minutes": 10080, "used_percent": 40, "resets_at": now + 144 * 3600}
    }));
    assert_eq!(assess(&sample).percentage_points_per_hour, 60.0 / 144.0);
    sample["rate_limits"][1]["primary"]["resets_at"] = Value::Null;
    let weekly = assess(&sample);
    assert_eq!(weekly.percentage_points_per_hour, 60.0 / 168.0);
    assert_eq!(weekly.resets_at, None);
}

#[test]
fn past_weekly_resets_restore_only_that_window_and_near_resets_keep_fractional_hours() {
    let now = chrono::Utc::now().timestamp();
    for at in [now - 3600, now] {
        let mut sample = usage(25.0, 100.0);
        sample["rate_limits"][0]["secondary"]["resets_at"] = json!(at);
        let result = assessment::assess(&sample, "example", now);
        assert_eq!(result.reason, Reason::Eligible);
        assert_eq!(result.remaining_percent, Some(75.0));
        let week = result.weekly.unwrap();
        assert!(week.assumed_reset);
        assert_eq!(week.percentage_points_per_hour, 100.0 / 168.0);
        sample["rate_limits"][0]["primary"]["used_percent"] = json!(100);
        assert_eq!(
            assessment::assess(&sample, "example", now).reason,
            Reason::Exhausted
        );
    }
    let mut sample = usage(20.0, 98.0);
    sample["rate_limits"][0]["secondary"]["resets_at"] = json!(now + 600);
    let week = assessment::assess(&sample, "example", now).weekly.unwrap();
    assert_eq!(week.percentage_points_per_hour, 12.0);
    assert!(!week.assumed_reset);
}

#[test]
fn nearly_spent_short_window_caps_a_fast_week_until_short_reset_is_close() {
    let now = chrono::Utc::now().timestamp();
    for (seconds, expected) in [(4 * 3600, 1), (600, 0)] {
        let mut first = usage(99.0, 50.0);
        first["rate_limits"][0]["primary"]["resets_at"] = json!(now + seconds);
        first["rate_limits"][0]["secondary"]["resets_at"] = json!(now + 86400);
        let provider = ExampleProvider {
            samples: vec![(0, first), (1, usage(10.0, 40.0))],
            wait_for_cancel: false,
        };
        let choice = select(&provider, &|| false).unwrap();
        assert_eq!(choice.report["selected_index"], expected);
    }
}

#[test]
fn comparable_tiers_weight_capacity_and_unknown_tiers_keep_equal_weights() {
    for (tier, expected) in [
        (json!("default_claude_max_20x"), 1),
        (json!("default_claude_max_5x"), 0),
        (Value::Null, 0),
    ] {
        let mut first = usage(10.0, 40.0);
        first["rate_limits"][0]["capacity_tier"] = json!("default_claude_max_5x");
        let mut second = usage(10.0, 80.0);
        second["rate_limits"][0]["capacity_tier"] = tier;
        let provider = ExampleProvider {
            samples: vec![(0, first), (1, second)],
            wait_for_cancel: false,
        };
        let choice = select(&provider, &|| false).unwrap();
        assert_eq!(choice.report["selected_index"], expected);
    }
}

#[test]
fn only_known_absence_of_a_short_limit_breaks_equal_adjusted_scores() {
    let mut capped = usage(0.0, 20.0);
    capped["banked_resets"] = json!(3);
    capped["rate_limits"][0]["secondary"]["resets_at"] = Value::Null;
    let mut other = capped.clone();
    other["banked_resets"] = json!(0);
    other["rate_limits"][0]["primary"]["duration_minutes"] = Value::Null;
    let choose = |sample: &Value| {
        let provider = ExampleProvider {
            samples: vec![(0, capped.clone()), (1, sample.clone())],
            wait_for_cancel: false,
        };
        select(&provider, &|| false).unwrap().report
    };
    let unknown = choose(&other);
    assert!(unknown["candidates"][1]["assessment"]["has_five_hour_limit"].is_null());
    assert_eq!(unknown["selected_index"], 0);
    other["rate_limits"][0]["primary"] = Value::Null;
    assert_eq!(choose(&other)["selected_index"], 1);
    other["rate_limits"][0]["secondary"]["used_percent"] = json!(21);
    assert_eq!(choose(&other)["selected_index"], 0);
}

#[test]
fn rejected_usage_retains_known_limit_status_without_becoming_eligible() {
    for (duration, expected) in [
        (json!(300), json!(true)),
        (json!(10080), json!(false)),
        (Value::Null, Value::Null),
    ] {
        let mut sample = usage(20.0, 40.0);
        sample["rate_limits"][0]["primary"]["duration_minutes"] = duration;
        sample["rate_limits"][0]["secondary"]["resets_at"] = json!("invalid");
        let mut reversed = sample.clone();
        reversed["rate_limits"][0]["primary"] = sample["rate_limits"][0]["secondary"].clone();
        reversed["rate_limits"][0]["secondary"] = sample["rate_limits"][0]["primary"].clone();
        let selection = select(
            &ExampleProvider {
                samples: vec![(0, sample), (1, reversed)],
                wait_for_cancel: false,
            },
            &|| false,
        )
        .unwrap();
        assert!(selection.home.is_none());
        for row in selection.report["candidates"].as_array().unwrap() {
            assert_eq!(row["assessment"]["reason"], "invalid_usage");
            assert_eq!(row["assessment"]["has_five_hour_limit"], expected);
            assert!(row["score"].is_null());
        }
    }
}
