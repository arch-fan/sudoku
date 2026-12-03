//! Difficulty levels and their generation / scoring parameters.

use crate::tactics::{MAX_LEVEL, Rating};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Difficulty {
    Easy,
    #[default]
    Medium,
    Hard,
    Expert,
    Extreme,
}

/// What a difficulty asks of the player, measured with the coach's own
/// techniques ([`Tactic::level`](crate::Tactic::level)): a puzzle belongs to a
/// difficulty when solving it needs `min_level` and nothing above `max_level`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Band {
    pub min_level: u8,
    pub max_level: u8,
    /// Whether a cell may be left to a naked single. Easy isn't: every digit
    /// can be found by scanning a row, column or box.
    pub naked_singles: bool,
    /// Clues the generator stops removing at.
    pub min_clues: usize,
}

impl Band {
    /// Whether a solve rated `rating` stays within what this band allows.
    /// (It may still be too easy: see `min_level`.)
    pub fn allows(&self, rating: Rating) -> bool {
        rating.level <= self.max_level && (self.naked_singles || !rating.naked_single)
    }

    /// Whether every solvable puzzle is allowed, so digging needs no rating.
    pub fn is_open(&self) -> bool {
        self.max_level >= MAX_LEVEL && self.naked_singles
    }
}

impl Difficulty {
    pub const ALL: [Difficulty; 5] =
        [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard, Difficulty::Expert, Difficulty::Extreme];

    /// Stable index `0..5`, handy for per-difficulty tables.
    pub fn index(self) -> usize {
        self as usize
    }

    /// The techniques a puzzle of this difficulty needs and may need.
    ///
    /// * Easy: full houses and hidden singles, with plenty of clues.
    /// * Medium: singles of any kind, with far fewer clues.
    /// * Hard: locked candidates, pairs and triples.
    /// * Expert: X-Wing, wings, coloring, chains... every named pattern, but
    ///   never trial and error.
    /// * Extreme: no pattern is enough: something has to be assumed and refuted.
    pub fn band(self) -> Band {
        match self {
            Difficulty::Easy => Band { min_level: 0, max_level: 0, naked_singles: false, min_clues: 43 },
            Difficulty::Medium => Band { min_level: 0, max_level: 0, naked_singles: true, min_clues: 32 },
            Difficulty::Hard => Band { min_level: 1, max_level: 1, naked_singles: true, min_clues: 26 },
            // 17 is the fewest clues a unique puzzle can have: dig as far as it goes.
            Difficulty::Expert => Band { min_level: 2, max_level: 3, naked_singles: true, min_clues: 17 },
            Difficulty::Extreme => Band { min_level: MAX_LEVEL, max_level: MAX_LEVEL, naked_singles: true, min_clues: 17 },
        }
    }

    /// Points for each correct placement.
    pub fn base_points(self) -> u32 {
        match self {
            Difficulty::Easy => 10,
            Difficulty::Medium => 20,
            Difficulty::Hard => 35,
            Difficulty::Expert => 50,
            Difficulty::Extreme => 80,
        }
    }
}
