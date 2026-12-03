//! Root view: navigation, the [`Game`], persistence and per-cell effect bookkeeping.

use std::time::Duration;

use gpui::{
    Context, FocusHandle, KeyDownEvent, MouseButton, Pixels, Subscription, Task, Window, div,
    prelude::*, px,
};
use sudoku_core::{Difficulty, Game, GameStatus, MoveOutcome, Step, Tactic, generate, next_step};

use crate::assets::FONT_FAMILY;
use crate::i18n::{Lang, Strings};
use crate::platform::{self, Haptic};
use crate::touch::{self, Target};
use crate::store::SaveData;
use crate::theme::{THEMES, Theme};

/// One-shot visual effect on a cell's content.
#[derive(Clone, Copy, Default, PartialEq)]
pub enum ContentFx {
    #[default]
    None,
    Pop,
    Wrong,
    Hint,
    Undo,
    Intro { delay_ms: u64 },
}

/// One-shot flash/ripple behind a cell.
#[derive(Clone, Copy, Default, PartialEq)]
pub enum FlashFx {
    #[default]
    None,
    Wave { delay_ms: u64 },
    Hint,
    Wrong,
}

#[derive(Clone, Copy, Default)]
pub struct Fx<T> {
    pub kind: T,
    pub generation: u64,
}

/// A digit that just disappeared from a cell and fades out.
#[derive(Clone, Copy, Default)]
pub struct Ghost {
    pub digit: u8,
    pub value: bool,
    pub generation: u64,
}

#[derive(Clone, Copy, Default)]
pub struct NoteFx {
    pub digit: u8,
    pub generation: u64,
}

pub struct FloatingPoints {
    pub idx: usize,
    pub points: u32,
    pub generation: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Home,
    Game,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Play,
    Records,
    Settings,
}

/// A tactic being walked through: the idea → where it is → what it gives.
pub struct TacticSession {
    pub step: Step,
    pub stage: usize,
    pub generation: u64,
    /// Every cell the explanation talks about (the rest is dimmed).
    pub area: Vec<usize>,
}

pub const TACTIC_STAGES: usize = 3;

pub struct SudokuApp {
    focus: FocusHandle,
    pub save: SaveData,

    // navigation
    pub screen: Screen,
    pub tab: Tab,
    pub tab_generation: u64,
    pub sheet_open: bool,
    pub sheet_generation: u64,
    pub records_filter: Difficulty,
    pub records_generation: u64,
    pub reset_armed: bool,

    // game
    pub game: Game,
    /// A game that can be continued from the home screen.
    pub has_game: bool,
    pub selected: Option<usize>,
    pub notes_mode: bool,
    pub paused: bool,
    pub tactic: Option<TacticSession>,
    pub new_record: bool,

    // effects
    pub generation: u64,
    pub board_generation: u64,
    pub content_fx: [Fx<ContentFx>; 81],
    pub flash_fx: [Fx<FlashFx>; 81],
    pub ghosts: [Ghost; 81],
    pub note_fx: [NoteFx; 81],
    pub hl_track: [crate::board::HlTrack; 81],
    pub floating: Option<FloatingPoints>,
    /// Streak celebration in the middle of the screen: `(streak, generation)`.
    pub streak_burst: Option<(u32, u64)>,
    pub score_from: u32,
    pub score_generation: u64,
    pub mistake_generation: u64,
    pub combo_generation: u64,
    pub pad_generation: [u64; 10],
    pub action_generation: [u64; 4],
    pub end_generation: u64,
    pub pause_generation: u64,

    ticks_since_save: u32,
    /// Seconds of play since the last touch, click or key press.
    idle_secs: u32,
    _timer: Task<()>,
    _activation: Subscription,
}

