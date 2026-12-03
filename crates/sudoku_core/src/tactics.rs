//! The tactics engine: finds the next step a human solver would take and
//! describes it well enough to *teach* it.
//!
//! Techniques are tried in a fixed order, from the easiest and most common to
//! the rarest (roughly the ranking used by HoDoKu and SudokuWiki):
//!
//! 1. Full house, hidden single, naked single
//! 2. Pointing, claiming (locked candidates)
//! 3. Naked / hidden pairs and triples
//! 4. X-Wing, Y-Wing, Skyscraper, 2-String Kite
//! 5. Naked / hidden quads, XYZ-Wing, Swordfish, unique rectangle,
//!    simple coloring, Jellyfish
//! 6. Contradiction ("descarte"): assume a candidate, follow the forced
//!    singles until something breaks, and discard it.
//!
//! Before any of that, the engine checks the player's work: a wrong digit, or
//! notes that rule out the real answer, must be fixed first.
//!
//! The engine works on *candidates*: what the placed digits allow, narrowed by
//! the player's notes (so eliminations applied earlier, which are written back
//! as notes, are remembered).

use crate::game::{Game, Unit};
use crate::grid::{ALL_DIGITS, Digit, Grid, Idx, Notes, PEERS, UNITS, box_of, col_of, row_of};

/// How a candidate is drawn while a step is explained.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role {
    /// Part of the pattern.
    Key,
    /// Part of the pattern, second colour (coloring, wing tips, forced chain).
    Alt,
    /// Removed by the step.
    Elim,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Mark {
    pub cell: Idx,
    pub digit: Digit,
    pub role: Role,
}

/// Why an assumption failed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dead {
    /// This cell is left without candidates.
    Cell(Idx),
    /// This digit has no place left in this unit.
    Digit(Unit, Digit),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Tactic {
    /// The player entered a wrong digit (it's erased when applied).
    Mistake { cell: Idx, wrong: Digit },
    /// The player's notes in `cell` rule out the real answer.
    BadNotes { cell: Idx, fixed: Notes },
    /// `unit` has a single empty cell.
    FullHouse { unit: Unit },
    /// In `unit`, the digit fits in a single cell.
    HiddenSingle { unit: Unit, via_notes: bool },
    /// The cell has a single candidate; `seen` are the digits its peers hold.
    NakedSingle { seen: Notes, via_notes: bool },
    /// Inside `boxu`, `digit` is confined to `line`.
    Pointing { digit: Digit, boxu: Unit, line: Unit },
    /// Inside `line`, `digit` is confined to `boxu`.
    Claiming { digit: Digit, line: Unit, boxu: Unit },
    /// `size` cells of `unit` hold only `digits`.
    NakedSubset { unit: Unit, digits: Notes, size: u8 },
    /// `digits` fit only in `size` cells of `unit`.
    HiddenSubset { unit: Unit, digits: Notes, size: u8 },
    /// X-Wing (2), Swordfish (3), Jellyfish (4): in the `base` lines, `digit`
    /// only fits in the `cover` lines.
    Fish { digit: Digit, base: Vec<Unit>, cover: Vec<Unit> },
    /// Two `lines` with two spots each for `digit`, aligned on `base`.
    Skyscraper { digit: Digit, lines: [Unit; 2], base: Unit },
    /// A row and a column with two spots each for `digit`, joined in `boxu`.
    TwoStringKite { digit: Digit, row: Unit, col: Unit, boxu: Unit },
    /// Pivot `x/y`, wings `x/z` and `y/z`.
    YWing { x: Digit, y: Digit, z: Digit },
    /// Pivot `x/y/z`, wings `x/z` and `y/z`.
    XyzWing { x: Digit, y: Digit, z: Digit },
    /// Three corners are `digits` only; the fourth can't be either.
    UniqueRectangle { digits: Notes },
    /// A chain of two-candidate cells: if the first isn't `z`, the last is.
    XyChain { z: Digit, length: u8 },
    /// Conjugate chains of `digit` in two colours. `wrap`: one colour sees itself.
    SimpleColoring { digit: Digit, wrap: bool },
    /// Assuming `digit` in `cell` forces `chain` and ends in `dead`.
    /// `deep`: following it also needed locked candidates and pairs.
    Contradiction { cell: Idx, digit: Digit, chain: Vec<(Idx, Digit)>, dead: Dead, deep: bool },
    /// Nothing else applies: reveal the most constrained cell.
    Reveal { candidates: Notes },
}

impl Tactic {
    /// 0 = basic, 1 = intermediate, 2 = advanced, 3 = expert, 4 = last resort.
    /// Mistakes and note fixes are level 0.
    pub fn level(&self) -> u8 {
        match self {
            Tactic::Mistake { .. }
            | Tactic::BadNotes { .. }
            | Tactic::FullHouse { .. }
            | Tactic::HiddenSingle { .. }
            | Tactic::NakedSingle { .. } => 0,
            Tactic::Pointing { .. } | Tactic::Claiming { .. } => 1,
            Tactic::NakedSubset { size, .. } | Tactic::HiddenSubset { size, .. } if *size <= 3 => 1,
            Tactic::NakedSubset { .. } | Tactic::HiddenSubset { .. } => 3,
            Tactic::Fish { base, .. } if base.len() == 2 => 2,
            Tactic::Fish { .. } => 3,
            Tactic::Skyscraper { .. } | Tactic::TwoStringKite { .. } | Tactic::YWing { .. } => 2,
            Tactic::XyzWing { .. }
            | Tactic::UniqueRectangle { .. }
            | Tactic::SimpleColoring { .. }
            | Tactic::XyChain { .. } => 3,
            Tactic::Contradiction { .. } | Tactic::Reveal { .. } => 4,
        }
    }
}

/// One explained step.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub tactic: Tactic,
    /// Rows / columns / boxes to spotlight.
    pub units: Vec<Unit>,
    /// The cells forming the pattern.
    pub cells: Vec<Idx>,
    /// Placed digits that justify the step (singles).
    pub blockers: Vec<Idx>,
    /// Cells shown as the problem (a mistake, a dead end).
    pub alert: Vec<Idx>,
    /// Candidates to colour.
    pub marks: Vec<Mark>,
    /// The digit this step places, if any.
    pub place: Option<(Idx, Digit)>,
    /// Candidates this step removes.
    pub eliminate: Vec<(Idx, Digit)>,
    /// Notes to write when the step is applied (pattern + targets, or a fix).
    pub notes: Vec<(Idx, Notes)>,
    /// The candidate grid the step was found on (for drawing).
    pub candidates: [Notes; 81],
    /// Whether the explanation is about candidates (draw them) rather than
    /// only about placed digits.
    pub show_candidates: bool,
}

