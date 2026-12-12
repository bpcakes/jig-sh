//! Fit the cells together before drawing. The status includes the freshness
//! of the sample, so it must have space even when a balance replaces a meter.
use ratatui::text::Span;
use unicode_width::UnicodeWidthStr;

use super::{GAP, HomeLine, MAX_METER, METER_SUFFIX, MIN_METER, PREFIX_WIDTH, WindowLine};
use crate::render::{
    View,
    meter::{Bar, Look, meter, used_label},
    pad, truncate,
};

/// A refresh spinner and the stale marker, with space for an ellipsis.
pub(super) const MIN_OUTCOME: usize = 11;
const MIN_IDENTITY: usize = 14;

pub(super) struct Columns {
    pub identity: usize,
    pub label: usize,
    pub quota: usize,
    pub outcome: usize,
}

impl Columns {
    /// Each slot has an identity column and a labelled quota column. Both
    /// table layouts share one status column at the end of the line.
    pub fn fit(
        homes: &[HomeLine],
        width: usize,
        slots: usize,
        identity: usize,
        outcome: usize,
    ) -> Self {
        let label = label_width(homes);
        let available = width.saturating_sub(PREFIX_WIDTH + slots * (GAP + label + 1 + GAP));
        let balance = homes
            .iter()
            .flat_map(|home| &home.windows)
            .filter_map(|window| window.count_label.as_deref())
            .map(UnicodeWidthStr::width)
            .max()
            .unwrap_or_default();
        let quota = balance
            .max(MIN_METER + METER_SUFFIX)
            .min(available.saturating_sub(MIN_IDENTITY + MIN_OUTCOME) / slots);
        let remaining = available.saturating_sub(quota * slots);
        let reserved = outcome.min(remaining.saturating_sub(MIN_IDENTITY));
        let identity = identity.min(remaining - reserved);
        let extra = (remaining - identity - reserved) / slots;
        let quota = quota + extra.min((MAX_METER + METER_SUFFIX).saturating_sub(quota));
        Self {
            identity,
            label,
            quota,
            outcome: available - identity - slots * quota,
        }
    }
}

pub(super) fn label_width(homes: &[HomeLine]) -> usize {
    homes
        .iter()
        .flat_map(|home| home.windows.iter().map(|window| window.label.width()))
        .max()
        .unwrap_or(2)
        .min(6)
}

pub(super) fn column(
    homes: &[HomeLine],
    header: &str,
    text: impl Fn(&HomeLine) -> &String,
) -> usize {
    homes
        .iter()
        .map(|home| text(home).width())
        .chain([header.width()])
        .max()
        .unwrap_or(0)
}

/// The window label, optional meter, and quota.
pub(super) fn window_spans(
    view: &View<'_>,
    home: &HomeLine,
    window: &WindowLine,
    label_width: usize,
    width: usize,
) -> Vec<Span<'static>> {
    let mut spans = vec![Span::styled(
        pad(&truncate(&window.label, label_width), label_width + 1),
        home.secondary_style(view),
    )];
    // Let a count use the meter's space when both won't fit in this column.
    let quota = window
        .count_label
        .clone()
        .unwrap_or_else(|| used_label(window.gauge));
    let meter_width = width.saturating_sub(quota.width() + 1);
    if window.count_label.is_some() && (window.gauge.used.is_none() || meter_width < MIN_METER) {
        spans.push(Span::styled(
            pad(&truncate(&quota, width), width),
            home.text_style(view),
        ));
        return spans;
    }
    spans.extend(meter(
        view.theme,
        window.gauge,
        meter_width,
        Look {
            bar: Bar::Line,
            stale: window.stale,
            selected: home.selected,
        },
    ));
    spans.push(Span::styled(format!(" {quota}"), home.text_style(view)));
    spans
}
