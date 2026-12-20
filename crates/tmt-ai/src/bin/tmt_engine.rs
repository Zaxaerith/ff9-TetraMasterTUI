// SPDX-License-Identifier: GPL-3.0-only

use std::io;

fn main() -> io::Result<()> {
    tmt_ai::tmi::serve(io::stdin().lock(), io::stdout())
}
