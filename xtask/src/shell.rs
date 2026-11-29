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

use std::mem;

/// One command of a shell line, with quotes removed from its words.
#[derive(Debug, PartialEq)]
pub struct SimpleCommand {
    pub words: Vec<String>,
    /// Byte offset in the line where the command's first word starts.
    pub start: usize,
}

/// Splits a shell line into commands at `;`, `&`, `|`, parentheses and
/// newlines outside quotes. Close enough to bash and PowerShell to find a
/// `git commit` and its arguments, which is all it is for.
pub fn simple_commands(line: &str) -> Vec<SimpleCommand> {
    let mut splitter = Splitter::default();
    let mut chars = line.char_indices();
    while let Some((at, c)) = chars.next() {
        match c {
            ' ' | '\t' | '\r' => splitter.end_word(),
            '\n' | ';' | '&' | '|' | '(' | ')' => splitter.end_command(),
            '\\' => match chars.next() {
                Some((_, '\n')) | None => {}
                Some((_, escaped)) => splitter.push(at, escaped),
            },
            '\'' => {
                splitter.open_word(at);
                for (_, c) in chars.by_ref().take_while(|&(_, c)| c != '\'') {
                    splitter.push(at, c);
                }
            }
            '"' => {
                splitter.open_word(at);
                while let Some((_, c)) = chars.next() {
                    match c {
                        '"' => break,
                        '\\' => {
                            if let Some((_, escaped)) = chars.next() {
                                splitter.push(at, escaped);
                            }
                        }
                        c => splitter.push(at, c),
                    }
                }
            }
            c => splitter.push(at, c),
        }
    }
    splitter.end_command();
    splitter.commands
}

#[derive(Default)]
struct Splitter {
    commands: Vec<SimpleCommand>,
    words: Vec<String>,
    // `Some("")` after an empty quoted word such as `''`, which is still a word.
    word: Option<String>,
    start: usize,
}

impl Splitter {
    fn open_word(&mut self, at: usize) {
        if self.words.is_empty() && self.word.is_none() {
            self.start = at;
        }
        self.word.get_or_insert_with(String::new);
    }

    fn push(&mut self, at: usize, c: char) {
        self.open_word(at);
        self.word.get_or_insert_with(String::new).push(c);
    }

    fn end_word(&mut self) {
        if let Some(word) = self.word.take() {
            self.words.push(word);
        }
    }

    fn end_command(&mut self) {
        self.end_word();
        if !self.words.is_empty() {
            self.commands.push(SimpleCommand {
                words: mem::take(&mut self.words),
                start: self.start,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &str) -> Vec<Vec<String>> {
        simple_commands(line).into_iter().map(|c| c.words).collect()
    }

    #[test]
    fn separators_outside_quotes_split_commands() {
        assert_eq!(
            words("a 1; b && c || d | e & f\ng (h)"),
            [
                vec!["a", "1"],
                vec!["b"],
                vec!["c"],
                vec!["d"],
                vec!["e"],
                vec!["f"],
                vec!["g"],
                vec!["h"]
            ]
        );
    }

    #[test]
    fn separators_inside_quotes_stay_in_the_word() {
        assert_eq!(
            words(r#"echo "a && b; c" 'd | e'"#),
            [vec!["echo", "a && b; c", "d | e"]]
        );
    }

    #[test]
    fn adjacent_quoted_and_bare_text_is_one_word() {
        assert_eq!(words(r#"x"a b"'c'd"#), [vec!["xa bcd"]]);
    }

    #[test]
    fn an_empty_quoted_word_is_kept() {
        assert_eq!(words("a '' b"), [vec!["a", "", "b"]]);
    }

    #[test]
    fn backslash_escapes_and_continues_lines() {
        assert_eq!(
            words("a \\\nb \\; \"c\\\"d\""),
            [vec!["a", "b", ";", "c\"d"]]
        );
    }

    #[test]
    fn a_command_starts_at_its_first_word() {
        let commands = simple_commands("  a; 'b' c");
        assert_eq!(commands[0].start, 2);
        assert_eq!(commands[1].start, 5);
    }
}
