use crate::machine::Machine;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub struct SourceMap {
    by_row: BTreeMap<usize, u16>,
    by_pc: BTreeMap<u16, usize>,
}

impl SourceMap {
    pub fn row(&self, pc: u16) -> Option<usize> {
        self.by_pc.get(&pc).copied()
    }
    pub fn pc(&self, row: usize) -> Option<u16> {
        self.by_row.get(&row).copied()
    }
    pub fn len(&self) -> usize {
        self.by_pc.len()
    }

    // Match only unambiguous single-word rows from a GPASM listing.
    pub fn parse(source: &str, listing: &str, m: &Machine) -> Self {
        let lines: Vec<_> = source.lines().collect();
        let mut candidates = Vec::new();
        let (mut rows, mut addresses) = (BTreeSet::new(), BTreeSet::new());
        let (mut repeated_rows, mut repeated_addresses) = (BTreeSet::new(), BTreeSet::new());
        for line in listing.lines() {
            let Some((pc, word, row, text)) = entry(line) else {
                continue;
            };
            if !addresses.insert(pc) {
                repeated_addresses.insert(pc);
            }
            let Some(src) = lines.get(row) else { continue };
            if !same_code(src, text) {
                continue;
            }
            if !rows.insert(row) {
                repeated_rows.insert(row);
            }
            if let Ok(i) = m.lines.binary_search_by_key(&pc, |l| l.0) {
                if m.lines[i].1 == word {
                    candidates.push((row, pc))
                }
            }
        }
        let mut map = Self::default();
        for (row, pc) in candidates {
            if repeated_rows.contains(&row) || repeated_addresses.contains(&pc) {
                continue;
            }
            map.by_row.insert(row, pc);
            map.by_pc.insert(pc, row);
        }
        map
    }
}
fn same_code(a: &str, b: &str) -> bool {
    let code = |s: &str| {
        s.split(';')
            .next()
            .unwrap_or("")
            .split_ascii_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    let a = code(a);
    !a.is_empty() && a == code(b)
}
fn entry(s: &str) -> Option<(u16, u16, usize, &str)> {
    if s.get(4..7) != Some("   ") || !s.get(11..22)?.trim().is_empty() {
        return None;
    }
    let pc = u16::from_str_radix(s.get(..4)?, 16).ok()?;
    if pc >= ax12::WORDS as u16 {
        return None;
    }
    let word = u16::from_str_radix(s.get(7..11)?, 16).ok()?;
    let row = s.get(22..27)?.parse::<usize>().ok()?.checked_sub(1)?;
    Some((pc, word, row, s.get(28..)?))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_missing_mismatched_and_ambiguous_lines() {
        let m = crate::demos::named("led_pattern.hex").machine().unwrap();
        let src = " org 0\n\tgoto   start ; note\nreturn";
        let good = "0000   2805           00002         goto start\n";
        let map = SourceMap::parse(src, good, &m);
        assert_eq!(map.pc(1), Some(0));
        assert_eq!(map.row(0), Some(1));
        for bad in [
            good.replace("2805", "2806"),
            good.replace("goto", "call"),
            good.repeat(2),
            good.replace("00002", "00000"),
            good.replace("0000 ", "2007 "),
            good.replace("2805 ", "2805 1111 "),
            good.replace("00002", "00006"),
        ] {
            assert_eq!(SourceMap::parse(src, &bad, &m).len(), 0, "{bad}")
        }
    }
}
