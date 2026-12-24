use super::*;

fn pairs(ranges: Vec<Range<usize>>) -> Vec<(usize, usize)> {
    ranges.into_iter().map(|r| (r.start, r.end)).collect()
}

#[test]
fn utf16_offsets_become_sorted_joined_byte_ranges() {
    // `é` is two bytes and one unit, `😀` four bytes and two units.
    let found = |utf16: &[(usize, usize)]| pairs(byte_ranges("é😀abc", utf16.iter().copied()));
    assert_eq!(found(&[(3, 4)]), [(6, 7)]);
    assert_eq!(found(&[(1, 3)]), [(2, 6)]);
    assert_eq!(found(&[(4, 5), (3, 4), (0, 1)]), [(0, 2), (6, 8)]);
    assert_eq!(found(&[(4, 99), (50, 60), (2, 2)]), [(7, 9)]);
    // A matched character is reported by its first unit only.
    assert_eq!(found(&[(1, 2)]), [(2, 6)]);
}

#[test]
fn a_range_across_the_split_is_in_both_parts() {
    let (before, after) = split_ranges(&[0..1, 3..6], 4);
    assert_eq!(pairs(before), [(0, 1), (3, 4)]);
    assert_eq!(pairs(after), [(0, 2)]);
}
