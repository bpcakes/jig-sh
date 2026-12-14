//! Shared terminal lifecycle and cooperative worker foundations for Jig TUIs.

use std::{
    cell::Cell,
    io::{self, IsTerminal, Stdout, Write},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, TryRecvError},
    },
    thread::{self, JoinHandle},
};

use anyhow::{Context, Result, bail};
use crossterm::{
    cursor::{Hide, MoveTo, Show},
    event::{
        DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
        KeyEvent, KeyEventKind,
    },
    execute,
    terminal::{
        Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode,
        enable_raw_mode,
    },
};
use ratatui::{Terminal, backend::CrosstermBackend, layout::Rect};

/// Scroll offset state shared by list views that reset when their viewport height changes.
#[derive(Clone, Debug, Default)]
pub struct ListViewportState {
    offset: Cell<usize>,
    height: Cell<u16>,
}

impl ListViewportState {
    /// Returns the current offset, resetting it when the viewport height changes.
    pub fn offset_for_height(&self, height: u16) -> usize {
        if self.height.replace(height) != height {
            self.offset.set(0);
        }
        self.offset.get()
    }

    /// Records the offset selected by the list renderer.
    pub fn set_offset(&self, offset: usize) {
        self.offset.set(offset);
    }

    /// Resets the list to its first row without changing its known viewport height.
    pub fn reset(&self) {
        self.offset.set(0);
    }
}

/// Requires both terminal input and output for a full-screen interface.
pub fn require_terminal(command: &str, fallback: &str) -> Result<()> {
    require_terminal_with_state(
        command,
        fallback,
        io::stdin().is_terminal(),
        io::stdout().is_terminal(),
    )
}

/// Testable terminal requirement check with explicit input/output state.
pub fn require_terminal_with_state(
    command: &str,
    fallback: &str,
    stdin_is_terminal: bool,
    stdout_is_terminal: bool,
) -> Result<()> {
    match (stdin_is_terminal, stdout_is_terminal) {
        (true, true) => Ok(()),
        (false, false) => {
            bail!("`{command}` requires terminal input and output; {fallback}")
        }
        (false, true) => bail!("`{command}` requires terminal input; {fallback}"),
        (true, false) => bail!("`{command}` requires terminal output; {fallback}"),
    }
}

/// Returns true for key presses and repeats, excluding release-only events.
pub const fn is_actionable_key(key: KeyEvent) -> bool {
    matches!(key.kind, KeyEventKind::Press | KeyEventKind::Repeat)
}

/// Clamps a Ratatui render area so its linear cell indexes fit in `u16`.
///
/// Ratatui 0.29 represents [`Rect::area`] as `u32`, but its buffer diff path
/// still narrows cell positions to `u16`. Every Jig TUI should render and make
/// layout decisions against this area rather than an unclamped frame area.
pub const fn ratatui_render_area(area: Rect) -> Rect {
    match u16::MAX.checked_div(area.width) {
        None => area,
        Some(safe_height) => Rect::new(area.x, area.y, area.width, {
            if area.height < safe_height {
                area.height
            } else {
                safe_height
            }
        }),
    }
}

/// Replaces terminal control and unsafe directional-format characters in display text.
///
/// Exact machine-readable values should remain unchanged; use this only at a human-facing
/// terminal boundary.
pub fn sanitize_text(text: &str) -> String {
    text.chars()
        .map(|character| {
            if is_terminal_safe_character(character) {
                character
            } else {
                '\u{fffd}'
            }
        })
        .collect()
}

/// Returns whether one character is safe to emit at a human-facing terminal boundary.
///
/// This excludes terminal controls and Unicode formatting characters that can
/// reorder, hide, or otherwise misrepresent surrounding text.
pub fn is_terminal_safe_character(character: char) -> bool {
    !character.is_control() && !is_unsafe_format_character(character)
}

/// Formats a bounded percentage without rounding a positive value to zero or
/// a sub-100 value to 100.
pub fn format_percent(percent: f64) -> String {
    let rounded_tenth = (percent * 10.0).round() / 10.0;
    let displayed = if percent > 0.0 && rounded_tenth <= 0.0 {
        0.1
    } else if percent < 100.0 && rounded_tenth >= 100.0 {
        99.9
    } else {
        rounded_tenth
    };
    if displayed.round() == displayed {
        format!("{displayed:.0}%")
    } else {
        format!("{displayed:.1}%")
    }
}