impl Step {
    fn new(tactic: Tactic, f: &Finder) -> Step {
        let mut candidates = [Notes::EMPTY; 81];
        for i in 0..81 {
            candidates[i] = Notes(f.cands[i]);
        }
        Step {
            tactic,
            units: vec![],
            cells: vec![],
            blockers: vec![],
            alert: vec![],
            marks: vec![],
            place: None,
            eliminate: vec![],
            notes: vec![],
            candidates,
            show_candidates: true,
        }
    }

    /// Every cell the explanation is about (units, pattern, targets, blockers).
    pub fn area(&self) -> Vec<Idx> {
        let mut v: Vec<Idx> = self.units.iter().flat_map(|u| u.cells().iter().map(|&c| c as usize)).collect();
        v.extend(&self.cells);
        v.extend(&self.blockers);
        v.extend(&self.alert);
        v.extend(self.eliminate.iter().map(|&(c, _)| c));
        v.extend(self.place.map(|(c, _)| c));
        v.sort_unstable();
        v.dedup();
        v
    }

    /// The cell the step is "about" (to select it in the UI).
    pub fn focus(&self) -> Option<Idx> {
        match self.tactic {
            Tactic::Mistake { cell, .. } | Tactic::BadNotes { cell, .. } | Tactic::Contradiction { cell, .. } => {
                Some(cell)
            }
            _ => self.place.map(|(c, _)| c).or_else(|| self.eliminate.first().map(|&(c, _)| c)),
        }
    }

    /// The role of candidate `d` in cell `i`, if it's marked.
    pub fn mark(&self, i: Idx, d: Digit) -> Option<Role> {
        if self.eliminate.contains(&(i, d)) {
            return Some(Role::Elim);
        }
        self.marks.iter().find(|m| m.cell == i && m.digit == d).map(|m| m.role)
    }

    /// Digits removed from `i` by this step.
    pub fn eliminated_at(&self, i: Idx) -> Notes {
        let mut n = Notes::EMPTY;
        for &(c, d) in &self.eliminate {
            if c == i {
                n.insert(d);
            }
        }
        n
    }

    fn finish_eliminations(mut self) -> Step {
        let mut targets: Vec<Idx> = self.cells.clone();
        targets.extend(self.eliminate.iter().map(|&(c, _)| c));
        targets.sort_unstable();
        targets.dedup();
        for &(c, d) in &self.eliminate {
            self.marks.retain(|m| !(m.cell == c && m.digit == d));
        }
        self.notes = targets
            .into_iter()
            .filter(|&c| !self.candidates[c].is_empty())
            .map(|c| (c, Notes(self.candidates[c].0 & !self.eliminated_at(c).0)))
            .collect();
        self
    }
}

// --------------------------------------------------------------------- engine

/// Finds the next step for `game`, preferring a simple one on `preferred`.
pub fn next_step(game: &Game, preferred: Option<Idx>) -> Option<Step> {
    find_step(game, preferred, MAX_LEVEL)
}

/// The highest [`Tactic::level`]: trial and error.
pub const MAX_LEVEL: u8 = 4;

/// How hard a puzzle is to solve by hand with this engine.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Rating {
    /// The highest [`Tactic::level`] the solve needed.
    pub level: u8,
    /// Some cell only fell to a naked single, which is harder to spot than a
    /// hidden one: no row, column or box points at it.
    pub naked_single: bool,
    /// Steps taken at `level` (for level 0, every placement).
    pub steps_at_level: u16,
}

/// Solves `puzzle` the way the coach would, easiest technique first, and
/// reports what it took. `None` when it needs a technique above `max_level`,
/// which is found out without running those (slower) searches.
pub fn rate(puzzle: &crate::Puzzle, max_level: u8) -> Option<Rating> {
    let mut game = Game::new(puzzle.clone());
    let mut rating = Rating::default();
    while game.status == crate::GameStatus::Playing {
        let step = find_step(&game, None, max_level)?;
        let level = step.tactic.level();
        match level.cmp(&rating.level) {
            std::cmp::Ordering::Greater => (rating.level, rating.steps_at_level) = (level, 1),
            std::cmp::Ordering::Equal => rating.steps_at_level += 1,
            std::cmp::Ordering::Less => {}
        }
        rating.naked_single |= matches!(step.tactic, Tactic::NakedSingle { .. });
        let placed = step.place.is_some_and(|(cell, _)| game.reveal(cell) != crate::MoveOutcome::Ignored);
        let noted = !step.notes.is_empty() && game.set_notes(&step.notes);
        if !placed && !noted {
            return None; // a step that changes nothing would loop forever
        }
    }
    Some(rating)
}

