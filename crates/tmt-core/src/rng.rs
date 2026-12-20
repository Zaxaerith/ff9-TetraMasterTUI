// SPDX-License-Identifier: GPL-3.0-only

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Mulberry32 {
    state: u32,
}

impl Mulberry32 {
    pub const fn new(seed: u32) -> Self {
        Self { state: seed }
    }

    pub const fn state(self) -> u32 {
        self.state
    }

    pub fn next_u32(&mut self) -> u32 {
        let mut z = self.state.wrapping_add(0x6D2B_79F5);
        self.state = z;
        z = (z ^ (z >> 15)).wrapping_mul(z | 1);
        z ^= z.wrapping_add((z ^ (z >> 7)).wrapping_mul(z | 61));
        z ^ (z >> 14)
    }

    /// The rejection sampler shared with TTT; the upper bound is exclusive.
    pub fn next_u32_bound(&mut self, bound: u32) -> u32 {
        assert!(bound > 0);
        let zone = u32::MAX - u32::MAX % bound;
        loop {
            let value = self.next_u32();
            if value < zone {
                return value % bound;
            }
        }
    }

    pub fn next_bool(&mut self) -> bool {
        self.next_u32() & 1 == 1
    }
}
