//! Typo hints: the known name a mistyped one most likely meant.

/// Levenshtein distance, by characters
fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cur = row[j + 1];
            row[j + 1] = (prev + usize::from(ca != *cb)).min(row[j] + 1).min(cur + 1);
            prev = cur;
        }
    }
    row[b.len()]
}

/// the known name a typo most likely meant: within two edits (one for a short
/// word), or the one name that contains it or is contained in it
pub fn nearest<'a>(word: &str, known: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let word_l = word.to_lowercase();
    let limit = if word.chars().count() <= 4 { 1 } else { 2 };
    let known: Vec<&str> = known.into_iter().collect();
    let best = known.iter().map(|k| (distance(&word_l, &k.to_lowercase()), *k)).filter(|(d, _)| *d <= limit).min();
    if let Some((_, k)) = best {
        return Some(k);
    }
    let containing: Vec<&str> = known.iter().copied()
        .filter(|k| word_l.len() >= 3 && k.len() >= 3 && (k.to_lowercase().contains(&word_l) || word_l.contains(&k.to_lowercase())))
        .collect();
    (containing.len() == 1).then(|| containing[0])
}