/// Formats a positive countdown in the largest whole minute, hour, or day unit.
pub fn format_countdown(seconds: u64) -> String {
    if seconds < 60 {
        "<1m".into()
    } else if seconds < 3_600 {
        format!("{}m", seconds / 60)
    } else if seconds < 86_400 {
        format!("{}h", seconds / 3_600)
    } else {
        format!("{}d", seconds / 86_400)
    }
}

/// Deterministic quality score for a case-insensitive fuzzy text match.
///
/// Exact, prefix, substring, and ordered-subsequence matches sort in that
/// order. Lower scores are better; `None` means the query is not a subsequence
/// of the candidate.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct FuzzyMatchScore {
    kind: u8,
    span: usize,
    start: usize,
}

/// Case-folded text that can be reused across fuzzy-match scoring calls.
///
/// Construction applies the same Unicode lowercase normalization as
/// [`fuzzy_match_score`]. Scoring two prepared values performs no allocation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PreparedFuzzyText(String);

impl PreparedFuzzyText {
    /// Prepares one candidate or query for repeated fuzzy matching.
    pub fn new(text: &str) -> Self {
        Self(text.to_lowercase())
    }

    /// Scores this prepared candidate against a prepared query.
    pub fn match_score(&self, query: &Self) -> Option<FuzzyMatchScore> {
        fuzzy_match_score_normalized(&self.0, &query.0)
    }
}

/// Prepared fuzzy-search text with a stable field priority.
///
/// Lower priority values sort before fuzzy-match quality, allowing callers to
/// prefer matches from more meaningful fields without rebuilding normalized
/// search text for each query.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RankedFuzzyText {
    priority: usize,
    text: PreparedFuzzyText,
}

impl RankedFuzzyText {
    /// Prepares one ranked candidate field for repeated fuzzy matching.
    pub fn new(priority: usize, text: &str) -> Self {
        Self {
            priority,
            text: PreparedFuzzyText::new(text),
        }
    }
}

/// Returns the best match across ranked candidate fields.
///
/// Field priority is compared first and fuzzy-match quality second. `None`
/// means no field contains the query as an ordered subsequence.
pub fn best_ranked_fuzzy_match(
    candidates: &[RankedFuzzyText],
    query: &PreparedFuzzyText,
) -> Option<(usize, FuzzyMatchScore)> {
    candidates
        .iter()
        .filter_map(|candidate| {
            candidate
                .text
                .match_score(query)
                .map(|score| (candidate.priority, score))
        })
        .min()
}

/// Scores a case-insensitive fuzzy match without retaining either input.
pub fn fuzzy_match_score(candidate: &str, query: &str) -> Option<FuzzyMatchScore> {
    PreparedFuzzyText::new(candidate).match_score(&PreparedFuzzyText::new(query))
}

fn fuzzy_match_score_normalized(candidate: &str, query: &str) -> Option<FuzzyMatchScore> {
    if candidate == query {
        return Some(FuzzyMatchScore {
            kind: 0,
            span: 0,
            start: 0,
        });
    }
    if candidate.starts_with(query) {
        return Some(FuzzyMatchScore {
            kind: 1,
            span: candidate.chars().count(),
            start: 0,
        });
    }
    if let Some(start) = candidate.find(query) {
        return Some(FuzzyMatchScore {
            kind: 2,
            span: query.chars().count(),
            start,
        });
    }

    let mut query = query.chars();
    let mut expected = query.next();
    let mut start = None;
    for (index, character) in candidate.chars().enumerate() {
        if Some(character) == expected {
            start.get_or_insert(index);
            expected = query.next();
            if expected.is_none() {
                let start = start.unwrap_or_default();
                return Some(FuzzyMatchScore {
                    kind: 3,
                    span: index.saturating_sub(start).saturating_add(1),
                    start,
                });
            }
        }
    }
    None
}

fn is_unsafe_format_character(character: char) -> bool {
    matches!(
        character,
        '\u{00ad}'
            | '\u{061c}'
            | '\u{180e}'
            | '\u{200b}'
            | '\u{200e}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{206f}'
            | '\u{feff}'
            | '\u{fff9}'..='\u{fffb}'
            | '\u{e0001}'
            | '\u{e0020}'..='\u{e007f}'
    )
}

/// Optional terminal modes a session enables and always restores.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct Modes {
    bracketed_paste: bool,
    mouse: bool,
}

impl Modes {
    fn enable(self, writer: &mut impl io::Write) -> io::Result<()> {
        if self.bracketed_paste {
            execute!(writer, EnableBracketedPaste)?;
        }
        if self.mouse {
            execute!(writer, EnableMouseCapture)?;
        }
        Ok(())
    }