/// [`next_step`] limited to techniques of [`Tactic::level`] `<= max_level`.
fn find_step(game: &Game, preferred: Option<Idx>, max_level: u8) -> Option<Step> {
    if game.status != crate::GameStatus::Playing {
        return None;
    }
    let board = game.known_board();
    let derived = Finder::derived(&board, game);

    // 1. The player's own mistakes come first: deductions are meaningless on a wrong board.
    let wrong = preferred.filter(|&i| game.is_wrong(i)).or_else(|| (0..81).find(|&i| game.is_wrong(i)));
    if let Some(cell) = wrong {
        let d = game.cell(cell).value;
        let mut s = Step::new(Tactic::Mistake { cell, wrong: d }, &derived);
        s.blockers = PEERS[cell].iter().map(|&p| p as usize).filter(|&p| game.cell(p).value == d).collect();
        s.alert = vec![cell];
        s.show_candidates = false;
        return Some(s);
    }
    let bad_notes = |i: Idx| {
        let c = game.cell(i);
        c.value == 0 && !c.notes.is_empty() && !c.notes.contains(game.solution(i))
    };
    if let Some(cell) = preferred.filter(|&i| bad_notes(i)).or_else(|| (0..81).find(|&i| bad_notes(i))) {
        let fixed = Notes(derived.cands[cell]);
        let mut s = Step::new(Tactic::BadNotes { cell, fixed }, &derived);
        s.alert = vec![cell];
        s.notes = vec![(cell, fixed)];
        s.show_candidates = false;
        return Some(s);
    }

    // 2. Singles on the placed digits alone (the classic way), then using notes.
    let noted = Finder::noted(&board, game);
    let pref = preferred.filter(|&i| board.0[i] == 0);
    if let Some(i) = pref
        && let Some(s) = derived.singles(Some(i), false) {
            return Some(s);
        }
    if let Some(s) = derived.singles(None, false) {
        return Some(s);
    }
    if let Some(s) = noted.singles(None, true) {
        return Some(s);
    }

    // 3. Candidate techniques, easiest first, one tier per `Tactic::level`.
    let f = &noted;
    let tiers: [&dyn Fn() -> Option<Step>; MAX_LEVEL as usize] = [
        &|| {
            f.locked_candidates()
                .or_else(|| f.naked_subset(2))
                .or_else(|| f.hidden_subset(2))
                .or_else(|| f.naked_subset(3))
                .or_else(|| f.hidden_subset(3))
        },
        &|| f.fish(2).or_else(|| f.y_wing()).or_else(|| f.skyscraper()).or_else(|| f.two_string_kite()),
        &|| {
            f.naked_subset(4)
                .or_else(|| f.hidden_subset(4))
                .or_else(|| f.xyz_wing())
                .or_else(|| f.fish(3))
                .or_else(|| f.unique_rectangle())
                .or_else(|| f.simple_coloring())
                .or_else(|| f.xy_chain())
                .or_else(|| f.fish(4))
        },
        &|| f.contradiction(game),
    ];
    for tier in tiers.iter().take(max_level as usize) {
        if let Some(step) = tier() {
            return Some(step);
        }
    }
    if max_level < MAX_LEVEL {
        return None;
    }

    // 4. Last resort: reveal the most constrained cell.
    let cell = pref.or_else(|| (0..81).filter(|&i| board.0[i] == 0).min_by_key(|&i| f.cands[i].count_ones()))?;
    let mut s = Step::new(Tactic::Reveal { candidates: Notes(f.cands[cell]) }, f);
    s.units = units_of(cell).to_vec();
    s.place = Some((cell, game.solution(cell)));
    Some(s)
}

/// Boxes first (easiest to scan), then rows, then columns.
const SCAN: [usize; 27] =
    [18, 19, 20, 21, 22, 23, 24, 25, 26, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17];

fn unit(u: usize) -> Unit {
    match u {
        0..9 => Unit::Row(u as u8),
        9..18 => Unit::Col((u - 9) as u8),
        _ => Unit::Box((u - 18) as u8),
    }
}

fn cells(u: usize) -> impl Iterator<Item = Idx> {
    UNITS[u].iter().map(|&c| c as usize)
}

fn units_of(i: Idx) -> [Unit; 3] {
    [Unit::Box(box_of(i) as u8), Unit::Row(row_of(i) as u8), Unit::Col(col_of(i) as u8)]
}

fn sees(a: Idx, b: Idx) -> bool {
    a != b && (row_of(a) == row_of(b) || col_of(a) == col_of(b) || box_of(a) == box_of(b))
}

fn bit(d: Digit) -> u16 {
    1 << d
}

fn digits(mask: u16) -> impl Iterator<Item = Digit> {
    (1..=9).filter(move |&d| mask & bit(d) != 0)
}

/// All `k`-element index combinations of `0..n`, in lexicographic order.
fn combos(n: usize, k: usize) -> Vec<Vec<usize>> {
    fn go(start: usize, n: usize, k: usize, cur: &mut Vec<usize>, out: &mut Vec<Vec<usize>>) {
        if cur.len() == k {
            out.push(cur.clone());
            return;
        }
        for i in start..n {
            if n - i < k - cur.len() {
                break;
            }
            cur.push(i);
            go(i + 1, n, k, cur, out);
            cur.pop();
        }
    }
    let mut out = Vec::new();
    if k <= n {
        go(0, n, k, &mut Vec::with_capacity(k), &mut out);
    }
    out
}

#[derive(Clone)]
struct Finder {
    vals: [Digit; 81],
    cands: [u16; 81],
}

/// A failed assumption: `(cell, digit, forced chain, dead end, deep)`.
type Assumption = (Idx, Digit, Vec<(Idx, Digit)>, Dead, bool);

/// Outcome of following an assumption.
enum Propagation {
    Broken(Dead),
    Stuck,
}

impl Finder {
    /// Candidates from the placed digits only.
    fn derived(board: &Grid, _game: &Game) -> Finder {
        let mut f = Finder { vals: board.0, cands: [0; 81] };
        for i in 0..81 {
            if board.0[i] == 0 {
                f.cands[i] = board.candidates(i).0;
            }
        }
        f
    }

    /// Candidates narrowed by the player's notes (when those keep the answer).
    fn noted(board: &Grid, game: &Game) -> Finder {
        let mut f = Finder::derived(board, game);
        for i in 0..81 {
            let notes = game.cell(i).notes;
            if f.vals[i] == 0 && notes.contains(game.solution(i)) {
                f.cands[i] &= notes.0;
            }
        }
        f
    }

    fn spots(&self, u: usize, d: Digit) -> Vec<Idx> {
        cells(u).filter(|&c| self.cands[c] & bit(d) != 0).collect()
    }

    fn empties(&self, u: usize) -> Vec<Idx> {
        cells(u).filter(|&c| self.vals[c] == 0).collect()
    }

    fn placed_in(&self, u: usize, d: Digit) -> bool {
        cells(u).any(|c| self.vals[c] == d)
    }

    fn step(&self, tactic: Tactic) -> Step {
        Step::new(tactic, self)
    }

    // ------------------------------------------------------------- singles

