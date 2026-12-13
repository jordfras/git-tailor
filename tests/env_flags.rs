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

//! The `GT_*` environment variables that switch a flag on. They run the built
//! `gt` binary: setting a variable inside the test process would race every
//! other test reading the environment.

use std::process::{Command, Output};

const FLAG_VARIABLES: [&str; 4] = ["GT_REVERSE", "GT_NO_STASH", "GT_NO_FSYNC", "GT_FULL"];

/// `gt completions` needs neither a repository nor the network, yet still
/// parses every flag's variable.
fn gt_completions_with(variable: &str, value: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_gt"))
        .args(["completions", "--shell", "bash"])
        .env(variable, value)
        .output()
        .expect("failed to run gt")
}

#[test]
fn flag_variables_take_the_usual_ways_of_saying_yes_and_no() {
    for variable in FLAG_VARIABLES {
        for value in ["1", "0", "yes", "no", "on", "off", "true", "false"] {
            let out = gt_completions_with(variable, value);
            assert!(
                out.status.success(),
                "{variable}={value}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
        }
    }
}

#[test]
fn flag_variables_refuse_anything_else() {
    for variable in FLAG_VARIABLES {
        let out = gt_completions_with(variable, "maybe");
        assert!(!out.status.success(), "{variable}=maybe was accepted");
        assert!(
            String::from_utf8_lossy(&out.stderr).contains("invalid value"),
            "{variable}=maybe: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}