    /// Best effort: restoration continues past any failing step.
    fn disable(self, writer: &mut impl io::Write) {
        if self.mouse {
            let _ = execute!(writer, DisableMouseCapture);
        }
        if self.bracketed_paste {
            let _ = execute!(writer, DisableBracketedPaste);
        }
    }
}

/// Owns raw mode, alternate-screen state, cursor visibility, and restoration.
pub struct TerminalSession {
    terminal: Terminal<CrosstermBackend<Stdout>>,
    modes: Modes,
}

impl TerminalSession {
    /// Enters raw mode and the alternate screen.
    pub fn enter(label: &str) -> Result<Self> {
        Self::enter_with_modes(label, Modes::default())
    }

    /// Enters raw mode and the alternate screen with bracketed paste events.
    /// Paste mode is paired with restoration on every return and unwind path.
    pub fn enter_with_bracketed_paste(label: &str) -> Result<Self> {
        Self::enter_with_modes(
            label,
            Modes {
                bracketed_paste: true,
                ..Modes::default()
            },
        )
    }

    /// Enters raw mode and the alternate screen with mouse events. Mouse
    /// capture is paired with restoration on every return and unwind path.
    pub fn enter_with_mouse(label: &str) -> Result<Self> {
        Self::enter_with_modes(
            label,
            Modes {
                mouse: true,
                ..Modes::default()
            },
        )
    }

    fn enter_with_modes(label: &str, modes: Modes) -> Result<Self> {
        enable_raw_mode().with_context(|| format!("failed to enable {label} terminal raw mode"))?;
        let mut stdout = io::stdout();
        let enter_result =
            execute!(stdout, EnterAlternateScreen, Hide).and_then(|()| modes.enable(&mut stdout));
        if let Err(error) = enter_result {
            modes.disable(&mut stdout);
            let _ = execute!(stdout, Show, LeaveAlternateScreen);
            let _ = disable_raw_mode();
            return Err(error).with_context(|| format!("failed to enter the {label} terminal"));
        }
        let backend = CrosstermBackend::new(stdout);
        match Terminal::new(backend) {
            Ok(terminal) => Ok(Self { terminal, modes }),
            Err(error) => {
                let mut stdout = io::stdout();
                modes.disable(&mut stdout);
                let _ = execute!(stdout, Show, LeaveAlternateScreen);
                let _ = disable_raw_mode();
                Err(error).with_context(|| format!("failed to initialize the {label} terminal"))
            }
        }
    }

    /// Draws one frame.
    pub fn draw(&mut self, draw: impl FnOnce(&mut ratatui::Frame)) -> io::Result<()> {
        self.terminal.draw(draw).map(|_| ())
    }

    /// Clears Ratatui's frame and lends the alternate-screen writer to one
    /// immediate output operation. The caller must not retain the writer.
    pub fn with_direct_output<T>(
        &mut self,
        operation: impl FnOnce(&mut dyn io::Write) -> io::Result<T>,
    ) -> io::Result<T> {
        self.terminal.clear()?;
        execute!(self.terminal.backend_mut(), MoveTo(0, 0), Show)?;
        let result = operation(self.terminal.backend_mut())?;
        self.terminal.backend_mut().flush()?;
        Ok(result)
    }

    /// Erases direct alternate-screen output and invalidates Ratatui's back
    /// buffer so the next frame is redrawn in full.
    pub fn clear_direct_output(&mut self) -> io::Result<()> {
        execute!(
            self.terminal.backend_mut(),
            Clear(ClearType::All),
            MoveTo(0, 0),
            Hide
        )?;
        self.terminal.clear()?;
        self.terminal.backend_mut().flush()
    }
}

impl Drop for TerminalSession {
    fn drop(&mut self) {
        let _ = self.terminal.show_cursor();
        self.modes.disable(self.terminal.backend_mut());
        let _ = execute!(
            self.terminal.backend_mut(),
            Clear(ClearType::All),
            MoveTo(0, 0),
            Show,
            LeaveAlternateScreen
        );
        let _ = disable_raw_mode();
    }
}

/// Cloneable cooperative cancellation state shared with an owned worker.
#[derive(Clone, Debug)]
pub struct CancellationToken {
    cancelled: Arc<AtomicBool>,
}

impl CancellationToken {
    /// Reports whether cancellation has been requested.
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }
}

/// A named worker that returns one result and is cancelled and joined on drop.
pub struct CooperativeWorker<T> {
    label: String,
    cancellation: CancellationToken,
    receiver: Receiver<T>,
    handle: Option<JoinHandle<()>>,
}

