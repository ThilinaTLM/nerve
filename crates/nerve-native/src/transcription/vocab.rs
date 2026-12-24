//! SentencePiece `vocab.txt` (`<token> <id>` per line) and detokenization.

pub(crate) struct Vocab {
    /// Token text by id; `▁` is already turned into a space.
    tokens: Vec<String>,
    pub(crate) blank: usize,
}

impl Vocab {
    pub(crate) fn parse(text: &str) -> Result<Self, String> {
        let mut entries: Vec<(usize, String)> = Vec::new();
        for line in text.lines().filter(|l| !l.trim().is_empty()) {
            let (token, id) = line
                .rsplit_once(' ')
                .ok_or("The vocabulary has a line without an id")?;
            let id: usize = id
                .trim()
                .parse()
                .map_err(|_| "The vocabulary has an invalid id".to_string())?;
            entries.push((id, token.to_string()));
        }
        if entries.is_empty() {
            return Err("The vocabulary is empty".into());
        }
        let mut slots: Vec<Option<String>> = vec![None; entries.len()];
        let mut blank = None;
        for (id, token) in entries {
            if id >= slots.len() {
                return Err(format!(
                    "The vocabulary has token id {id} outside 0..{}; ids must be contiguous",
                    slots.len()
                ));
            }
            if slots[id].is_some() {
                return Err(format!("The vocabulary repeats token id {id}"));
            }
            if token == "<blk>" {
                blank = Some(id);
            }
            slots[id] = Some(token.replace('▁', " "));
        }
        let mut tokens = Vec::with_capacity(slots.len());
        for (id, slot) in slots.into_iter().enumerate() {
            tokens.push(slot.ok_or_else(|| format!("The vocabulary has no token id {id}"))?);
        }
        let blank = blank.ok_or("The vocabulary has no <blk> token")?;
        Ok(Self { tokens, blank })
    }

    pub(crate) fn len(&self) -> usize {
        self.tokens.len()
    }

    /// Joins token pieces; a leading `▁` becomes a space. Special tokens such as `<unk>` are dropped.
    pub(crate) fn detokenize(&self, ids: &[usize]) -> String {
        let mut text = String::new();
        for &id in ids {
            let Some(token) = self.tokens.get(id) else {
                continue;
            };
            if id == self.blank || (token.starts_with('<') && token.ends_with('>')) {
                continue;
            }
            text.push_str(token);
        }
        text.trim().to_string()
    }
}

#[cfg(test)]
#[path = "tests/vocab.rs"]
mod tests;
