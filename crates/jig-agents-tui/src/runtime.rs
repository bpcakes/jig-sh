use std::{
    sync::{
        Arc,
        mpsc::{self, Receiver},
    },
    time::{Duration, Instant},
};

use anyhow::{Context, Result};
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyModifiers};
use jig_tui::{CooperativeWorker, TerminalSession, is_actionable_key, require_terminal};

use crate::{
    HomeUpdate, InspectionSource,
    model::{App, ExitState, Focus},
    render,
};

mod fleet;
mod mouse;

const EVENT_POLL_INTERVAL: Duration = Duration::from_millis(50);
const ACTIVE_REDRAW_INTERVAL: Duration = Duration::from_millis(100);
const IDLE_REFRESH_INTERVAL: Duration = Duration::from_secs(1);

pub(crate) fn run(
    mut app: App,
    source: Option<Box<dyn InspectionSource>>,
    command: &str,
    cancelled: impl Fn() -> bool + Send + Sync + 'static,
) -> Result<Option<usize>> {
    require_terminal(command, "pass a home explicitly for non-interactive use")?;
    let mut terminal = TerminalSession::enter_with_mouse(app.title())?;
    let theme = render::Theme::detect();
    let external_cancellation: Arc<dyn Fn() -> bool + Send + Sync> = Arc::new(cancelled);
    // Kept so a refresh can inspect again with the same source.
    let source: Option<Arc<dyn InspectionSource>> = source.map(Arc::from);
    let mut worker = match &source {
        Some(source) => {
            InspectionWorker::spawn(Arc::clone(source), Arc::clone(&external_cancellation))?
        }
        None => InspectionWorker::idle(),
    };
    let mut dirty = true;
    let mut next_redraw = Instant::now() + ACTIVE_REDRAW_INTERVAL;

    loop {
        if external_cancellation() {
            return finish_run(
                &mut terminal,
                &mut app,
                &mut worker,
                ExitState::Cancelling,
                None,
            );
        }

        prepare_for_input(
            &mut app,
            &mut worker,
            &mut dirty,
            &mut next_redraw,
            Instant::now(),
            |app| {
                terminal
                    .draw(|frame| render::draw_themed(frame, app, theme))
                    .context("failed to draw the home picker")?;
                Ok(())
            },
        )?;

        if external_cancellation() {
            return finish_run(
                &mut terminal,
                &mut app,
                &mut worker,
                ExitState::Cancelling,
                None,
            );
        }

        if event::poll(EVENT_POLL_INTERVAL).context("failed to poll home picker input")? {
            let action = match event::read().context("failed to read home picker input")? {
                Event::Key(key) if is_actionable_key(key) => handle_key(&mut app, key),
                Event::Mouse(mouse) => mouse::handle_mouse(&mut app, mouse, Instant::now()),
                Event::Resize(_, _) => Action::Redraw,
                _ => Action::Ignore,
            };
            match action {
                Action::Ignore => {}
                Action::Redraw => dirty = true,
                Action::Refresh => {
                    // `can_refresh` means the previous worker has already
                    // finished, so replacing it joins nothing.
                    if let Some(source) = &source {
                        app.begin_refresh();
                        worker = InspectionWorker::spawn(
                            Arc::clone(source),
                            Arc::clone(&external_cancellation),
                        )?;
                        dirty = true;
                    }
                }
                Action::Cancel => {
                    return finish_run(
                        &mut terminal,
                        &mut app,
                        &mut worker,
                        ExitState::Cancelling,
                        None,
                    );
                }
                Action::Select => {
                    let selected = app.selected.filter(|index| *index < app.rows.len());
                    if selected.is_some() {
                        return finish_run(
                            &mut terminal,
                            &mut app,
                            &mut worker,
                            ExitState::Launching,
                            selected,
                        );
                    }
                }
            }
        }
    }
}

fn finish_run(
    terminal: &mut TerminalSession,
    app: &mut App,
    worker: &mut InspectionWorker,
    exit_state: ExitState,
    selected: Option<usize>,
) -> Result<Option<usize>> {
    app.begin_exit(exit_state);
    let draw_result = terminal
        .draw(|frame| render::draw(frame, app))
        .context("failed to draw the home picker exit state");
    worker.cancel_and_finish()?;
    draw_result?;
    Ok(selected)
}

