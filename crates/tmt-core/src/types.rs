// SPDX-License-Identifier: GPL-3.0-only

use std::fmt;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Owner {
    Player,
    Opponent,
}

impl Owner {
    pub const ALL: [Self; 2] = [Self::Player, Self::Opponent];

    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn flip(self) -> Self {
        match self {
            Self::Player => Self::Opponent,
            Self::Opponent => Self::Player,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CardOrigin {
    pub owner: Owner,
    pub hand_slot: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CardType {
    P,
    M,
    X,
    A,
}

impl CardType {
    pub const fn as_char(self) -> char {
        match self {
            Self::P => 'P',
            Self::M => 'M',
            Self::X => 'X',
            Self::A => 'A',
        }
    }
}

impl fmt::Display for CardType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_char())
    }
}

/// Hexadecimal representation of the displayed high nibble of a raw stat.
pub const fn hex_digit(raw: u8) -> char {
    b"0123456789ABCDEF"[(raw >> 4) as usize] as char
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum Direction {
    N,
    NE,
    E,
    SE,
    S,
    SW,
    W,
    NW,
}

impl Direction {
    pub const ALL: [Self; 8] = [
        Self::N,
        Self::NE,
        Self::E,
        Self::SE,
        Self::S,
        Self::SW,
        Self::W,
        Self::NW,
    ];

    pub const fn opposite(self) -> Self {
        Self::ALL[(self as usize + 4) % 8]
    }

    pub fn neighbor(self, pos: u8) -> Option<u8> {
        if pos >= 16 {
            return None;
        }
        let (dr, dc) = match self {
            Self::N => (-1, 0),
            Self::NE => (-1, 1),
            Self::E => (0, 1),
            Self::SE => (1, 1),
            Self::S => (1, 0),
            Self::SW => (1, -1),
            Self::W => (0, -1),
            Self::NW => (-1, -1),
        };
        let row = (pos / 4) as i8 + dr;
        let col = (pos % 4) as i8 + dc;
        ((0..4).contains(&row) && (0..4).contains(&col)).then(|| row as u8 * 4 + col as u8)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Arrows(pub u8);

impl Arrows {
    pub const fn contains(self, direction: Direction) -> bool {
        self.0 & (1 << direction as u8) != 0
    }

    pub fn directions(self) -> impl Iterator<Item = Direction> {
        Direction::ALL
            .into_iter()
            .filter(move |&dir| self.contains(dir))
    }
}

/// Displayed battle start values, with raw zero normalized to one.
/// An extremum can be observed without identifying its contributing stat.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct StatReveals {
    pub atk: Option<u8>,
    pub pdef: Option<u8>,
    pub mdef: Option<u8>,
    pub min_defense: Option<u8>,
    pub min_stat: Option<u8>,
    pub max_stat: Option<u8>,
}
