//! JSON parse errors worded and located exactly as Python's `json` module
//! reports them (`Expecting value: line 1 column 1 (char 0)`): these strings
//! reach the model in tool results, and say plainly where the text went wrong.
//!
//! A validating scanner that mirrors CPython's json.decoder error points; it
//! is only consulted once serde_json has already rejected the text.

fn position(chars: &[char], pos: usize) -> String {
    let pos = pos.min(chars.len());
    let line = chars[..pos].iter().filter(|c| **c == '\n').count() + 1;
    let col = match chars[..pos].iter().rposition(|c| *c == '\n') {
        Some(nl) => pos - nl,
        None => pos + 1,
    };
    format!("line {line} column {col} (char {pos})")
}

struct Err(String, usize);

fn is_ws(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r')
}

struct Scanner<'a> {
    s: &'a [char],
}

impl Scanner<'_> {
    fn ws(&self, mut i: usize) -> usize {
        while i < self.s.len() && is_ws(self.s[i]) {
            i += 1;
        }
        i
    }

    fn starts(&self, i: usize, word: &str) -> bool {
        let w: Vec<char> = word.chars().collect();
        self.s.get(i..i + w.len()) == Some(&w[..])
    }

    /// scan_once: a value at i, or "Expecting value" at i
    fn value(&self, i: usize) -> Result<usize, Err> {
        let Some(&c) = self.s.get(i) else { return Result::Err(Err("Expecting value".into(), i)) };
        match c {
            '"' => self.string(i + 1),
            '{' => self.object(i + 1),
            '[' => self.array(i + 1),
            'n' if self.starts(i, "null") => Ok(i + 4),
            't' if self.starts(i, "true") => Ok(i + 4),
            'f' if self.starts(i, "false") => Ok(i + 5),
            'N' if self.starts(i, "NaN") => Ok(i + 3),
            'I' if self.starts(i, "Infinity") => Ok(i + 8),
            '-' if self.starts(i, "-Infinity") => Ok(i + 9),
            _ => self.number(i).ok_or(Err("Expecting value".into(), i)),
        }
    }

    /// `-?(0|[1-9][0-9]*)(\.[0-9]+)?([eE][-+]?[0-9]+)?`
    fn number(&self, i: usize) -> Option<usize> {
        let s = self.s;
        let mut j = i;
        if s.get(j) == Some(&'-') {
            j += 1;
        }
        match s.get(j) {
            Some('0') => j += 1,
            Some(c) if c.is_ascii_digit() => {
                while s.get(j).is_some_and(char::is_ascii_digit) {
                    j += 1;
                }
            }
            _ => return None,
        }
        if s.get(j) == Some(&'.') && s.get(j + 1).is_some_and(char::is_ascii_digit) {
            j += 1;
            while s.get(j).is_some_and(char::is_ascii_digit) {
                j += 1;
            }
        }
        if matches!(s.get(j), Some('e' | 'E')) {
            let mut k = j + 1;
            if matches!(s.get(k), Some('+' | '-')) {
                k += 1;
            }
            if s.get(k).is_some_and(char::is_ascii_digit) {
                while s.get(k).is_some_and(char::is_ascii_digit) {
                    k += 1;
                }
                j = k;
            }
        }
        Some(j)
    }

    /// scanstring: `begin` is just past the opening quote
    fn string(&self, begin: usize) -> Result<usize, Err> {
        let s = self.s;
        let mut i = begin;
        loop {
            let Some(&c) = s.get(i) else { return Result::Err(Err("Unterminated string starting at".into(), begin - 1)) };
            match c {
                '"' => return Ok(i + 1),
                '\\' => {
                    let Some(&e) = s.get(i + 1) else {
                        return Result::Err(Err("Unterminated string starting at".into(), begin - 1));
                    };
                    if e == 'u' {
                        let hex: String = s.get(i + 2..i + 6).map(|h| h.iter().collect()).unwrap_or_default();
                        if hex.len() != 4 || !hex.chars().all(|h| h.is_ascii_hexdigit()) {
                            return Result::Err(Err("Invalid \\uXXXX escape".into(), i + 1)); // at the u, as CPython
                        }
                        i += 6;
                    } else if "\"\\/bfnrt".contains(e) {
                        i += 2;
                    } else {
                        return Result::Err(Err("Invalid \\escape".into(), i)); // the C scanner names no character
                    }
                }
                c if (c as u32) < 0x20 => {
                    // the C scanner's wording: the character itself is not named
                    return Result::Err(Err("Invalid control character at".into(), i));
                }
                _ => i += 1,
            }
        }
    }

    fn object(&self, start: usize) -> Result<usize, Err> {
        let s = self.s;
        let mut end = self.ws(start);
        match s.get(end) {
            Some('}') => return Ok(end + 1),
            Some('"') => {}
            _ => return Result::Err(Err("Expecting property name enclosed in double quotes".into(), end)),
        }
        end += 1;
        loop {
            end = self.string(end)?;
            end = self.ws(end);
            if s.get(end) != Some(&':') {
                return Result::Err(Err("Expecting ':' delimiter".into(), end));
            }
            end = self.ws(end + 1);
            end = self.value(end)?;
            end = self.ws(end);
            let next = s.get(end).copied();
            end += 1;
            match next {
                Some('}') => return Ok(end),
                Some(',') => {}
                _ => return Result::Err(Err("Expecting ',' delimiter".into(), end - 1)),
            }
            let comma = end - 1;
            end = self.ws(end);
            let next = s.get(end).copied();
            end += 1;
            if next != Some('"') {
                if next == Some('}') {
                    return Result::Err(Err("Illegal trailing comma before end of object".into(), comma));
                }
                return Result::Err(Err("Expecting property name enclosed in double quotes".into(), end - 1));
            }
        }
    }

    fn array(&self, start: usize) -> Result<usize, Err> {
        let s = self.s;
        let mut end = self.ws(start);
        if s.get(end) == Some(&']') {
            return Ok(end + 1);
        }
        loop {
            end = self.value(end)?;
            end = self.ws(end);
            let next = s.get(end).copied();
            end += 1;
            match next {
                Some(']') => return Ok(end),
                Some(',') => {}
                _ => return Result::Err(Err("Expecting ',' delimiter".into(), end - 1)),
            }
            let comma = end - 1;
            end = self.ws(end);
            if s.get(end) == Some(&']') {
                return Result::Err(Err("Illegal trailing comma before end of array".into(), comma));
            }
        }
    }
}

