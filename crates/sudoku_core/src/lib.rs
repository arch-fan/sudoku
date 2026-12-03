//! # sudoku_core
//!
//! Pure, dependency-free Sudoku engine shared by every frontend.
//!
//! * [`grid`]       – board geometry (rows, columns, boxes, peers) and bit-set helpers.
//! * [`solver`]     – fast bitmask backtracking solver / solution counter.
//! * [`generator`]  – unique-solution puzzle generator per [`Difficulty`].
//! * [`game`]       – a playable game: placements, notes, undo, mistakes, score.
//! * [`tactics`]    – the tactics engine: the next human-style step, explained. It also rates
//!   how hard a puzzle is, which is what the generator aims at.
//! * [`rng`]        – tiny deterministic PRNG (no `getrandom`, works on wasm out of the box).

pub mod difficulty;
pub mod game;
pub mod generator;
pub mod grid;
pub mod rng;
#[cfg(feature = "serde")]
mod save;
pub mod solver;
pub mod tactics;

pub use difficulty::{Band, Difficulty};
pub use game::{Cell, Game, GameStatus, MoveOutcome, Unit};
pub use generator::{Puzzle, generate};
pub use grid::{Digit, Grid, Idx, Notes};
pub use rng::Rng;
pub use tactics::{Dead, Mark, Rating, Role, Step, Tactic, next_step, rate};
