// Copyright 2026 Thomas Johannesson
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

pub mod commit;
pub mod stop;

use std::io;
use std::process::ExitCode;

use serde_json::Value;

pub enum Verdict {
    Allow,
    Block(String),
}

impl Verdict {
    fn from_check(result: anyhow::Result<()>) -> Self {
        match result {
            Ok(()) => Verdict::Allow,
            Err(reason) => Verdict::Block(format!("{reason:#}")),
        }
    }

    /// Exit code 2 is the harness's "block": it refuses the stop or the tool
    /// call and hands stderr to Claude as the reason.
    pub fn into_exit_code(self) -> ExitCode {
        match self {
            Verdict::Allow => ExitCode::SUCCESS,
            Verdict::Block(reason) => {
                eprintln!("{reason}");
                ExitCode::from(2)
            }
        }
    }
}

/// The event the harness writes to stdin as JSON, or `Null` if it is unreadable.
pub fn read_input() -> Value {
    serde_json::from_reader(io::stdin().lock()).unwrap_or(Value::Null)
}
