//! What a failing run shows.

use std::fmt::Write;

use super::diff::{Difference, excerpt};

#[derive(Default)]
pub struct Report {
    pub name: String,
    pub differences: Vec<Difference>,
    /// Failures that are not differences: a candidate step, a refused request,
    /// a stale approval, the way back.
    pub problems: Vec<String>,
    pub approvals_used: usize,
}

impl Report {
    pub fn failed(&self) -> bool {
        !self.differences.is_empty() || !self.problems.is_empty()
    }

    pub fn render(&self, limit: usize) -> String {
        let mut out = String::new();
        for problem in &self.problems {
            let _ = writeln!(out, "PROBLEM  {problem}\n");
        }
        if !self.differences.is_empty() {
            let _ = writeln!(
                out,
                "{} differences (first {}):\n",
                self.differences.len(),
                limit.min(self.differences.len())
            );
        }
        for difference in self.differences.iter().take(limit) {
            let (first, reference, candidate) =
                excerpt(&difference.reference, &difference.candidate);
            let _ = writeln!(out, "at {}", difference.at);
            if difference.reference.len() > 300 {
                let _ = writeln!(out, "  first differing byte: {first}");
            }
            let _ = writeln!(out, "  reference: {reference}");
            let _ = writeln!(out, "  candidate: {candidate}\n");
        }
        out
    }
}
