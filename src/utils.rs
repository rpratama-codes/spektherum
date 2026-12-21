use std::cmp::Ordering;

/// Compare dotted version numbers, e.g. 1.9.2 < 1.10.0.
#[allow(dead_code)]
pub fn vercmp(a: &str, b: &str) -> Ordering {
    if a.is_empty() && b.is_empty() {
        return Ordering::Equal;
    }
    if a.is_empty() {
        return Ordering::Less;
    }
    if b.is_empty() {
        return Ordering::Greater;
    }

    let mut a_parts = a.split('.');
    let mut b_parts = b.split('.');

    loop {
        match (a_parts.next(), b_parts.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(pa), Some(pb)) => {
                let xa = parse_leading_i64(pa);
                let xb = parse_leading_i64(pb);
                match xa.cmp(&xb) {
                    Ordering::Equal => continue,
                    ord => return ord,
                }
            }
        }
    }
}

fn parse_leading_i64(s: &str) -> i64 {
    let digits: String = s.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<i64>().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_vercmp() {
        assert_eq!(vercmp("1.2.3", "1.2.3"), Ordering::Equal);
        assert_eq!(vercmp("1.2.3", "1.2.2"), Ordering::Greater);
        assert_eq!(vercmp("1.2.2", "1.2.3"), Ordering::Less);
        assert_eq!(vercmp("1.2.3", "1"), Ordering::Greater);
        assert_eq!(vercmp("1.2.3", "1."), Ordering::Greater);
        assert_eq!(vercmp("1.2.3", "1.2"), Ordering::Greater);
        assert_eq!(vercmp("1.2.3", "1.2."), Ordering::Greater);
        assert_eq!(vercmp("1.15.3", "1.2"), Ordering::Greater);
        assert_eq!(vercmp("2", "1.2.2"), Ordering::Greater);
        assert_eq!(vercmp("1.2.3", ""), Ordering::Greater);
        assert_eq!(vercmp("", ""), Ordering::Equal);
        assert_eq!(vercmp("123", "123"), Ordering::Equal);
        assert_eq!(vercmp("0.2.3", "1"), Ordering::Less);
        assert_eq!(vercmp("0.9.8", "0.10.1"), Ordering::Less);
        assert_eq!(vercmp("1.200", "2.20"), Ordering::Less);
        assert_eq!(vercmp("1.0.0", "2.0.0"), Ordering::Less);
        assert_eq!(vercmp("1.0.0", "1.0.1"), Ordering::Less);
    }
}