impl SudokuApp {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let timer = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                if this.update(cx, |this, cx| this.tick(cx)).is_err() {
                    break;
                }
            }
        });
        // Auto-pause when the app goes to the background (switching apps on iOS, etc.).
        let activation = cx.observe_window_activation(window, |this, window, cx| {
            if !window.is_window_active() && this.screen == Screen::Game && this.playing() && !this.paused {
                this.paused = true;
                this.pause_generation = this.next_gen();
                this.persist();
                cx.notify();
            }
        });

        touch::install(cx);

        let mut save = SaveData::load();
        save.settings.theme = save.settings.theme.min(THEMES.len() - 1);
        let current = save.current.take().filter(|g| g.status != GameStatus::Won);
        let has_game = current.is_some();
        let game = current.unwrap_or_else(|| Game::new(generate(Difficulty::Medium, seed())));

        let app = SudokuApp {
            focus: cx.focus_handle(),
            save,
            screen: Screen::Home,
            tab: Tab::Play,
            tab_generation: 1,
            sheet_open: false,
            sheet_generation: 0,
            records_filter: game.difficulty(),
            records_generation: 1,
            reset_armed: false,
            game,
            has_game,
            selected: None,
            notes_mode: false,
            paused: false,
            tactic: None,
            new_record: false,
            generation: 10,
            board_generation: 1,
            content_fx: [Fx::default(); 81],
            flash_fx: [Fx::default(); 81],
            ghosts: [Ghost::default(); 81],
            note_fx: [NoteFx::default(); 81],
            hl_track: [Default::default(); 81],
            floating: None,
            streak_burst: None,
            score_from: 0,
            score_generation: 0,
            mistake_generation: 0,
            combo_generation: 0,
            pad_generation: [0; 10],
            action_generation: [0; 4],
            end_generation: 0,
            pause_generation: 0,
            ticks_since_save: 0,
            idle_secs: 0,
            _timer: timer,
            _activation: activation,
        };
        platform::set_chrome_color(app.theme().bg_hex());
        app
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }

    pub fn theme(&self) -> &'static Theme {
        &THEMES[self.save.settings.theme]
    }

    pub fn lang(&self) -> Lang {
        self.save.settings.lang
    }

    pub fn t(&self) -> &'static Strings {
        self.lang().t()
    }

    pub fn next_gen(&mut self) -> u64 {
        self.generation += 1;
        self.generation
    }

    pub fn playing(&self) -> bool {
        self.game.status == GameStatus::Playing
    }

    fn input_blocked(&self) -> bool {
        self.screen != Screen::Game || self.paused || self.tactic.is_some() || !self.playing()
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        if self.screen == Screen::Game && !self.paused && self.playing() {
            self.game.tick(1);
            self.idle_secs = self.idle_secs.saturating_add(1);
            self.ticks_since_save += 1;
            if self.ticks_since_save >= 5 {
                self.persist();
            }
            platform::keep_awake(self.wants_awake());
            // The clock is the only thing a second changes on screen.
            if self.save.settings.show_timer {
                cx.notify();
            }
        }
    }

    /// Whether to hold the screen on: while a game is being played, until the
    /// player has left it alone for a while. Then the device's own auto-lock
    /// takes over (and locking pauses the game), so a phone forgotten on the
    /// table doesn't stay lit until the battery dies.
    fn wants_awake(&self) -> bool {
        self.screen == Screen::Game
            && self.playing()
            && !self.paused
            && self.save.settings.keep_awake
            && self.idle_secs < KEEP_AWAKE_IDLE_SECS
    }

    /// Whether a one-shot effect created at `generation` should still play.
    /// Effects older than the board on screen already played: without this,
    /// leaving the game and coming back would replay them all, since GPUI
    /// restarts the animation of any element that is mounted again.
    pub fn live(&self, generation: u64) -> bool {
        generation > self.board_generation
    }

    /// Writes settings, stats and the unfinished game to local storage. A lost
    /// game counts as unfinished: it can still take its second chance.
    pub fn persist(&mut self) {
        self.ticks_since_save = 0;
        self.save.current = (self.has_game && self.game.status != GameStatus::Won).then(|| self.game.clone());
        self.save.store();
        self.save.current = None;
    }

    // ---------------------------------------------------------- navigation

    pub fn set_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        if self.tab != tab {
            self.tab = tab;
            self.tab_generation = self.next_gen();
            self.reset_armed = false;
        }
        cx.notify();
    }

    pub fn go_home(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.screen = Screen::Home;
        self.tactic = None;
        self.sheet_open = false;
        if self.game.status == GameStatus::Won {
            self.records_filter = self.game.difficulty();
        }
        self.set_tab(tab, cx);
        self.tab_generation = self.next_gen();
        self.persist();
        cx.notify();
    }

    pub fn open_sheet(&mut self, cx: &mut Context<Self>) {
        self.sheet_open = true;
        self.sheet_generation = self.next_gen();
        cx.notify();
    }

    pub fn close_sheet(&mut self, cx: &mut Context<Self>) {
        self.sheet_open = false;
        cx.notify();
    }

    pub fn continue_game(&mut self, cx: &mut Context<Self>) {
        self.screen = Screen::Game;
        self.paused = false;
        self.board_generation = self.next_gen();
        self.intro_wave();
        cx.notify();
    }

    pub fn set_records_filter(&mut self, d: Difficulty, cx: &mut Context<Self>) {
        self.records_filter = d;
        self.records_generation = self.next_gen();
        cx.notify();
    }

    // ------------------------------------------------------------ settings

    pub fn set_lang(&mut self, lang: Lang, cx: &mut Context<Self>) {
        self.save.settings.lang = lang;
        self.persist();
        cx.notify();
    }

    pub fn set_theme(&mut self, ix: usize, cx: &mut Context<Self>) {
        self.save.settings.theme = ix % THEMES.len();
        platform::set_chrome_color(self.theme().bg_hex());
        self.persist();
        cx.notify();
    }

    pub fn cycle_theme(&mut self, cx: &mut Context<Self>) {
        self.set_theme(self.save.settings.theme + 1, cx);
    }

    fn max_mistakes(&self) -> u8 {
        if self.save.settings.mistake_limit { Game::MISTAKE_LIMIT } else { Game::NO_MISTAKE_LIMIT }
    }

    pub fn toggle_mistake_limit(&mut self, cx: &mut Context<Self>) {
        self.save.settings.mistake_limit ^= true;
        if self.playing() {
            self.game.max_mistakes = self.max_mistakes().max(self.game.mistakes.saturating_add(1));
        }
        self.persist();
        cx.notify();
    }

    pub fn toggle_show_timer(&mut self, cx: &mut Context<Self>) {
        self.save.settings.show_timer ^= true;
        self.persist();
        cx.notify();
    }

    pub fn toggle_highlight_same(&mut self, cx: &mut Context<Self>) {
        self.save.settings.highlight_same ^= true;
        self.persist();
        cx.notify();
    }

    pub fn toggle_haptics(&mut self, cx: &mut Context<Self>) {
        self.save.settings.haptics ^= true;
        if self.save.settings.haptics {
            platform::haptic(Haptic::Light);
        }
        self.persist();
        cx.notify();
    }

    pub fn toggle_keep_awake(&mut self, cx: &mut Context<Self>) {
        self.save.settings.keep_awake ^= true;
        self.persist();
        cx.notify();
    }

    pub fn reset_stats(&mut self, cx: &mut Context<Self>) {
        if self.reset_armed {
            self.save.stats = Default::default();
            // The game on the table still counts as played, or finishing it
            // would be one win out of zero games.
            if self.has_game {
                self.save.stats.record_start(self.game.difficulty());
            }
            self.reset_armed = false;
            self.records_generation = self.next_gen();
            self.persist();
        } else {
            self.reset_armed = true;
        }
        cx.notify();
    }

    // ------------------------------------------------------------- actions

    pub fn new_game(&mut self, difficulty: Difficulty, cx: &mut Context<Self>) {
        if self.has_game && self.playing() && self.game.progress() > 0.0 {
            self.save.stats.record_loss(); // abandoning breaks the streak
        }
        self.save.stats.record_start(difficulty);
        self.game = Game::new(generate(difficulty, seed()));
        self.game.max_mistakes = self.max_mistakes();
        self.has_game = true;
        self.screen = Screen::Game;
        self.sheet_open = false;
        self.selected = None;
        self.notes_mode = false;
        self.paused = false;
        self.tactic = None;
        self.new_record = false;
        self.floating = None;
        self.streak_burst = None;
        self.score_from = 0;
        self.ghosts = [Ghost::default(); 81];
        self.flash_fx = [Fx::default(); 81];
        self.note_fx = [NoteFx::default(); 81];
        self.board_generation = self.next_gen();
        self.intro_wave();
        self.persist();
        cx.notify();
    }

    fn intro_wave(&mut self) {
        let generation = self.next_gen();
        for i in 0..81 {
            let (r, c) = ((i / 9) as u64, (i % 9) as u64);
            self.content_fx[i] = Fx { kind: ContentFx::Intro { delay_ms: (r + c) * 22 }, generation };
        }
    }

    pub fn toggle_pause(&mut self, cx: &mut Context<Self>) {
        if !self.playing() || self.screen != Screen::Game {
            return;
        }
        self.paused = !self.paused;
        self.pause_generation = self.next_gen();
        self.persist();
        cx.notify();
    }

    pub fn select(&mut self, i: usize, cx: &mut Context<Self>) {
        if self.input_blocked() {
            return;
        }
        self.selected = Some(i);
        cx.notify();
    }

    fn move_selection(&mut self, dr: i32, dc: i32, cx: &mut Context<Self>) {
        let Some(i) = self.selected else {
            self.select(40, cx);
            return;
        };
        let (r, c) = ((i as i32 / 9 + dr).rem_euclid(9), (i as i32 % 9 + dc).rem_euclid(9));
        self.select((r * 9 + c) as usize, cx);
    }

    /// A finger landed on a game control (see [`touch`]).
    pub fn touch_press(&mut self, target: Target, cx: &mut Context<Self>) {
        self.idle_secs = 0;
        match target {
            Target::Cell(i) => self.select(i, cx),
            Target::Digit(d) if self.game.digit_count(d) < 9 => self.press_digit(d, cx),
            Target::Digit(_) => {}
            Target::Action(0) => self.undo(cx),
            Target::Action(1) => self.erase(cx),
            Target::Action(2) => self.toggle_notes(cx),
            Target::Action(_) => self.tactic(cx),
        }
    }

    fn haptic(&self, kind: Haptic) {
        if self.save.settings.haptics {
            platform::haptic(kind);
        }
    }

    pub fn press_digit(&mut self, d: u8, cx: &mut Context<Self>) {
        if self.input_blocked() {
            return;
        }
        self.pad_generation[d as usize] = self.next_gen();
        if let Some(i) = self.selected {
            let out = self.game.input(i, d, self.notes_mode);
            self.apply(out);
        }
        cx.notify();
    }

    pub fn undo(&mut self, cx: &mut Context<Self>) {
        if self.input_blocked() {
            return;
        }
        self.action_generation[0] = self.next_gen();
        let out = self.game.undo();
        self.apply(out);
        cx.notify();
    }

    pub fn erase(&mut self, cx: &mut Context<Self>) {
        if self.input_blocked() {
            return;
        }
        self.action_generation[1] = self.next_gen();
        if let Some(i) = self.selected {
            self.erase_cell(i);
        }
        cx.notify();
    }

    fn erase_cell(&mut self, i: usize) {
        let before = self.game.cell(i);
        if let MoveOutcome::Erased { idx } = self.game.erase(i) {
            let generation = self.next_gen();
            if before.value != 0 {
                self.ghosts[idx] = Ghost { digit: before.value, value: true, generation };
            }
            self.content_fx[idx] = Fx { kind: ContentFx::None, generation };
            self.persist();
        }
    }

    pub fn toggle_notes(&mut self, cx: &mut Context<Self>) {
        if self.input_blocked() {
            return;
        }
        self.notes_mode = !self.notes_mode;
        self.action_generation[2] = self.next_gen();
        cx.notify();
    }

    // ------------------------------------------------------------ tactics

    /// Finds the next logical step and starts explaining it.
    pub fn tactic(&mut self, cx: &mut Context<Self>) {
        if self.input_blocked() {
            return;
        }
        self.action_generation[3] = self.next_gen();
        let Some(step) = next_step(&self.game, self.selected) else { return };
        self.game.count_tactic();
        if let Some(i) = step.focus() {
            self.selected = Some(i);
        }
        let generation = self.next_gen();
        let area = step.area();
        self.tactic = Some(TacticSession { step, stage: 0, generation, area });
        self.persist();
        cx.notify();
    }

    pub fn tactic_stage(&mut self, delta: i32, cx: &mut Context<Self>) {
        let generation = self.next_gen();
        if let Some(session) = self.tactic.as_mut() {
            let next = session.stage as i32 + delta;
            if next >= TACTIC_STAGES as i32 {
                self.tactic_apply(cx);
                return;
            }
            session.stage = next.max(0) as usize;
            session.generation = generation;
        }
        cx.notify();
    }

    pub fn tactic_apply(&mut self, cx: &mut Context<Self>) {
        let Some(TacticSession { step, .. }) = self.tactic.take() else { return };
        if let Tactic::Mistake { cell, .. } = step.tactic {
            self.erase_cell(cell);
            self.selected = Some(cell);
            cx.notify();
            return;
        }
        if let Some((i, _)) = step.place {
            let out = self.game.reveal(i);
            self.apply(out);
            let generation = self.next_gen();
            self.content_fx[i] = Fx { kind: ContentFx::Hint, generation };
            self.flash_fx[i] = Fx { kind: FlashFx::Hint, generation };
            self.selected = Some(i);
        }
        if !step.notes.is_empty() && self.game.set_notes(&step.notes) {
            let generation = self.next_gen();
            for &(c, d) in &step.eliminate {
                // The removed candidate fades out where it was.
                self.ghosts[c] = Ghost { digit: d, value: false, generation };
                self.flash_fx[c] = Fx { kind: FlashFx::Hint, generation };
            }
            self.persist();
        }
        cx.notify();
    }

    pub fn tactic_close(&mut self, cx: &mut Context<Self>) {
        self.tactic = None;
        cx.notify();
    }

    pub fn second_chance(&mut self, cx: &mut Context<Self>) {
        self.game.second_chance();
        self.mistake_generation = self.next_gen();
        self.persist();
        cx.notify();
    }

    fn debug_fill(&mut self, cx: &mut Context<Self>) {
        let open: Vec<usize> = (0..81).filter(|&i| !self.game.is_locked(i)).collect();
        for &i in open.iter().skip(1) {
            let d = self.game.solution(i);
            self.game.place(i, d);
        }
        self.selected = open.first().copied();
        cx.notify();
    }

    /// Translates a core [`MoveOutcome`] into animations, stats and a save.
    fn apply(&mut self, out: MoveOutcome) {
        let generation = self.next_gen();
        match out {
            MoveOutcome::Ignored => return,
            MoveOutcome::Placed { idx, digit, correct, completed, digit_done, cleared_notes, points, status } => {
                self.haptic(match status {
                    GameStatus::Won => Haptic::Success,
                    GameStatus::Lost => Haptic::Error,
                    GameStatus::Playing if !correct => Haptic::Error,
                    GameStatus::Playing if !completed.is_empty() => Haptic::Medium,
                    GameStatus::Playing => Haptic::Light,
                });
                if correct {
                    self.content_fx[idx] = Fx { kind: ContentFx::Pop, generation };
                } else {
                    self.content_fx[idx] = Fx { kind: ContentFx::Wrong, generation };
                    self.flash_fx[idx] = Fx { kind: FlashFx::Wrong, generation };
                    self.mistake_generation = generation;
                }
                for c in cleared_notes {
                    self.ghosts[c] = Ghost { digit, value: false, generation };
                }
                for unit in completed {
                    let cells = unit.cells();
                    let origin = cells.iter().position(|&c| c as usize == idx).unwrap_or(0) as i64;
                    for (k, &c) in cells.iter().enumerate() {
                        let delay_ms = (k as i64 - origin).unsigned_abs() * 55;
                        self.flash_fx[c as usize] = Fx { kind: FlashFx::Wave { delay_ms }, generation };
                    }
                }
                if points > 0 {
                    self.score_from = self.game.score - points;
                    self.score_generation = generation;
                    self.floating = Some(FloatingPoints { idx, points, generation });
                    if self.game.streak % 4 == 0 {
                        self.combo_generation = generation;
                    }
                    let s = self.game.streak;
                    if status == GameStatus::Playing && (s == 3 || s == 5 || (s >= 8 && s % 4 == 0)) {
                        self.streak_burst = Some((s, generation));
                    }
                }
                if digit_done {
                    self.pad_generation[digit as usize] = generation;
                }
                match status {
                    GameStatus::Won => {
                        self.end_generation = generation;
                        let (r0, c0) = ((idx / 9) as i64, (idx % 9) as i64);
                        for i in 0..81 {
                            let (r, c) = ((i / 9) as i64, (i % 9) as i64);
                            let d = (r - r0).abs().max((c - c0).abs()) as u64;
                            self.flash_fx[i] = Fx { kind: FlashFx::Wave { delay_ms: 250 + d * 70 }, generation };
                        }
                        self.selected = None;
                        let info = self.save.stats.record_win(&self.game);
                        self.new_record = info.best_score || info.best_time;
                        self.has_game = false;
                    }
                    GameStatus::Lost => {
                        self.end_generation = generation;
                        self.save.stats.record_loss();
                    }
                    GameStatus::Playing => {}
                }
            }
            MoveOutcome::NoteToggled { idx, digit, on } => {
                self.haptic(Haptic::Light);
                if on {
                    self.note_fx[idx] = NoteFx { digit, generation };
                } else {
                    self.ghosts[idx] = Ghost { digit, value: false, generation };
                }
            }
            MoveOutcome::Erased { idx } => {
                self.content_fx[idx] = Fx { kind: ContentFx::None, generation };
            }
            MoveOutcome::Undone { idx } => {
                self.content_fx[idx] = Fx { kind: ContentFx::Undo, generation };
                self.selected = Some(idx);
            }
        }
        self.persist();
    }

    fn on_key(&mut self, ev: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        self.idle_secs = 0;
        let ks = &ev.keystroke;
        let secondary = ks.modifiers.secondary(cx);
        let key = ks.key.as_str();
        // Shortcuts are bare keys; the only one with a modifier is undo. Anything
        // else (Cmd+W, Ctrl+T...) belongs to the system or the browser.
        let modified = secondary || ks.modifiers.control || ks.modifiers.alt || ks.modifiers.platform;
        if modified && !(secondary && key == "z") {
            return;
        }

        if self.screen == Screen::Home {
            match key {
                "escape" if self.sheet_open => self.close_sheet(cx),
                "enter" | "space" if !self.sheet_open => self.open_sheet(cx),
                _ => return,
            }
            cx.stop_propagation();
            return;
        }

        // Win / game-over dialog: Enter takes its main button, Esc leaves.
        if !self.playing() {
            let difficulty = self.game.difficulty();
            let won = self.game.status == GameStatus::Won;
            match key {
                "enter" if self.game.can_second_chance() => self.second_chance(cx),
                "enter" => self.new_game(difficulty, cx),
                "escape" => self.go_home(if won { Tab::Records } else { Tab::Play }, cx),
                _ => return,
            }
            cx.stop_propagation();
            return;
        }

        if self.tactic.is_some() {
            match key {
                "enter" | "right" | "space" => self.tactic_stage(1, cx),
                "left" => self.tactic_stage(-1, cx),
                "escape" => self.tactic_close(cx),
                _ => return,
            }
            cx.stop_propagation();
            return;
        }

        match key {
            "z" if secondary => self.undo(cx),
            k if k.len() == 1 && (b'1'..=b'9').contains(&k.as_bytes()[0]) && !secondary => {
                self.press_digit(k.as_bytes()[0] - b'0', cx)
            }
            "up" | "w" => self.move_selection(-1, 0, cx),
            "down" | "s" => self.move_selection(1, 0, cx),
            "left" | "a" => self.move_selection(0, -1, cx),
            "right" | "d" => self.move_selection(0, 1, cx),
            "backspace" | "delete" | "0" | "x" => self.erase(cx),
            "n" | "space" => self.toggle_notes(cx),
            "t" | "h" => self.tactic(cx),
            "p" => self.toggle_pause(cx),
            "f9" if cfg!(debug_assertions) => self.debug_fill(cx),
            // Debug builds only: see the game as with the system's "reduce motion".
            "f7" if cfg!(debug_assertions) => {
                let reduce = !cx.reduce_motion();
                cx.set_reduce_motion(reduce);
            }
            // Debug builds only: play the correct digit in the next open cell.
            "f8" if cfg!(debug_assertions) => {
                if let Some(i) = (0..81).find(|&i| !self.game.is_locked(i)) {
                    self.selected = Some(i);
                    let d = self.game.solution(i);
                    let notes = std::mem::replace(&mut self.notes_mode, false);
                    self.press_digit(d, cx);
                    self.notes_mode = notes;
                }
            }
            "escape" => self.toggle_pause(cx),
            _ => return,
        }
        cx.stop_propagation();
    }
}