fn prepare_for_input(
    app: &mut App,
    worker: &mut InspectionWorker,
    dirty: &mut bool,
    next_redraw: &mut Instant,
    now: Instant,
    mut draw: impl FnMut(&App) -> Result<()>,
) -> Result<()> {
    let finished = worker.try_finish();
    while let Some(update) = worker.try_update() {
        app.apply_update(update);
        *dirty = true;
    }
    if let Some(result) = finished {
        app.finish_inspection(result?);
        *dirty = true;
    }

    if now >= *next_redraw {
        let interval = if app.inspection_finished {
            IDLE_REFRESH_INTERVAL
        } else {
            app.tick = app.tick.wrapping_add(1);
            ACTIVE_REDRAW_INTERVAL
        };
        *next_redraw = now + interval;
        *dirty = true;
    }

    if *dirty {
        draw(app)?;
        *dirty = false;
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Action {
    Ignore,
    Redraw,
    /// Inspect every home again.
    Refresh,
    Cancel,
    Select,
}

pub(crate) fn handle_key(app: &mut App, key: KeyEvent) -> Action {
    if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
        return Action::Cancel;
    }
    if let Some(action) = fleet::handle_key(app, key) {
        return action;
    }
    if app.searching {
        return match key.code {
            KeyCode::Esc => {
                app.searching = false;
                Action::Redraw
            }
            KeyCode::Enter => Action::Select,
            KeyCode::Backspace => {
                app.pop_filter();
                Action::Redraw
            }
            KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                app.clear_filter();
                Action::Redraw
            }
            KeyCode::Char(character)
                if !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                app.push_filter(character);
                Action::Redraw
            }
            KeyCode::Up => {
                app.move_selection(-1);
                Action::Redraw
            }
            KeyCode::Down => {
                app.move_selection(1);
                Action::Redraw
            }
            KeyCode::PageUp => {
                app.move_selection(-10);
                Action::Redraw
            }
            KeyCode::PageDown => {
                app.move_selection(10);
                Action::Redraw
            }
            KeyCode::Home => {
                app.move_to_edge(false);
                Action::Redraw
            }
            KeyCode::End => {
                app.move_to_edge(true);
                Action::Redraw
            }
            _ => Action::Ignore,
        };
    }

    match key.code {
        KeyCode::Esc | KeyCode::Char('q') => Action::Cancel,
        KeyCode::Enter => Action::Select,
        KeyCode::Char('r') if !key.modifiers.contains(KeyModifiers::CONTROL) => {
            if app.can_refresh() {
                Action::Refresh
            } else {
                Action::Ignore
            }
        }
        KeyCode::Tab | KeyCode::BackTab => {
            app.toggle_focus();
            Action::Redraw
        }
        KeyCode::Char('/') => {
            app.focus = Focus::Homes;
            app.searching = true;
            Action::Redraw
        }
        KeyCode::Backspace if !app.filter.is_empty() => {
            app.pop_filter();
            Action::Redraw
        }
        KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
            app.clear_filter();
            Action::Redraw
        }
        KeyCode::Up | KeyCode::Char('k') => {
            match app.focus {
                Focus::Homes => app.move_selection(-1),
                Focus::Details => app.scroll_details(-1),
            }
            Action::Redraw
        }
        KeyCode::Down | KeyCode::Char('j') => {
            match app.focus {
                Focus::Homes => app.move_selection(1),
                Focus::Details => app.scroll_details(1),
            }
            Action::Redraw
        }
        KeyCode::PageUp => {
            match app.focus {
                Focus::Homes => app.move_selection(-10),
                Focus::Details => app.scroll_details(-8),
            }
            Action::Redraw
        }
        KeyCode::PageDown => {
            match app.focus {
                Focus::Homes => app.move_selection(10),
                Focus::Details => app.scroll_details(8),
            }
            Action::Redraw
        }
        KeyCode::Home => {
            match app.focus {
                Focus::Homes => app.move_to_edge(false),
                Focus::Details => app.move_details_to_edge(false),
            }
            Action::Redraw
        }
        KeyCode::End => {
            match app.focus {
                Focus::Homes => app.move_to_edge(true),
                Focus::Details => app.move_details_to_edge(true),
            }
            Action::Redraw
        }
        _ => Action::Ignore,
    }
}

struct InspectionWorker {
    updates: Receiver<HomeUpdate>,
    worker: Option<CooperativeWorker<Result<(), String>>>,
    error_blocks_handoff: bool,
}

impl InspectionWorker {
    fn idle() -> Self {
        let (_, updates) = mpsc::channel();
        Self {
            updates,
            worker: None,
            error_blocks_handoff: false,
        }
    }

    fn spawn(
        source: Arc<dyn InspectionSource>,
        external_cancellation: Arc<dyn Fn() -> bool + Send + Sync>,
    ) -> Result<Self> {
        let (sender, updates) = mpsc::channel();
        let error_blocks_handoff = source.error_blocks_handoff();
        let worker = CooperativeWorker::spawn("jig-agent-inspection", move |cancelled| {
            let is_cancelled = || cancelled.is_cancelled() || external_cancellation();
            let mut emit = |update| {
                sender
                    .send(update)
                    .map_err(|_| "Home picker stopped accepting inspection updates".to_owned())
            };
            source.inspect(&mut emit, &is_cancelled)
        })?;
        Ok(Self {
            updates,
            worker: Some(worker),
            error_blocks_handoff,
        })
    }

    fn try_update(&self) -> Option<HomeUpdate> {
        self.updates.try_recv().ok()
    }

    fn try_finish(&mut self) -> Option<Result<Option<String>>> {
        let result = self.worker.as_mut()?.try_finish()?;
        self.worker = None;
        Some(self.completion(result))
    }

    fn cancel_and_finish(&mut self) -> Result<()> {
        if let Some(result) = self.worker.take().and_then(|mut w| w.cancel_and_finish()) {
            self.completion(result)?;
        }
        Ok(())
    }

    fn completion(&self, joined: Result<Result<(), String>, String>) -> Result<Option<String>> {
        let inspection = joined.map_err(anyhow::Error::msg)?;
        match inspection {
            Err(error) if self.error_blocks_handoff => Err(anyhow::Error::msg(error)),
            other => Ok(other.err()),
        }
    }
}

#[cfg(test)]
mod tests;
