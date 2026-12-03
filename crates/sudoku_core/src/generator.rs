//! Puzzle generation: random full grid → dig holes while the solution stays
//! unique and the puzzle stays within reach of the requested difficulty →
//! keep it if it also needs what that difficulty promises, else start over.
//!
//! Difficulty is measured by solving the puzzle with the tactics engine, the
//! same one that coaches the player, so a puzzle never asks for a technique
//! its difficulty doesn't announce (see [`Difficulty::band`]).

use crate::difficulty::{Band, Difficulty};
use crate::grid::Grid;
use crate::rng::Rng;
use crate::solver::{has_unique_solution, random_solution};
use crate::tactics::rate;

#[derive(Clone, Debug)]
pub struct Puzzle {
    pub givens: Grid,
    pub solution: Grid,
    pub difficulty: Difficulty,
    pub seed: u64,
}

/// Between one in three and one in five grids end up needing what their band
/// asks for, so running out of attempts is a theoretical case.
const MAX_ATTEMPTS: usize = 200;

/// Generates a unique-solution puzzle for `difficulty`, deterministically from `seed`.
pub fn generate(difficulty: Difficulty, seed: u64) -> Puzzle {
    let mut rng = Rng::new(seed);
    let band = difficulty.band();
    let mut attempts = 0;
    loop {
        attempts += 1;
        let solution = random_solution(&mut rng);
        let mut puzzle = Puzzle { givens: solution, solution, difficulty, seed };
        dig(&mut puzzle, &band, &mut rng);
        // Digging never left the band's reach, so the puzzle can only be too easy.
        if needs(&puzzle, band.min_level) || attempts == MAX_ATTEMPTS {
            return puzzle;
        }
    }
}

/// Whether solving `puzzle` takes a technique of `level` or above. Cheap even
/// for the top levels: the searches of `level` itself never run.
fn needs(puzzle: &Puzzle, level: u8) -> bool {
    level == 0 || rate(puzzle, level - 1).is_none()
}

/// Removes clues while the solution stays unique and the puzzle stays within
/// `band`: first in 180°-symmetric pairs (prettier layouts), then single cells
/// to push below what symmetry alone allows.
fn dig(puzzle: &mut Puzzle, band: &Band, rng: &mut Rng) {
    let mut clues = 81;
    let mut remove = |puzzle: &mut Puzzle, cells: &[usize]| {
        if clues - cells.len() < band.min_clues {
            return;
        }
        let before = puzzle.givens;
        for &i in cells {
            puzzle.givens.0[i] = 0;
        }
        let keeps = has_unique_solution(&puzzle.givens)
            && (band.is_open() || rate(puzzle, band.max_level).is_some_and(|rating| band.allows(rating)));
        if keeps {
            clues -= cells.len();
        } else {
            puzzle.givens = before;
        }
    };

    let mut pairs: Vec<usize> = (0..41).collect(); // 40 symmetric pairs + centre
    rng.shuffle(&mut pairs);
    for i in pairs {
        if i == 40 { remove(puzzle, &[i]) } else { remove(puzzle, &[i, 80 - i]) }
    }

    let mut singles: Vec<usize> = (0..81).filter(|&i| puzzle.givens.0[i] != 0).collect();
    rng.shuffle(&mut singles);
    for i in singles {
        remove(puzzle, &[i]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solver::solve;
    use crate::tactics::MAX_LEVEL;

    #[test]
    fn every_difficulty_generates_unique_puzzles() {
        for (k, d) in Difficulty::ALL.into_iter().enumerate() {
            let p = generate(d, 1234 + k as u64);
            assert!(has_unique_solution(&p.givens), "{d:?}");
            assert_eq!(solve(&p.givens).unwrap(), p.solution);
            for i in 0..81 {
                if p.givens.0[i] != 0 {
                    assert_eq!(p.givens.0[i], p.solution.0[i]);
                }
            }
        }
    }

    /// Every puzzle needs exactly what its difficulty announces: nothing
    /// harder, nothing easier.
    #[test]
    fn puzzles_stay_in_their_band() {
        for d in Difficulty::ALL {
            let band = d.band();
            for seed in 0..40 {
                let p = generate(d, seed);
                let rating = rate(&p, MAX_LEVEL).expect("every unique puzzle can be solved");
                assert!(band.allows(rating), "{d:?} seed {seed}: too hard, {rating:?}");
                assert!(rating.level >= band.min_level, "{d:?} seed {seed}: too easy, {rating:?}");
                assert!(p.givens.filled() >= band.min_clues, "{d:?} seed {seed}");
            }
        }
    }

    /// The five difficulties are five different things to ask of a player.
    #[test]
    fn bands_do_not_overlap() {
        let bands = Difficulty::ALL.map(Difficulty::band);
        for pair in bands.windows(2) {
            let (easier, harder) = (pair[0], pair[1]);
            let harder_techniques = harder.min_level > easier.max_level;
            let same_techniques_but_harder = harder.min_level == easier.min_level
                && harder.max_level == easier.max_level
                && harder.min_clues < easier.min_clues
                && (harder.naked_singles, easier.naked_singles) == (true, false);
            assert!(harder_techniques || same_techniques_but_harder, "{easier:?} vs {harder:?}");
        }
    }

    #[test]
    fn deterministic() {
        let a = generate(Difficulty::Hard, 99);
        let b = generate(Difficulty::Hard, 99);
        assert_eq!(a.givens, b.givens);
    }
}
