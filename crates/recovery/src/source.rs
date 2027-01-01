use oopsback_core::{Error, checked_range};

/// Raw, read-only access to the bytes of a drive or disk image.
///
/// This trait deliberately has no write method, so code that only holds
/// a `SectorSource` has no way to change the drive it is scanning.
pub trait SectorSource {
    /// Total size of the source in bytes.
    fn size_bytes(&self) -> u64;

    /// Fills all of `buf` with the bytes starting at `offset`.
    ///
    /// Must return an error, never panic, if the range does not fit.
    /// `&mut self` because reading a real file moves its read position.
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<(), Error>;
}

/// A source held entirely in memory. Used by tests (so they never need a
/// real disk) and for small disk images later.
#[derive(Debug, Clone)]
pub struct MemorySource {
    data: Vec<u8>,
}

impl MemorySource {
    pub fn new(data: Vec<u8>) -> Self {
        Self { data }
    }
}

impl SectorSource for MemorySource {
    fn size_bytes(&self) -> u64 {
        // A Vec length always fits in u64 on the platforms we build for;
        // saturating keeps this panic-free even if that ever changed.
        u64::try_from(self.data.len()).unwrap_or(u64::MAX)
    }

    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<(), Error> {
        let total = self.size_bytes();
        let len = u64::try_from(buf.len()).unwrap_or(u64::MAX);
        let out_of_bounds = Error::OutOfBounds { offset, len, total };
        let range = checked_range(offset, len, total)?;
        // Converting to usize can fail on 32-bit systems for huge offsets.
        let start = usize::try_from(range.start).map_err(|_| out_of_bounds.clone())?;
        let end = usize::try_from(range.end).map_err(|_| out_of_bounds.clone())?;
        // `get` returns None instead of panicking if the range is wrong.
        let bytes = self.data.get(start..end).ok_or(out_of_bounds)?;
        buf.copy_from_slice(bytes);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_inside_the_source_and_refuses_reads_past_the_end() {
        let mut source = MemorySource::new(vec![1, 2, 3, 4, 5, 6, 7, 8]);

        let mut buf = [0u8; 3];
        source.read_at(2, &mut buf).unwrap();
        assert_eq!(buf, [3, 4, 5]);

        // A hostile disk could ask for any offset; these must be errors.
        let mut buf = [0u8; 4];
        assert!(source.read_at(6, &mut buf).is_err());
        assert!(source.read_at(u64::MAX, &mut buf).is_err());
        // The buffer is left untouched after a refused read.
        assert_eq!(buf, [0, 0, 0, 0]);
    }
}