    fn singles(&self, only: Option<Idx>, via_notes: bool) -> Option<Step> {
        let ok = |i: Idx| only.is_none_or(|o| o == i);
        // Full house.
        if !via_notes {
            for u in SCAN {
                let e = self.empties(u);
                if e.len() == 1 && ok(e[0]) {
                    let used = cells(u).fold(0u16, |m, c| m | bit(self.vals[c]));
                    let d = digits(ALL_DIGITS & !used).next()?;
                    let mut s = self.step(Tactic::FullHouse { unit: unit(u) });
                    s.units = vec![unit(u)];
                    s.place = Some((e[0], d));
                    s.show_candidates = false;
                    return Some(s);
                }
            }
        }
        // Hidden single.
        for u in SCAN {
            for d in 1..=9 {
                if self.placed_in(u, d) {
                    continue;
                }
                let spots = self.spots(u, d);
                if spots.len() != 1 || !ok(spots[0]) {
                    continue;
                }
                let i = spots[0];
                let mut s = self.step(Tactic::HiddenSingle { unit: unit(u), via_notes });
                s.units = vec![unit(u)];
                s.place = Some((i, d));
                s.show_candidates = via_notes;
                // For each other empty cell, one placed `d` that explains why it can't be `d`.
                for c in self.empties(u).into_iter().filter(|&c| c != i) {
                    let reason = PEERS[c]
                        .iter()
                        .map(|&p| p as usize)
                        .filter(|&p| self.vals[p] == d)
                        .min_by_key(|&p| (!s.blockers.contains(&p), p));
                    if let Some(p) = reason
                        && !s.blockers.contains(&p) {
                            s.blockers.push(p);
                        }
                }
                if via_notes {
                    s.marks.push(Mark { cell: i, digit: d, role: Role::Key });
                }
                return Some(s);
            }
        }
        // Naked single.
        for i in (0..81).filter(|&i| ok(i)) {
            if self.vals[i] != 0 || self.cands[i].count_ones() != 1 {
                continue;
            }
            let d = digits(self.cands[i]).next()?;
            let mut seen = Notes::EMPTY;
            let mut s = self.step(Tactic::NakedSingle { seen, via_notes });
            for &p in &PEERS[i] {
                let v = self.vals[p as usize];
                if v != 0 && !seen.contains(v) {
                    seen.insert(v);
                    s.blockers.push(p as usize);
                }
            }
            s.tactic = Tactic::NakedSingle { seen, via_notes };
            s.units = units_of(i).to_vec();
            s.place = Some((i, d));
            s.show_candidates = via_notes;
            if via_notes {
                s.marks.push(Mark { cell: i, digit: d, role: Role::Key });
            }
            return Some(s);
        }
        None
    }

    // -------------------------------------------------- locked candidates

    fn locked_candidates(&self) -> Option<Step> {
        // Pointing: box → line.
        for b in 0..9 {
            for d in 1..=9 {
                let spots = self.spots(18 + b, d);
                if spots.len() < 2 {
                    continue;
                }
                let lines = [
                    spots.iter().all(|&c| row_of(c) == row_of(spots[0])).then(|| row_of(spots[0])),
                    spots.iter().all(|&c| col_of(c) == col_of(spots[0])).then(|| 9 + col_of(spots[0])),
                ];
                for line in lines.into_iter().flatten() {
                    let elim: Vec<Idx> = self.spots(line, d).into_iter().filter(|&c| box_of(c) != b).collect();
                    if !elim.is_empty() {
                        let mut s = self.step(Tactic::Pointing { digit: d, boxu: unit(18 + b), line: unit(line) });
                        s.units = vec![unit(18 + b), unit(line)];
                        return Some(self.pattern(s, &spots, d, elim.into_iter().map(|c| (c, d)).collect()));
                    }
                }
            }
        }
        // Claiming: line → box.
        for line in 0..18 {
            for d in 1..=9 {
                let spots = self.spots(line, d);
                if spots.len() < 2 || !spots.iter().all(|&c| box_of(c) == box_of(spots[0])) {
                    continue;
                }
                let b = box_of(spots[0]);
                let elim: Vec<Idx> = self.spots(18 + b, d).into_iter().filter(|c| !spots.contains(c)).collect();
                if !elim.is_empty() {
                    let mut s = self.step(Tactic::Claiming { digit: d, line: unit(line), boxu: unit(18 + b) });
                    s.units = vec![unit(line), unit(18 + b)];
                    return Some(self.pattern(s, &spots, d, elim.into_iter().map(|c| (c, d)).collect()));
                }
            }
        }
        None
    }

    /// Fills a single-digit pattern: `cells` keyed on `d`, plus eliminations.
    fn pattern(&self, mut s: Step, cells: &[Idx], d: Digit, elim: Vec<(Idx, Digit)>) -> Step {
        s.cells = cells.to_vec();
        s.marks = cells.iter().map(|&c| Mark { cell: c, digit: d, role: Role::Key }).collect();
        s.eliminate = elim;
        s.finish_eliminations()
    }

    // ------------------------------------------------------------- subsets

    fn naked_subset(&self, k: usize) -> Option<Step> {
        for u in SCAN {
            let empties = self.empties(u);
            if empties.len() <= k {
                continue;
            }
            let pool: Vec<Idx> =
                empties.iter().copied().filter(|&c| (2..=k as u32).contains(&self.cands[c].count_ones())).collect();
            for combo in combos(pool.len(), k) {
                let set: Vec<Idx> = combo.iter().map(|&j| pool[j]).collect();
                let union = set.iter().fold(0u16, |m, &c| m | self.cands[c]);
                if union.count_ones() as usize != k {
                    continue;
                }
                let elim: Vec<(Idx, Digit)> = empties
                    .iter()
                    .filter(|c| !set.contains(c))
                    .flat_map(|&c| digits(self.cands[c] & union).map(move |d| (c, d)))
                    .collect();
                if elim.is_empty() {
                    continue;
                }
                let mut s =
                    self.step(Tactic::NakedSubset { unit: unit(u), digits: Notes(union), size: k as u8 });
                s.units = vec![unit(u)];
                s.cells = set.clone();
                s.marks = set
                    .iter()
                    .flat_map(|&c| digits(self.cands[c]).map(move |d| Mark { cell: c, digit: d, role: Role::Key }))
                    .collect();
                s.eliminate = elim;
                return Some(s.finish_eliminations());
            }
        }
        None
    }

    fn hidden_subset(&self, k: usize) -> Option<Step> {
        for u in SCAN {
            let empties = self.empties(u);
            if empties.len() <= k {
                continue;
            }
            let free: Vec<Digit> = (1..=9).filter(|&d| !self.placed_in(u, d)).collect();
            for combo in combos(free.len(), k) {
                let ds: Vec<Digit> = combo.iter().map(|&j| free[j]).collect();
                let mask = ds.iter().fold(0u16, |m, &d| m | bit(d));
                let mut set: Vec<Idx> = ds.iter().flat_map(|&d| self.spots(u, d)).collect();
                set.sort_unstable();
                set.dedup();
                if set.len() != k || ds.iter().any(|&d| self.spots(u, d).is_empty()) {
                    continue;
                }
                let elim: Vec<(Idx, Digit)> =
                    set.iter().flat_map(|&c| digits(self.cands[c] & !mask).map(move |d| (c, d))).collect();
                if elim.is_empty() {
                    continue;
                }
                let mut s = self.step(Tactic::HiddenSubset { unit: unit(u), digits: Notes(mask), size: k as u8 });
                s.units = vec![unit(u)];
                s.cells = set.clone();
                s.marks = set
                    .iter()
                    .flat_map(|&c| digits(self.cands[c] & mask).map(move |d| Mark { cell: c, digit: d, role: Role::Key }))
                    .collect();
                s.eliminate = elim;
                return Some(s.finish_eliminations());
            }
        }
        None
    }