/// Layout metrics derived from the viewport so the game fits any window:
/// phones (notch / Dynamic Island / home indicator, both orientations),
/// tablets, and desktop windows of any shape.
#[derive(Clone, Copy)]
pub struct Metrics {
    pub board: Pixels,
    pub gap: Pixels,
    pub cell: Pixels,
    pub top_inset: Pixels,
    pub bottom_inset: Pixels,
    pub left_inset: Pixels,
    pub right_inset: Pixels,
    /// Board beside the controls (wide, short screens) instead of above them.
    pub landscape: bool,
    /// Space between the board and the controls column in landscape.
    pub col_gap: Pixels,
    /// Width of the header / stats / controls column.
    pub panel_w: Pixels,
    /// Number pad: 9 keys in a row (portrait) or a 3×3 grid (landscape).
    pub pad_cols: usize,
    pub key_w: Pixels,
    pub key_h: Pixels,
    pub pad_font: f32,
    pub pad_h: Pixels,
    pub actions_h: Pixels,
    /// The raw bottom safe-area inset (home indicator), without padding.
    pub safe_bottom: Pixels,
    /// The display's corner radius, 0 when unknown (see index.html).
    pub screen_radius: Pixels,
    /// Portrait: where the controls (actions + pad) start, i.e. the top of
    /// the tactic sheet that replaces them, docked to the bottom edge.
    pub sheet_top: Pixels,
    pub viewport: gpui::Size<Pixels>,
}