impl<T: Send + 'static> CooperativeWorker<T> {
    /// Starts one named worker thread.
    pub fn spawn(
        label: impl Into<String>,
        work: impl FnOnce(CancellationToken) -> T + Send + 'static,
    ) -> Result<Self> {
        let label = label.into();
        let cancellation = CancellationToken {
            cancelled: Arc::new(AtomicBool::new(false)),
        };
        let worker_cancellation = cancellation.clone();
        let (sender, receiver) = mpsc::channel();
        let handle = thread::Builder::new()
            .name(label.clone())
            .spawn(move || {
                let result = work(worker_cancellation);
                let _ = sender.send(result);
            })
            .with_context(|| format!("failed to start the {label} worker"))?;
        Ok(Self {
            label,
            cancellation,
            receiver,
            handle: Some(handle),
        })
    }

    /// Returns the worker result when available without blocking.
    pub fn try_finish(&mut self) -> Option<std::result::Result<T, String>> {
        self.handle.as_ref()?;
        let result = match self.receiver.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => None,
        };
        Some(self.join_result(result))
    }

    /// Requests cancellation, joins, and returns the outstanding result.
    pub fn cancel_and_finish(&mut self) -> Option<std::result::Result<T, String>> {
        self.handle.as_ref()?;
        self.cancellation.cancelled.store(true, Ordering::SeqCst);
        let result = self.receiver.recv().ok();
        Some(self.join_result(result))
    }

    fn join_result(&mut self, result: Option<T>) -> std::result::Result<T, String> {
        if !self.join() {
            return Err(format!("{} worker panicked", self.label));
        }
        result.ok_or_else(|| format!("{} worker ended without returning a result", self.label))
    }

    /// Requests cancellation and joins the worker.
    pub fn cancel_and_join(&mut self) {
        self.cancellation.cancelled.store(true, Ordering::SeqCst);
        self.join();
    }

    fn join(&mut self) -> bool {
        self.handle
            .take()
            .is_none_or(|handle| handle.join().is_ok())
    }
}

