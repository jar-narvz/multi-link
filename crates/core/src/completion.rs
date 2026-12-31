//! Plain, bounded notification text. Clients display these words verbatim.
use multi_link_model::Timestamp;
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct CompletionWords {
    pub title: String,
    pub subtitle: String,
    pub body: String,
}

pub fn words(
    repo: &str,
    step: Option<&str>,
    prompt: Option<&str>,
    at: Option<Timestamp>,
    completed: Option<Timestamp>,
    likely: bool,
    said: Option<&str>,
) -> CompletionWords {
    let folder = repo
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or(repo);
    let folder = clean(folder);
    let name: String = folder.chars().take(30).collect();
    let name = if folder.chars().count() > 30 {
        format!("{name}…")
    } else {
        folder
    };
    let minutes = at.zip(completed).map_or(0, |(from, to)| {
        to.epoch_ms().saturating_sub(from.epoch_ms()).max(0) / 60_000
    });
    let time = match (minutes / 60, minutes % 60) {
        (0, 0) => "under 1 min".into(),
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    };
    let label = step.map(|step| format!("Step {step}")).or_else(|| {
        prompt
            .filter(|text| prompt_allowed(text))
            .map(|text| format!("“{}”", cut_words(&clean(text), 40)))
    });
    let mut subtitle = label.map_or_else(|| time.clone(), |label| format!("{label} · {time}"));
    if likely {
        subtitle.push_str(" · likely");
    }
    CompletionWords {
        title: format!("Codex finished · {name}"),
        subtitle,
        body: preview(said.unwrap_or("")),
    }
}

/// The same skill/context preamble filter used by session row labels.
pub fn prompt_allowed(text: &str) -> bool {
    !text.trim().is_empty()
        && !text
            .trim_start()
            .starts_with("Base directory for this skill:")
        && !text
            .trim_start()
            .starts_with("Background (from the session that started this one):")
}

fn cut_words(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.into();
    }
    let prefix: String = text.chars().take(limit - 1).collect();
    let end = if text.chars().nth(limit - 1).is_some_and(char::is_whitespace) {
        prefix.len()
    } else {
        prefix.rfind(char::is_whitespace).unwrap_or(prefix.len())
    };
    format!("{}…", prefix[..end].trim_end())
}

/// The first sentence of the first paragraph or list item, as plain text.
fn preview(text: &str) -> String {
    let mut fence: Option<(char, usize)> = None;
    let mut heading = String::new();
    let mut prose = String::new();
    for line in text.lines() {
        // Far more than is shown; keeps the work small for any message.
        let line: String = line.trim().chars().take(1000).collect();
        let mut line = line.as_str();
        while let Some(rest) = line.strip_prefix('>') {
            line = rest.trim_start();
        }
        if let Some((mark, open)) = fence {
            let count = run_of(line, mark);
            if count >= open && line.chars().count() == count {
                fence = None;
            }
            continue;
        }
        if let Some(open) = opens_fence(line) {
            fence = Some(open);
            if prose.is_empty() {
                continue;
            }
            break;
        }
        let item = list_item(line);
        let title = heading_text(line);
        if line.is_empty() || line.starts_with('|') || is_rule(line) || title.is_some() {
            if !prose.is_empty() {
                break;
            }
            if heading.is_empty() {
                heading = inline_plain(title.unwrap_or(""));
            }
            continue;
        }
        if item.is_some() && !prose.is_empty() {
            break;
        }
        prose.push_str(item.unwrap_or(line));
        prose.push(' ');
        if prose.len() > 4000 {
            break;
        }
    }
    let plain = inline_plain(&prose);
    let plain = if plain.is_empty() { heading } else { plain };
    let mut end = plain.len();
    let mut chars = plain.char_indices().peekable();
    while let Some((index, ch)) = chars.next() {
        if matches!(ch, '.' | '!' | '?')
            && chars.peek().is_none_or(|(_, next)| next.is_whitespace())
        {
            end = index + ch.len_utf8();
            break;
        }
    }
    cut_words(&plain[..end], 140)
}

fn run_of(text: &str, mark: char) -> usize {
    text.chars().take_while(|ch| *ch == mark).count()
}

/// A backtick fence has no backtick after it: "```cargo test``` passes" is text.
fn opens_fence(line: &str) -> Option<(char, usize)> {
    let mark = line.chars().next().filter(|ch| matches!(ch, '`' | '~'))?;
    let count = run_of(line, mark);
    (count >= 3 && (mark == '~' || !line[count..].contains('`'))).then_some((mark, count))
}

