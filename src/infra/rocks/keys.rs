/// Zero-pad a u64 to 13 characters for lexicographic ordering.
/// Supports values up to 9,999,999,999,999 (sufficient for global event positions).
pub fn pad13(n: u64) -> String {
    format!("{:013}", n)
}

/// Zero-pad an i64 to 20 characters for lexicographic ordering.
/// Supports the full range of positive i64 values (used for timestamps).
pub fn pad20(n: i64) -> String {
    format!("{:020}", n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pad13() {
        assert_eq!(pad13(0), "0000000000000");
        assert_eq!(pad13(1), "0000000000001");
        assert_eq!(pad13(123456789), "0000123456789");
        assert_eq!(pad13(9999999999999), "9999999999999");
    }

    #[test]
    fn test_pad20() {
        assert_eq!(pad20(0), "00000000000000000000");
        assert_eq!(pad20(1), "00000000000000000001");
        assert_eq!(pad20(1704067200000), "00001704067200000000");
    }
}