/// Python's `json.loads(text)` error message, or None when Python would accept it
pub fn python_json_error(text: &str) -> Option<String> {
    let chars: Vec<char> = text.chars().collect();
    let scanner = Scanner { s: &chars };
    let result = scanner.value(scanner.ws(0)).and_then(|end| {
        let end = scanner.ws(end);
        if end != chars.len() { Result::Err(Err("Extra data".into(), end)) } else { Ok(end) }
    });
    match result {
        Ok(_) => None,
        Result::Err(Err(message, pos)) => Some(format!("{message}: {}", position(&chars, pos))),
    }
}

/// a JSON parse error worded and located as Python's json module reports it
/// (falling back to serde's own wording if the two parsers disagree).
pub fn json_error(text: &str, e: serde_json::Error) -> String {
    python_json_error(text).unwrap_or_else(|| {
        let msg = e.to_string();
        let head = msg.split(" at line ").next().unwrap_or(&msg).to_string();
        format!("{head}: line {} column {}", e.line(), e.column())
    })
}

#[cfg(test)]
mod tests {
    use super::python_json_error as e;

    #[test]
    fn messages_match_python() {
        assert_eq!(e("not json").unwrap(), "Expecting value: line 1 column 1 (char 0)");
        assert_eq!(e("").unwrap(), "Expecting value: line 1 column 1 (char 0)");
        assert_eq!(e("{\"a\": 1").unwrap(), "Expecting ',' delimiter: line 1 column 8 (char 7)");
        assert_eq!(e("{\"a\" 1}").unwrap(), "Expecting ':' delimiter: line 1 column 6 (char 5)");
        assert_eq!(e("{a: 1}").unwrap(), "Expecting property name enclosed in double quotes: line 1 column 2 (char 1)");
        assert_eq!(e("{\"a\": 1,}").unwrap(), "Illegal trailing comma before end of object: line 1 column 8 (char 7)");
        assert_eq!(e("[1,]").unwrap(), "Illegal trailing comma before end of array: line 1 column 3 (char 2)");
        assert_eq!(e("{} x").unwrap(), "Extra data: line 1 column 4 (char 3)");
        assert_eq!(e("\"abc").unwrap(), "Unterminated string starting at: line 1 column 1 (char 0)");
        assert_eq!(e("[1,\n 2,\n x]").unwrap(), "Expecting value: line 3 column 2 (char 9)");
        assert_eq!(e("\"a\\qb\"").unwrap(), "Invalid \\escape: line 1 column 3 (char 2)");
        assert_eq!(e("{\"a\": [1, 2], \"b\": null}"), None);
    }
}