/// `# Title`, or a line that is only bold and is not a sentence.
fn heading_text(line: &str) -> Option<&str> {
    let hashes = run_of(line, '#');
    if (1..=6).contains(&hashes)
        && line[hashes..]
            .chars()
            .next()
            .is_none_or(char::is_whitespace)
    {
        return Some(&line[hashes..]);
    }
    let bold = line.strip_suffix(':').unwrap_or(line);
    bold.strip_prefix("**")?
        .strip_suffix("**")
        .filter(|text| !text.is_empty() && !text.contains("**") && !text.ends_with(['.', '!', '?']))
}

fn is_rule(line: &str) -> bool {
    line.chars().next().is_some_and(|mark| {
        matches!(mark, '-' | '*' | '_' | '=')
            && line.chars().filter(|ch| *ch == mark).count() >= 3
            && line.chars().all(|ch| ch == mark || ch.is_whitespace())
    })
}

fn list_item(line: &str) -> Option<&str> {
    let rest = ["- ", "* ", "+ "]
        .iter()
        .find_map(|mark| line.strip_prefix(mark))
        .or_else(|| {
            let (number, rest) = line.split_once(". ").or_else(|| line.split_once(") "))?;
            (!number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())).then_some(rest)
        })?
        .trim_start();
    Some(
        ["[ ] ", "[x] ", "[X] "]
            .iter()
            .find_map(|mark| rest.strip_prefix(mark))
            .unwrap_or(rest),
    )
}