impl<T> Drop for CooperativeWorker<T> {
    fn drop(&mut self) {
        self.cancellation.cancelled.store(true, Ordering::SeqCst);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{sync::mpsc, time::Duration};

    use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

    use super::*;

    #[test]
    fn list_viewport_resets_only_when_height_changes_or_reset_is_requested() {
        let viewport = ListViewportState::default();

        assert_eq!(viewport.offset_for_height(8), 0);
        viewport.set_offset(3);
        assert_eq!(viewport.offset_for_height(8), 3);
        assert_eq!(viewport.offset_for_height(5), 0);
        viewport.set_offset(2);
        viewport.reset();
        assert_eq!(viewport.offset_for_height(5), 0);
    }

    #[test]
    fn terminal_requirement_explains_redirected_streams() {
        assert!(require_terminal_with_state("jig demo", "use --json", true, true).is_ok());
        for (stdin, stdout, expected) in [
            (false, false, "terminal input and output"),
            (false, true, "terminal input"),
            (true, false, "terminal output"),
        ] {
            let error = require_terminal_with_state("jig demo", "use --json", stdin, stdout)
                .unwrap_err()
                .to_string();
            assert!(error.contains(expected), "{error}");
            assert!(error.contains("use --json"), "{error}");
        }
    }

    #[test]
    fn actionable_keys_include_press_and_repeat_only() {
        assert!(is_actionable_key(KeyEvent::new(
            KeyCode::Enter,
            KeyModifiers::NONE
        )));
        assert!(is_actionable_key(KeyEvent::new_with_kind(
            KeyCode::Down,
            KeyModifiers::NONE,
            KeyEventKind::Repeat
        )));
        assert!(!is_actionable_key(KeyEvent::new_with_kind(
            KeyCode::Down,
            KeyModifiers::NONE,
            KeyEventKind::Release
        )));
    }

    #[test]
    fn ratatui_render_area_bounds_linear_cell_indices() {
        let area = ratatui_render_area(Rect::new(0, 0, 608, 113));
        assert_eq!(area, Rect::new(0, 0, 608, 107));
        assert!(area.area() <= u32::from(u16::MAX));

        assert_eq!(
            ratatui_render_area(Rect::new(0, 0, 6_000, 20)),
            Rect::new(0, 0, 6_000, 10)
        );
        assert_eq!(ratatui_render_area(Rect::ZERO), Rect::ZERO);
    }

    #[test]
    fn terminal_text_sanitizer_replaces_controls_and_unsafe_formatting() {
        assert_eq!(
            sanitize_text("safe\u{1b}[31m\u{202e}text\u{2069}\u{200c}\u{200d}"),
            "safe\u{fffd}[31m\u{fffd}text\u{fffd}\u{200c}\u{200d}"
        );
        assert!(is_terminal_safe_character('é'));
        assert!(is_terminal_safe_character('\u{200c}'));
        assert!(!is_terminal_safe_character('\u{1b}'));
        assert!(!is_terminal_safe_character('\u{202e}'));
    }

    #[test]
    fn percentage_formatting_does_not_round_across_bounds() {
        assert_eq!(format_percent(0.04), "0.1%");
        assert_eq!(format_percent(99.98), "99.9%");
        assert_eq!(format_percent(100.0), "100%");
        assert_eq!(format_percent(42.26), "42.3%");
    }

    #[test]
    fn countdown_formatting_uses_the_largest_whole_unit() {
        assert_eq!(format_countdown(59), "<1m");
        assert_eq!(format_countdown(60), "1m");
        assert_eq!(format_countdown(90 * 60), "1h");
        assert_eq!(format_countdown(2 * 86_400), "2d");
    }

    #[test]
    fn fuzzy_match_scores_exact_prefix_substring_and_subsequence_in_order() {
        let exact = fuzzy_match_score("Vault", "vault").unwrap();
        let prefix = fuzzy_match_score("vault item", "vault").unwrap();
        let substring = fuzzy_match_score("open vault item", "vault").unwrap();
        let subsequence = fuzzy_match_score("very agile useful local tool", "vault").unwrap();
        assert!(exact < prefix);
        assert!(prefix < substring);
        assert!(substring < subsequence);
        assert!(fuzzy_match_score("secret", "vault").is_none());
    }

    #[test]
    fn fuzzy_subsequence_prefers_tighter_and_earlier_matches() {
        let tight = fuzzy_match_score("a-b-c", "abc").unwrap();
        let broad = fuzzy_match_score("a---b---c", "abc").unwrap();
        let late = fuzzy_match_score("xxa-b-c", "abc").unwrap();
        assert!(tight < broad);
        assert!(tight < late);
    }

    #[test]
    fn prepared_fuzzy_text_preserves_compatibility_scoring() {
        for (candidate, query) in [
            ("Vault", "vault"),
            ("vault item", "vault"),
            ("open vault item", "vault"),
            ("very agile useful local tool", "vault"),
            ("Straße Production", "STRASSE"),
            ("secret", "vault"),
            ("", ""),
            ("candidate", ""),
        ] {
            assert_eq!(
                PreparedFuzzyText::new(candidate).match_score(&PreparedFuzzyText::new(query)),
                fuzzy_match_score(candidate, query),
                "candidate={candidate:?}, query={query:?}"
            );
        }
    }

    #[test]
    fn ranked_fuzzy_text_prefers_field_priority_then_match_quality() {
        let candidates = [
            RankedFuzzyText::new(1, "vault"),
            RankedFuzzyText::new(0, "open vault item"),
            RankedFuzzyText::new(0, "vault item"),
        ];
        let query = PreparedFuzzyText::new("vault");

        assert_eq!(
            best_ranked_fuzzy_match(&candidates, &query),
            Some((0, fuzzy_match_score("vault item", "vault").unwrap()))
        );
        assert_eq!(
            best_ranked_fuzzy_match(&candidates, &PreparedFuzzyText::new("missing")),
            None
        );
    }

    #[test]
    fn cooperative_worker_returns_results_and_joins() {
        let mut worker = CooperativeWorker::spawn("test-result", |_| 42).unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(1);
        loop {
            if let Some(result) = worker.try_finish() {
                assert_eq!(result.unwrap(), 42);
                break;
            }
            assert!(std::time::Instant::now() < deadline);
            std::thread::yield_now();
        }
        assert!(worker.try_finish().is_none());
    }

    #[test]
    fn cooperative_worker_observes_cancellation_before_join() {
        let (sender, receiver) = mpsc::channel();
        let mut worker = CooperativeWorker::spawn("test-cancel", move |cancelled| {
            while !cancelled.is_cancelled() {
                std::thread::yield_now();
            }
            sender.send(()).unwrap();
        })
        .unwrap();

        worker.cancel_and_join();
        receiver.recv_timeout(Duration::from_secs(1)).unwrap();
    }

    #[test]
    fn cooperative_worker_reports_panics() {
        let mut worker = CooperativeWorker::spawn("test-panic", |_| {
            panic!("expected worker panic");
        })
        .unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(1);
        loop {
            if let Some(result) = worker.try_finish() {
                assert_eq!(result.unwrap_err(), "test-panic worker panicked");
                break;
            }
            assert!(std::time::Instant::now() < deadline);
            std::thread::yield_now();
        }
    }
}