    // ---------------------------------------------------------------- fish

    /// X-Wing / Swordfish / Jellyfish of size `k`, rows-based then columns-based.
    fn fish(&self, k: usize) -> Option<Step> {
        for d in 1..=9 {
            for (base0, cover0) in [(0usize, 9usize), (9, 0)] {
                // Position masks of `d` in each base line (bit = index across the line).
                let lines: Vec<(usize, u16)> = (0..9)
                    .filter_map(|l| {
                        let mask = UNITS[base0 + l]
                            .iter()
                            .enumerate()
                            .filter(|&(_, &c)| self.cands[c as usize] & bit(d) != 0)
                            .fold(0u16, |m, (j, _)| m | 1 << j);
                        (2..=k as u32).contains(&mask.count_ones()).then_some((l, mask))
                    })
                    .collect();
                for combo in combos(lines.len(), k) {
                    let cover = combo.iter().fold(0u16, |m, &j| m | lines[j].1);
                    if cover.count_ones() as usize != k {
                        continue;
                    }
                    let base: Vec<usize> = combo.iter().map(|&j| lines[j].0).collect();
                    let cover_lines: Vec<usize> = (0..9).filter(|&j| cover & 1 << j != 0).collect();
                    let elim: Vec<(Idx, Digit)> = cover_lines
                        .iter()
                        .flat_map(|&cl| self.spots(cover0 + cl, d))
                        .filter(|&c| {
                            let l = if base0 == 0 { row_of(c) } else { col_of(c) };
                            !base.contains(&l)
                        })
                        .map(|c| (c, d))
                        .collect();
                    if elim.is_empty() {
                        continue;
                    }
                    let base_units: Vec<Unit> = base.iter().map(|&l| unit(base0 + l)).collect();
                    let cover_units: Vec<Unit> = cover_lines.iter().map(|&l| unit(cover0 + l)).collect();
                    let pattern: Vec<Idx> = base.iter().flat_map(|&l| self.spots(base0 + l, d)).collect();
                    let mut s = self.step(Tactic::Fish { digit: d, base: base_units.clone(), cover: cover_units.clone() });
                    s.units = base_units.into_iter().chain(cover_units).collect();
                    return Some(self.pattern(s, &pattern, d, elim));
                }
            }
        }
        None
    }

    // --------------------------------------------- single-digit patterns

    /// Lines (rows if `rows`, else columns) where `d` has exactly two spots.
    fn conjugate_lines(&self, d: Digit, rows: bool) -> Vec<(usize, [Idx; 2])> {
        let base = if rows { 0 } else { 9 };
        (0..9)
            .filter_map(|l| {
                let s = self.spots(base + l, d);
                (s.len() == 2).then(|| (base + l, [s[0], s[1]]))
            })
            .collect()
    }