/// Text on one line without control, direction-changing or invisible characters.
fn clean(text: &str) -> String {
    let visible: String = text
        .chars()
        .filter_map(|ch| match ch {
            _ if ch.is_whitespace() => Some(' '),
            '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{feff}' => None,
            '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' => None,
            _ => (!ch.is_control()).then_some(ch),
        })
        .collect();
    visible.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Remove markdown marks that are really marks: `*.rs` and `__init__.py` stay.
fn inline_plain(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut skip = vec![false; chars.len()];
    let mut at = 0;
    while at < chars.len() {
        let mark = chars[at];
        if skip[at] {
            at += 1;
            continue;
        }
        let run = chars[at..].iter().take_while(|ch| **ch == mark).count();
        match mark {
            '`' => {
                let mut end = at + run;
                while end < chars.len() {
                    let close = chars[end..].iter().take_while(|ch| **ch == '`').count();
                    if close == run {
                        break;
                    }
                    end += close.max(1);
                }
                if end < chars.len() {
                    out.extend(&chars[at + run..end]);
                    at = end + run;
                } else {
                    at += run;
                }
                continue;
            }
            '!' if chars.get(at + 1) == Some(&'[') && link(&chars, at + 1).is_some() => {
                at += 1;
                continue;
            }
            '[' => {
                if let Some((label, end)) = link(&chars, at) {
                    skip[label..end].fill(true);
                    at += 1;
                    continue;
                }
            }
            '*' | '_' | '~' if mark != '~' || run == 2 => {
                if opens(&chars, at, run)
                    && let Some(close) = closing(&chars, at + run, mark, run)
                {
                    skip[close..close + run].fill(true);
                } else {
                    out.extend(&chars[at..at + run]);
                }
                at += run;
                continue;
            }
            _ => {}
        }
        out.push(mark);
        at += 1;
    }
    clean(&out)
}

/// For `[label](url)` at `at`: where the label ends and where the link ends.
fn link(chars: &[char], at: usize) -> Option<(usize, usize)> {
    let mut open = 0;
    let label = at
        + chars[at..].iter().position(|ch| {
            open += i32::from(*ch == '[') - i32::from(*ch == ']');
            open == 0
        })?;
    if chars.get(label + 1) != Some(&'(') {
        return None;
    }
    let mut depth = 0;
    for (index, ch) in chars.iter().enumerate().skip(label + 1) {
        match ch {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return Some((label, index + 1));
        }
    }
    None
}

fn opens(chars: &[char], at: usize, run: usize) -> bool {
    // `*.rs` and `src/**/x` are paths, not emphasis.
    chars
        .get(at + run)
        .is_some_and(|ch| !ch.is_whitespace() && !matches!(ch, '.' | '/'))
        && (at == 0 || !(chars[at - 1].is_alphanumeric() || chars[at - 1] == '/'))
}

fn closing(chars: &[char], from: usize, mark: char, run: usize) -> Option<usize> {
    let mut at = from;
    while at < chars.len() {
        let count = chars[at..].iter().take_while(|ch| **ch == mark).count();
        let after = &chars[at + count..];
        // `__init__.py`: a mark followed by `.p` is inside a name.
        let ends = match after {
            [next, ..] if next.is_alphanumeric() => false,
            ['.', next, ..] if next.is_alphanumeric() => false,
            _ => true,
        };
        if count == run && at > from {
            if chars[at - 1].is_whitespace() && opens(chars, at, run) {
                return None; // `_private and _other_`: the second one opens.
            }
            if !chars[at - 1].is_whitespace() && chars[at - 1] != '/' && ends {
                // `__enter__` is a name.
                let name = mark == '_'
                    && run == 2
                    && chars[from..at]
                        .iter()
                        .all(|ch| ch.is_ascii_lowercase() || *ch == '_');
                return (!name).then_some(at);
            }
        }
        at += count.max(1);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn body_is_the_first_plain_sentence() {
        for (said, body) in [
            ("**Summary**\n\nFixed the login.", "Fixed the login."),
            ("**Summary:**\nFixed it.", "Fixed it."),
            ("**Fixed the login.** All tests pass.", "Fixed the login."),
            ("**Fixed it.**", "Fixed it."),
            ("```cargo test``` passes.", "cargo test passes."),
            ("````md\n```\ncode\n```\n````\nReal text.", "Real text."),
            ("```\nnever closed", ""),
            ("#42 is fixed.\nTests pass.", "#42 is fixed."),
            ("---\nDone.", "Done."),
            ("| a | b |\n|---|---|\n\nDone.", "Done."),
            ("- [x] Did it.\n- [ ] Not this.", "Did it."),
            ("1) First.\n2) Second.", "First."),
            (
                "Updated __init__.py and src/*.rs.",
                "Updated __init__.py and src/*.rs.",
            ),
            ("Moved src/*.rs to lib/*.rs.", "Moved src/*.rs to lib/*.rs."),
            ("Ran 2 * 3 cases.", "Ran 2 * 3 cases."),
            (
                "Removed ~~old~~ *new* __The code__.",
                "Removed old new The code.",
            ),
            (
                "See ![shot](a.png) and [the *docs*](b(c).md).",
                "See shot and the docs.",
            ),
            ("Keep [this] and arr[0].", "Keep [this] and arr[0]."),
            ("A \u{202e}b\u{200b}\u{1b}[31m c.", "A b[31m c."),
            ("One line\nwrapped here. Next.", "One line wrapped here."),
            ("Changed:\n- a\n- b", "Changed:"),
            ("## Done", "Done"),
            (
                "[P1] Fix the check in [a.rs](/w/a.rs:3).",
                "[P1] Fix the check in a.rs.",
            ),
            (
                "Changed arr[0] and [docs](http://u).",
                "Changed arr[0] and docs.",
            ),
            (
                "Renamed src/**/*.rs and lib/**/*.rs.",
                "Renamed src/**/*.rs and lib/**/*.rs.",
            ),
            (
                "Moved *.rs files to old/* and *.md to docs/*.",
                "Moved *.rs files to old/* and *.md to docs/*.",
            ),
            (
                "Renamed _private and _other_.",
                "Renamed _private and other.",
            ),
            (
                "Call __enter__ and __exit__.",
                "Call __enter__ and __exit__.",
            ),
            ("", ""),
        ] {
            assert_eq!(preview(said), body, "{said:?}");
        }
    }

    #[test]
    fn huge_messages_stay_cheap_and_bounded() {
        for mark in ["[", "[](", "*a", "`", "_", "{", "\n", "- x\n", "é", "~~a"] {
            let started = std::time::Instant::now();
            assert!(preview(&mark.repeat(100_000)).chars().count() <= 140);
            assert!(started.elapsed().as_secs() < 2, "{mark:?}");
        }
    }

    #[test]
    fn title_and_prompt_have_no_control_characters() {
        let words = words(
            "/w/re\u{1b}po",
            None,
            Some("Fix\u{7} \u{202e}it"),
            None,
            None,
            false,
            None,
        );
        assert_eq!(words.title, "Codex finished · repo");
        assert_eq!(words.subtitle, "“Fix it” · under 1 min");
    }
}
