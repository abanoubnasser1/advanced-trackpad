//! Which release is newer.
fn parts(v: &str) -> Option<[u32; 3]> {
    let mut n = v.trim().trim_start_matches(['v', 'V']).split('.');
    let mut out = [0; 3];
    for (i, slot) in out.iter_mut().enumerate() {
        match n.next() { Some(p) => *slot = p.parse().ok()?, None if i > 0 => {} None => return None }
    }
    n.next().is_none().then_some(out)
}
/// A tag that isn't plain numbers ("v2.0-beta") is never offered.
pub fn newer(tag: &str, current: &str) -> bool {
    matches!((parts(tag), parts(current)), (Some(a), Some(b)) if a > b)
}

#[cfg(test)]
mod tests {
    use super::newer;
    #[test]
    fn compares_numbers_not_text() {
        assert!(newer("v1.10.0", "1.9.3"));
        assert!(newer("1.1", "1.0.9"));
        assert!(newer("v2", "1.9.9"));
        for t in ["v1.0.0", "v0.9.9", "v2.0.0-beta", "", "latest", "1.0.0.1"] { assert!(!newer(t, "1.0.0"), "{t}") }
    }
}
