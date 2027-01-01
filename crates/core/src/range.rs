use std::ops::Range;

use crate::Error;

/// Checks that `len` bytes starting at `offset` fit inside `total` bytes,
/// and returns them as a range.
///
/// Every size and offset read from a disk must pass through this first.
/// A damaged or hostile disk can contain any number, including ones that
/// overflow when added together, so plain `offset + len` is not safe.
pub fn checked_range(offset: u64, len: u64, total: u64) -> Result<Range<u64>, Error> {
    let out_of_bounds = Error::OutOfBounds { offset, len, total };
    // `checked_add` gives `None` instead of wrapping around on overflow.
    let end = offset.checked_add(len).ok_or(out_of_bounds.clone())?;
    if end > total {
        return Err(out_of_bounds);
    }
    Ok(offset..end)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_ranges_inside_the_data_and_rejects_the_rest() {
        assert_eq!(checked_range(0, 512, 1024), Ok(0..512));
        // Ending exactly at the end is allowed.
        assert_eq!(checked_range(512, 512, 1024), Ok(512..1024));
        // An empty read at the very end is harmless.
        assert_eq!(checked_range(1024, 0, 1024), Ok(1024..1024));

        // One byte too far.
        assert!(checked_range(513, 512, 1024).is_err());
        // Starts beyond the end.
        assert!(checked_range(2048, 0, 1024).is_err());
        // Would overflow u64: must be an error, never a panic or a wrap-around.
        assert!(checked_range(u64::MAX, 1, u64::MAX).is_err());
        assert!(checked_range(1, u64::MAX, u64::MAX).is_err());
    }
}