/// Gap between a sheet docked at the bottom and the screen edges.
pub const SHEET_INSET: f32 = 8.0;

/// How long the screen is kept on without any input.
const KEEP_AWAKE_IDLE_SECS: u32 = 300;

const HEADER_H: f32 = 48.0;
const STATS_H: f32 = 64.0;

impl Metrics {
    pub fn compute(window: &Window) -> Metrics {
        let viewport = window.viewport_size();
        let (vw, vh) = (f32::from(viewport.width), f32::from(viewport.height));
        let safe = platform::safe_area();
        let top = if cfg!(target_os = "macos") { 30.0 } else { (safe.top + 4.0).max(10.0) };
        let bottom = (safe.bottom + 4.0).max(12.0);
        let (left, right) = (safe.left, safe.right);
        let avail_w = vw - left - right - 16.0;
        let avail_h = vh - top - bottom;

        // Portrait: header, stats, board, actions and a 9-key row stacked up.
        // Number pad keys: at least ~44pt wide (full 1/9 column) and ~58pt tall,
        // the comfortable touch-target size on phones.
        let pad = |board: f32| {
            let key_w = board / 9.0;
            ((key_w * 0.92).clamp(30.0, 54.0), (key_w * 1.45).clamp(58.0, 80.0))
        };
        let portrait_actions_h = 76.0;
        let fixed = HEADER_H + STATS_H + portrait_actions_h + 4.0 * 8.0;
        let (_, pad_h_guess) = pad(avail_w.min(640.0));
        let portrait_fit = avail_w.min(avail_h - fixed - pad_h_guess);

        // Landscape: the board takes the full height, the rest goes beside it.
        let col_gap = (vw * 0.03).clamp(16.0, 40.0);
        // Narrower than this and the four stats columns run into each other.
        let min_panel = 300.0;
        let landscape_fit = avail_h.min(avail_w - col_gap - min_panel).min(720.0);
        let landscape = vw > vh && landscape_fit >= 200.0 && landscape_fit > portrait_fit * 1.12;

        if landscape {
            let board = landscape_fit;
            let panel_w = (avail_w - col_gap - board).min(400.0);
            let actions_h = 64.0;
            let key_w = panel_w / 3.0;
            let key_h = ((board - HEADER_H - STATS_H - actions_h - 3.0 * 8.0) / 3.0).clamp(40.0, 84.0);
            let pad_h = key_h * 3.0;
            let gap = ((board - HEADER_H - STATS_H - actions_h - pad_h) / 3.0).clamp(8.0, 40.0);
            return Metrics {
                board: px(board),
                gap: px(gap),
                cell: px((board - 14.0) / 9.0),
                top_inset: px(top),
                bottom_inset: px(bottom),
                left_inset: px(left),
                right_inset: px(right),
                landscape: true,
                col_gap: px(col_gap),
                panel_w: px(panel_w),
                pad_cols: 3,
                key_w: px(key_w),
                key_h: px(key_h),
                pad_font: (key_h * 0.6).min(key_w * 0.45).clamp(22.0, 46.0),
                pad_h: px(pad_h),
                actions_h: px(actions_h),
                safe_bottom: px(safe.bottom),
                screen_radius: px(safe.corner_radius),
                sheet_top: px(0.0),
                viewport,
            };
        }

        let board = portrait_fit.clamp(240.0, 640.0);
        let (pad_font, pad_h) = pad(board);
        let used = HEADER_H + STATS_H + portrait_actions_h + pad_h + board;
        let gap = ((avail_h - used) / 5.0).clamp(8.0, 34.0);
        // The game column is centered vertically: header, stats, board and
        // controls separated by three gaps.
        let above_controls = HEADER_H + STATS_H + board + 3.0 * gap;
        let column = above_controls + portrait_actions_h + gap + pad_h;
        let sheet_top = top + (avail_h - column).max(0.0) / 2.0 + above_controls;
        Metrics {
            board: px(board),
            gap: px(gap),
            cell: px((board - 14.0) / 9.0),
            top_inset: px(top),
            bottom_inset: px(bottom),
            left_inset: px(left),
            right_inset: px(right),
            landscape: false,
            col_gap: px(col_gap),
            panel_w: px(board),
            pad_cols: 9,
            key_w: px(board / 9.0),
            key_h: px(pad_h),
            pad_font,
            pad_h: px(pad_h),
            actions_h: px(portrait_actions_h),
            safe_bottom: px(safe.bottom),
            screen_radius: px(safe.corner_radius),
            sheet_top: px(sheet_top),
            viewport,
        }
    }
}

