// PushCenter – Desktop Push Notifications
// An unofficial Pushover Open Client. Not released or supported by Pushover.
//
// Copyright (C) 2026 Brad Stancel
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.

//! Scaffold entry point. The real client is not written yet; see
//! `docs/architecture.rst` for the design and `TODO.rst` for the plan.

const NAME: &str = env!("CARGO_PKG_NAME");
const VERSION: &str = env!("CARGO_PKG_VERSION");

fn usage() -> String {
    format!(
        "PushCenter – Desktop Push Notifications ({NAME} {VERSION})\n\
         An unofficial Pushover Open Client. Not released or supported by Pushover.\n\n\
         Usage: {NAME} [--version | --help]\n\n\
         This is a scaffold build; the client itself is not implemented yet."
    )
}

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("--version" | "-V") => println!("{NAME} {VERSION}"),
        _ => println!("{}", usage()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usage_states_unofficial_status() {
        // Pushover's distribution guidelines require clients to say they
        // are unofficial; keep that in every user-facing banner.
        assert!(usage().contains("unofficial Pushover Open Client"));
    }
}