    fn skyscraper(&self) -> Option<Step> {
        for d in 1..=9 {
            for rows in [true, false] {
                let across = |c: Idx| if rows { col_of(c) } else { row_of(c) };
                let lines = self.conjugate_lines(d, rows);
                for a in 0..lines.len() {
                    for b in a + 1..lines.len() {
                        let (la, pa) = lines[a];
                        let (lb, pb) = lines[b];
                        for (ia, ib) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                            // Base ends aligned, tops not.
                            if across(pa[ia]) != across(pb[ib]) || across(pa[1 - ia]) == across(pb[1 - ib]) {
                                continue;
                            }
                            let (ta, tb) = (pa[1 - ia], pb[1 - ib]);
                            let elim: Vec<(Idx, Digit)> = (0..81)
                                .filter(|&c| self.cands[c] & bit(d) != 0 && sees(c, ta) && sees(c, tb))
                                .map(|c| (c, d))
                                .collect();
                            if elim.is_empty() {
                                continue;
                            }
                            let base_line = if rows { 9 + col_of(pa[ia]) } else { row_of(pa[ia]) };
                            let mut s = self.step(Tactic::Skyscraper {
                                digit: d,
                                lines: [unit(la), unit(lb)],
                                base: unit(base_line),
                            });
                            s.units = vec![unit(la), unit(lb)];
                            let mut s = self.pattern(s, &[pa[ia], pb[ib], ta, tb], d, elim);
                            for m in s.marks.iter_mut().filter(|m| m.cell == ta || m.cell == tb) {
                                m.role = Role::Alt;
                            }
                            return Some(s);
                        }
                    }
                }
            }
        }
        None
    }

    fn two_string_kite(&self) -> Option<Step> {
        for d in 1..=9 {
            let rows = self.conjugate_lines(d, true);
            let cols = self.conjugate_lines(d, false);
            for &(r, rp) in &rows {
                for &(c, cp) in &cols {
                    if rp.iter().any(|x| cp.contains(x)) {
                        continue;
                    }
                    for (i, j) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                        if box_of(rp[i]) != box_of(cp[j]) {
                            continue;
                        }
                        let (x, y) = (rp[1 - i], cp[1 - j]);
                        let elim: Vec<(Idx, Digit)> = (0..81)
                            .filter(|&k| self.cands[k] & bit(d) != 0 && sees(k, x) && sees(k, y))
                            .filter(|&k| k != rp[i] && k != cp[j])
                            .map(|k| (k, d))
                            .collect();
                        if elim.is_empty() {
                            continue;
                        }
                        let boxu = unit(18 + box_of(rp[i]));
                        let mut s = self.step(Tactic::TwoStringKite { digit: d, row: unit(r), col: unit(c), boxu });
                        s.units = vec![unit(r), unit(c)];
                        let mut s = self.pattern(s, &[rp[i], cp[j], x, y], d, elim);
                        for m in s.marks.iter_mut().filter(|m| m.cell == x || m.cell == y) {
                            m.role = Role::Alt;
                        }
                        return Some(s);
                    }
                }
            }
        }
        None
    }

    // --------------------------------------------------------------- wings

    fn bivalues(&self) -> Vec<Idx> {
        (0..81).filter(|&i| self.vals[i] == 0 && self.cands[i].count_ones() == 2).collect()
    }

    fn y_wing(&self) -> Option<Step> {
        let bv = self.bivalues();
        for &p in &bv {
            let pc = self.cands[p];
            let wings: Vec<Idx> = bv
                .iter()
                .copied()
                .filter(|&w| sees(w, p) && (self.cands[w] & pc).count_ones() == 1)
                .collect();
            for (a_i, &a) in wings.iter().enumerate() {
                for &b in &wings[a_i + 1..] {
                    let (ac, bc) = (self.cands[a], self.cands[b]);
                    let z = ac & bc & !pc;
                    // a = x/z, b = y/z with x ≠ y.
                    if z.count_ones() != 1 || ac & pc == bc & pc {
                        continue;
                    }
                    let elim: Vec<(Idx, Digit)> = (0..81)
                        .filter(|&c| c != p && self.cands[c] & z != 0 && sees(c, a) && sees(c, b))
                        .map(|c| (c, z.trailing_zeros() as Digit))
                        .collect();
                    if elim.is_empty() {
                        continue;
                    }
                    let (x, y, z) = (
                        (ac & pc).trailing_zeros() as Digit,
                        (bc & pc).trailing_zeros() as Digit,
                        z.trailing_zeros() as Digit,
                    );
                    let mut s = self.step(Tactic::YWing { x, y, z });
                    s.cells = vec![p, a, b];
                    s.marks = vec![
                        Mark { cell: p, digit: x, role: Role::Key },
                        Mark { cell: p, digit: y, role: Role::Key },
                        Mark { cell: a, digit: x, role: Role::Key },
                        Mark { cell: a, digit: z, role: Role::Alt },
                        Mark { cell: b, digit: y, role: Role::Key },
                        Mark { cell: b, digit: z, role: Role::Alt },
                    ];
                    s.eliminate = elim;
                    return Some(s.finish_eliminations());
                }
            }
        }
        None
    }

    fn xyz_wing(&self) -> Option<Step> {
        let bv = self.bivalues();
        for p in (0..81).filter(|&i| self.vals[i] == 0 && self.cands[i].count_ones() == 3) {
            let pc = self.cands[p];
            let wings: Vec<Idx> = bv.iter().copied().filter(|&w| sees(w, p) && self.cands[w] & !pc == 0).collect();
            for (a_i, &a) in wings.iter().enumerate() {
                for &b in &wings[a_i + 1..] {
                    let (ac, bc) = (self.cands[a], self.cands[b]);
                    let z = ac & bc;
                    if ac == bc || z.count_ones() != 1 {
                        continue;
                    }
                    let zd = z.trailing_zeros() as Digit;
                    let elim: Vec<(Idx, Digit)> = (0..81)
                        .filter(|&c| self.cands[c] & z != 0 && sees(c, p) && sees(c, a) && sees(c, b))
                        .map(|c| (c, zd))
                        .collect();
                    if elim.is_empty() {
                        continue;
                    }
                    let x = (ac & !z).trailing_zeros() as Digit;
                    let y = (bc & !z).trailing_zeros() as Digit;
                    let mut s = self.step(Tactic::XyzWing { x, y, z: zd });
                    s.cells = vec![p, a, b];
                    s.marks = vec![
                        Mark { cell: p, digit: x, role: Role::Key },
                        Mark { cell: p, digit: y, role: Role::Key },
                        Mark { cell: p, digit: zd, role: Role::Alt },
                        Mark { cell: a, digit: x, role: Role::Key },
                        Mark { cell: a, digit: zd, role: Role::Alt },
                        Mark { cell: b, digit: y, role: Role::Key },
                        Mark { cell: b, digit: zd, role: Role::Alt },
                    ];
                    s.eliminate = elim;
                    return Some(s.finish_eliminations());
                }
            }
        }
        None
    }

    // ---------------------------------------------------------- uniqueness

    fn unique_rectangle(&self) -> Option<Step> {
        for r1 in 0..9 {
            for r2 in r1 + 1..9 {
                for c1 in 0..9 {
                    for c2 in c1 + 1..9 {
                        let corners = [r1 * 9 + c1, r1 * 9 + c2, r2 * 9 + c1, r2 * 9 + c2];
                        if corners.iter().any(|&c| self.vals[c] != 0) {
                            continue;
                        }
                        let mut boxes: Vec<usize> = corners.iter().map(|&c| box_of(c)).collect();
                        boxes.sort_unstable();
                        boxes.dedup();
                        if boxes.len() != 2 {
                            continue;
                        }
                        let pairs: Vec<Idx> =
                            corners.iter().copied().filter(|&c| self.cands[c].count_ones() == 2).collect();
                        if pairs.len() != 3 || pairs.iter().any(|&c| self.cands[c] != self.cands[pairs[0]]) {
                            continue;
                        }
                        let ab = self.cands[pairs[0]];
                        let Some(&roof) = corners.iter().find(|c| !pairs.contains(c)) else { continue };
                        if self.cands[roof] & ab != ab {
                            continue;
                        }
                        let mut s = self.step(Tactic::UniqueRectangle { digits: Notes(ab) });
                        s.cells = corners.to_vec();
                        s.marks = corners
                            .iter()
                            .flat_map(|&c| digits(ab).map(move |d| Mark { cell: c, digit: d, role: Role::Key }))
                            .collect();
                        s.eliminate = digits(ab).map(|d| (roof, d)).collect();
                        return Some(s.finish_eliminations());
                    }
                }
            }
        }
        None
    }

    // ------------------------------------------------------------ coloring

    fn simple_coloring(&self) -> Option<Step> {
        for d in 1..=9 {
            // Conjugate links: units where `d` has exactly two spots.
            let mut adj: Vec<Vec<Idx>> = vec![Vec::new(); 81];
            for u in 0..27 {
                let s = self.spots(u, d);
                if s.len() == 2 && !adj[s[0]].contains(&s[1]) {
                    adj[s[0]].push(s[1]);
                    adj[s[1]].push(s[0]);
                }
            }
            let mut color = [u8::MAX; 81];
            for start in 0..81 {
                if adj[start].is_empty() || color[start] != u8::MAX {
                    continue;
                }
                // Breadth-first 2-colouring of this chain.
                let mut comp = vec![start];
                color[start] = 0;
                let mut k = 0;
                while k < comp.len() {
                    let c = comp[k];
                    for &n in &adj[c] {
                        if color[n] == u8::MAX {
                            color[n] = 1 - color[c];
                            comp.push(n);
                        }
                    }
                    k += 1;
                }
                if comp.len() < 3 {
                    continue;
                }
                let of = |col: u8| comp.iter().copied().filter(move |&c| color[c] == col);
                // Wrap: two cells of one colour see each other → that colour is false.
                let wrapped = (0..2u8).find(|&col| of(col).any(|a| of(col).any(|b| sees(a, b))));
                let (elim, wrap): (Vec<Idx>, bool) = match wrapped {
                    Some(col) => (of(col).collect(), true),
                    None => (
                        (0..81)
                            .filter(|&c| self.cands[c] & bit(d) != 0 && !comp.contains(&c))
                            .filter(|&c| of(0).any(|a| sees(a, c)) && of(1).any(|b| sees(b, c)))
                            .collect(),
                        false,
                    ),
                };
                if elim.is_empty() {
                    continue;
                }
                let mut s = self.step(Tactic::SimpleColoring { digit: d, wrap });
                s.cells = comp.clone();
                s.marks = comp
                    .iter()
                    .map(|&c| Mark { cell: c, digit: d, role: if color[c] == 0 { Role::Key } else { Role::Alt } })
                    .collect();
                s.eliminate = elim.into_iter().map(|c| (c, d)).collect();
                return Some(s.finish_eliminations());
            }
        }
        None
    }

    // ------------------------------------------------------------ XY-chain

    /// Shortest chain of bivalue cells, each seeing the next and sharing the
    /// digit that links them, whose two ends both hold `z`.
    fn xy_chain(&self) -> Option<Step> {
        const MAX: usize = 7;
        let bv = self.bivalues();
        for len in 4..=MAX {
            for &start in &bv {
                for z in digits(self.cands[start]) {
                    let mut path = vec![start];
                    let out = self.cands[start] & !bit(z);
                    if let Some(s) = self.xy_extend(&bv, &mut path, out, z, len) {
                        return Some(s);
                    }
                }
            }
        }
        None
    }

    /// Depth-first extension of an XY-chain whose last cell is forced to `out`.
    fn xy_extend(&self, bv: &[Idx], path: &mut Vec<Idx>, out: u16, z: Digit, len: usize) -> Option<Step> {
        let last = *path.last()?;
        for &n in bv {
            if path.contains(&n) || !sees(last, n) || self.cands[n] & out == 0 {
                continue;
            }
            let next = self.cands[n] & !out;
            path.push(n);
            if path.len() == len {
                if next == bit(z) {
                    let (a, b) = (path[0], n);
                    let elim: Vec<(Idx, Digit)> = (0..81)
                        .filter(|&c| !path.contains(&c) && self.cands[c] & bit(z) != 0 && sees(c, a) && sees(c, b))
                        .map(|c| (c, z))
                        .collect();
                    if !elim.is_empty() {
                        let mut s = self.step(Tactic::XyChain { z, length: len as u8 });
                        s.cells = path.clone();
                        // Under "the first cell isn't z": each cell's forced digit is
                        // Key, the digit ruled out by the previous one is Alt.
                        let mut enter = bit(z);
                        for &c in path.iter() {
                            let on = self.cands[c] & !enter;
                            s.marks.push(Mark { cell: c, digit: enter.trailing_zeros() as Digit, role: Role::Alt });
                            s.marks.push(Mark { cell: c, digit: on.trailing_zeros() as Digit, role: Role::Key });
                            enter = on;
                        }
                        s.eliminate = elim;
                        return Some(s.finish_eliminations());
                    }
                }
            } else if let Some(s) = self.xy_extend(bv, path, next, z, len) {
                return Some(s);
            }
            path.pop();
        }
        None
    }

    // ------------------------------------------------------- contradiction

    fn place(&mut self, i: Idx, d: Digit) {
        self.vals[i] = d;
        self.cands[i] = 0;
        for &p in &PEERS[i] {
            self.cands[p as usize] &= !bit(d);
        }
    }

    /// Follows naked and hidden singles from the current state, recording
    /// every forced placement, until something breaks or nothing is forced.
    /// With `deep`, when no single is forced it also applies locked candidates
    /// and pairs (and reports through `used_deep` whether that was needed).
    fn propagate(&mut self, chain: &mut Vec<(Idx, Digit)>, limit: usize, deep: bool, used_deep: &mut bool) -> Propagation {
        loop {
            if let Some(c) = (0..81).find(|&c| self.vals[c] == 0 && self.cands[c] == 0) {
                return Propagation::Broken(Dead::Cell(c));
            }
            for u in SCAN {
                for d in 1..=9 {
                    if !self.placed_in(u, d) && self.spots(u, d).is_empty() {
                        return Propagation::Broken(Dead::Digit(unit(u), d));
                    }
                }
            }
            if chain.len() >= limit {
                return Propagation::Stuck;
            }
            let forced = (0..81)
                .find(|&c| self.vals[c] == 0 && self.cands[c].count_ones() == 1)
                .map(|c| (c, self.cands[c].trailing_zeros() as Digit))
                .or_else(|| {
                    SCAN.iter().find_map(|&u| {
                        (1..=9).find_map(|d| {
                            let s = self.spots(u, d);
                            (!self.placed_in(u, d) && s.len() == 1).then(|| (s[0], d))
                        })
                    })
                });
            let Some((c, d)) = forced else {
                let basic = if deep {
                    self.locked_candidates().or_else(|| self.naked_subset(2)).or_else(|| self.hidden_subset(2))
                } else {
                    None
                };
                let Some(step) = basic else { return Propagation::Stuck };
                for (c, d) in step.eliminate {
                    self.cands[c] &= !bit(d);
                }
                *used_deep = true;
                continue;
            };
            self.place(c, d);
            chain.push((c, d));
        }
    }

    /// Assumes each wrong candidate (fewest-candidate cells first) and keeps the
    /// one whose forced consequences break the board the fastest.
    fn contradiction(&self, game: &Game) -> Option<Step> {
        const LIMIT: usize = 81;
        let mut order: Vec<Idx> = (0..81).filter(|&i| self.vals[i] == 0).collect();
        order.sort_by_key(|&i| (self.cands[i].count_ones(), i));
        // Singles alone first (easy to follow); only if that never breaks, also
        // let locked candidates and pairs help.
        let search = |deep: bool| {
            let mut best: Option<Assumption> = None;
            for &i in &order {
                for d in digits(self.cands[i]).filter(|&d| d != game.solution(i)) {
                    let limit = best.as_ref().map_or(LIMIT, |b| b.2.len().saturating_sub(1));
                    let mut f = self.clone();
                    f.place(i, d);
                    let mut chain = Vec::new();
                    let mut used = false;
                    if let Propagation::Broken(dead) = f.propagate(&mut chain, limit, deep, &mut used)
                        && best.as_ref().is_none_or(|b| chain.len() < b.2.len()) {
                            best = Some((i, d, chain, dead, used));
                        }
                }
                if best.as_ref().is_some_and(|b| b.2.len() <= 2) {
                    break;
                }
            }
            best
        };
        let (cell, digit, chain, dead, deep) = search(false).or_else(|| search(true))?;
        let mut s = self.step(Tactic::Contradiction { cell, digit, chain: chain.clone(), dead, deep });
        s.cells = std::iter::once(cell).chain(chain.iter().map(|&(c, _)| c)).collect();
        s.marks = std::iter::once(Mark { cell, digit, role: Role::Key })
            .chain(chain.iter().map(|&(c, d)| Mark { cell: c, digit: d, role: Role::Alt }))
            .collect();
        match dead {
            Dead::Cell(c) => s.alert = vec![c],
            Dead::Digit(u, _) => s.units = vec![u],
        }
        s.eliminate = vec![(cell, digit)];
        let s = s.finish_eliminations();
        // Only the assumed cell gets its notes written; the chain was hypothetical.
        let notes = s.notes.iter().copied().filter(|&(c, _)| c == cell).collect();
        Some(Step { notes, ..s })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Difficulty, GameStatus, Puzzle, generate};

    /// Applies a step the way the UI does.
    fn apply(g: &mut Game, s: &Step) {
        match s.tactic {
            Tactic::Mistake { cell, .. } => {
                g.erase(cell);
            }
            _ => {
                if let Some((c, d)) = s.place {
                    assert_eq!(g.solution(c), d, "{:?} placed a wrong digit", s.tactic);
                    g.reveal(c);
                }
                if !s.notes.is_empty() {
                    g.set_notes(&s.notes);
                }
            }
        }
    }

    fn solve_with_steps(mut g: Game) -> Vec<Step> {
        let mut steps = Vec::new();
        while g.status == GameStatus::Playing {
            let s = next_step(&g, None).expect("a step while playing");
            for &(c, d) in &s.eliminate {
                assert_ne!(g.solution(c), d, "{:?} eliminated the answer", s.tactic);
            }
            apply(&mut g, &s);
            steps.push(s);
            assert!(steps.len() < 400, "no progress");
        }
        assert_eq!(g.status, GameStatus::Won);
        steps
    }

    fn name(t: &Tactic) -> String {
        let s = format!("{t:?}");
        let head = s.split([' ', '{', '(']).next().unwrap().to_string();
        match t {
            Tactic::NakedSubset { size, .. } | Tactic::HiddenSubset { size, .. } => format!("{head}{size}"),
            Tactic::Fish { base, .. } => format!("{head}{}", base.len()),
            _ => head,
        }
    }

    #[test]
    fn every_step_is_sound_and_solves_the_puzzle() {
        let mut seen = std::collections::BTreeMap::<String, usize>::new();
        for d in Difficulty::ALL {
            for seed in 0..12 {
                for s in solve_with_steps(Game::new(generate(d, 1000 + seed))) {
                    *seen.entry(name(&s.tactic)).or_default() += 1;
                }
            }
        }
        eprintln!("{seen:#?}");
        assert!(!seen.contains_key("Reveal"), "the engine fell back to revealing a cell");
    }

    /// Known hard puzzles that need more than the basics.
    #[test]
    fn hard_classics() {
        let puzzles = [
            // Inkala's "world's hardest", Norvig's hard1, SudokuWiki's X-Wing
            // example, and another SE 10+ grid.
            "800000000003600000070090200050007000000045700000100030001000068008500010090000400",
            "400000805030000000000700000020000060000080400000010000000603070500200000104000000",
            "100000569492056108056109240009640801064010000218035604040500016905061402621000005",
            "100007090030020008009600500005300900010080002600004000300000010040000007007000300",
        ];
        for p in puzzles {
            let givens = Grid::parse(p).unwrap();
            let solution = crate::solver::solve(&givens).expect("solvable");
            let puzzle = Puzzle {
                givens,
                solution,
                difficulty: Difficulty::Extreme,
                seed: 0,
            };
            let steps = solve_with_steps(Game::new(puzzle));
            let mut h = std::collections::BTreeMap::<String, usize>::new();
            for s in &steps { *h.entry(name(&s.tactic)).or_default() += 1; }
            eprintln!("{p}: {h:?}");
            // The two "hardest ever" grids may run out of explainable steps (they
            // need nested guesses); the others must not.
            if !p.starts_with("8000") && !p.starts_with("100007") {
                assert!(!h.contains_key("Reveal"), "{p} needed a reveal");
            }
            if p.starts_with("1000005") {
                assert!(h.contains_key("Fish2"), "the X-Wing example should use an X-Wing");
            }
        }
    }

    #[test]
    fn mistakes_and_bad_notes_come_first() {
        let mut g = Game::new(generate(Difficulty::Easy, 3));
        let i = (0..81).find(|&i| g.cell(i).value == 0).unwrap();
        let j = (0..81).rev().find(|&j| g.cell(j).value == 0).unwrap();
        let wrong = (1..=9).find(|&d| d != g.solution(j)).unwrap();
        g.toggle_note(j, wrong);
        let s = next_step(&g, None).unwrap();
        assert!(matches!(s.tactic, Tactic::BadNotes { cell, fixed } if cell == j && fixed.contains(g.solution(j))));

        let wrong = (1..=9).find(|&d| d != g.solution(i)).unwrap();
        g.place(i, wrong);
        let s = next_step(&g, None).unwrap();
        assert!(matches!(s.tactic, Tactic::Mistake { cell, .. } if cell == i));
    }

    #[test]
    fn preferred_cell_wins_when_it_has_a_single() {
        let g = Game::new(generate(Difficulty::Easy, 9));
        let board = g.known_board();
        let f = Finder::derived(&board, &g);
        let target = (0..81).rev().find(|&i| board.0[i] == 0 && f.singles(Some(i), false).is_some()).unwrap();
        let s = next_step(&g, Some(target)).unwrap();
        assert_eq!(s.place.map(|p| p.0), Some(target));
    }
}