impl Render for SudokuApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *self.theme();
        let m = Metrics::compute(window);
        if self.screen == Screen::Game {
            self.track_highlights();
        }
        let in_play = self.screen == Screen::Game && self.playing();
        touch::begin_frame(in_play);
        platform::keep_awake(self.wants_awake());

        let root = div()
            .id("root")
            .track_focus(&self.focus)
            .key_context("Sudoku")
            .on_key_down(cx.listener(Self::on_key))
            // Any click or tap counts as activity, wherever it lands.
            .capture_any_mouse_down(cx.listener(|this, _, _, _| this.idle_secs = 0))
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| this.focus.focus(window, cx)))
            .size_full()
            .relative()
            .overflow_hidden()
            .bg(theme.bg)
            .font_family(FONT_FAMILY)
            .text_color(theme.text);

        match self.screen {
            Screen::Home => root.child(self.render_home(&m, cx)),
            Screen::Game if m.landscape => root
                .flex()
                .items_center()
                .justify_center()
                .pt(m.top_inset)
                .pb(m.bottom_inset)
                .pl(m.left_inset)
                .pr(m.right_inset)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(m.col_gap)
                        .child(self.render_board(&m, cx))
                        .child(
                            div()
                                .w(m.panel_w)
                                .h(m.board)
                                .flex_none()
                                .flex()
                                .flex_col()
                                .justify_center()
                                .gap(m.gap)
                                .child(self.render_header(&m, cx))
                                .child(self.render_stats(&m, cx))
                                .child(self.render_controls(&m, cx)),
                        ),
                )
                .children(self.render_overlays(&m, cx)),
            Screen::Game => root
                .flex()
                .flex_col()
                .items_center()
                .pl(m.left_inset)
                .pr(m.right_inset)
                .child(
                    div()
                        .w(m.board)
                        .h_full()
                        .pt(m.top_inset)
                        .pb(m.bottom_inset)
                        .flex()
                        .flex_col()
                        .justify_center()
                        .gap(m.gap)
                        .child(self.render_header(&m, cx))
                        .child(self.render_stats(&m, cx))
                        .child(self.render_board(&m, cx))
                        .child(self.render_controls(&m, cx)),
                )
                // Portrait: the tactic card is a sheet docked to the bottom edge,
                // over the controls it replaces.
                .when(self.tactic.is_some(), |root| {
                    root.child(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .top(m.sheet_top)
                            .bottom(px(SHEET_INSET))
                            .flex()
                            .justify_center()
                            .child(div().w(m.board).h_full().child(self.render_tactic_panel(&m, cx))),
                    )
                })
                .children(self.render_overlays(&m, cx)),
        }
    }
}

/// Fresh seed per game from the clock (works natively and in the browser).
fn seed() -> u64 {
    let nanos = web_time::SystemTime::now()
        .duration_since(web_time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x5eed);
    nanos ^ (nanos >> 29) ^ 0x9E37_79B9_7F4A_7C15
}
