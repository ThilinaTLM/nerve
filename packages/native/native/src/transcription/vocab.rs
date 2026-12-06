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
mod tests {
    use super::*;

    fn vocab() -> Vocab {
        Vocab::parse("<unk> 0\n▁hello 1\n▁wor 2\nld 3\n, 4\n<blk> 5\n").unwrap()
    }

    #[test]
    fn pieces_join_and_word_starts_become_spaces() {
        let v = vocab();
        assert_eq!(v.detokenize(&[1, 4, 2, 3]), "hello, world");
        assert_eq!(v.detokenize(&[3, 3]), "ldld");
    }

    #[test]
    fn blank_unknown_and_out_of_range_ids_are_dropped() {
        let v = vocab();
        assert_eq!(v.detokenize(&[5, 0, 1, 99]), "hello");
        assert_eq!(v.blank, 5);
        assert_eq!(v.len(), 6);
    }

    #[test]
    fn a_vocabulary_without_blank_is_rejected() {
        assert!(Vocab::parse("a 0\nb 1\n").is_err());
        assert!(Vocab::parse("").is_err());
        assert!(Vocab::parse("a 7\n<blk> 1\n").is_err());
    }

    #[test]
    fn duplicate_and_out_of_range_ids_are_rejected() {
        let dup = Vocab::parse("a 0\nb 0\n<blk> 2\n").err().unwrap();
        assert!(dup.contains("repeats token id 0"), "{dup}");
        let gap = Vocab::parse("a 0\nb 3\n<blk> 1\n").err().unwrap();
        assert!(
            gap.contains("token id 3") && gap.contains("contiguous"),
            "{gap}"
        );
        assert!(Vocab::parse("a 0\n<blk> 1\n").is_ok());
    }
}
