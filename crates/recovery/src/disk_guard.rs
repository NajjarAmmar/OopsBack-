//! Makes sure recovered files are never saved to the disk being scanned.
//!
//! Saving there could overwrite the very data we are trying to recover.
//! Drive letters are not enough to tell: one physical disk can hold
//! several partitions (`E:` and `F:` on the same USB stick), so we compare
//! the physical disks behind each location instead.

use oopsback_core::Error;

/// Names one physical disk, as reported by Windows (for example its disk
/// number or device ID). Finding it needs Windows APIs, which come later.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhysicalDiskId(pub String);

/// The physical disks a location lives on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiskIdentity {
    /// Usually one disk. A volume spanned over several disks lists them all.
    Known(Vec<PhysicalDiskId>),
    /// Windows could not tell us. We must then assume the worst.
    Unknown,
}

/// Returns `Ok` only if we are sure `output` shares no physical disk with
/// `source`. Fails closed: an unknown identity is refused.
pub fn check_output_not_on_source(
    source: &DiskIdentity,
    output: &DiskIdentity,
) -> Result<(), Error> {
    let (DiskIdentity::Known(source_disks), DiskIdentity::Known(output_disks)) = (source, output)
    else {
        return Err(Error::Refused(
            "cannot tell which physical disk is involved, so the output might be on the drive being scanned",
        ));
    };
    // An empty list tells us nothing, so it is as bad as Unknown.
    if source_disks.is_empty() || output_disks.is_empty() {
        return Err(Error::Refused(
            "cannot tell which physical disk is involved, so the output might be on the drive being scanned",
        ));
    }
    if output_disks.iter().any(|disk| source_disks.contains(disk)) {
        return Err(Error::Refused(
            "the output folder is on the same physical disk as the drive being scanned",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn disks(ids: &[&str]) -> DiskIdentity {
        DiskIdentity::Known(
            ids.iter()
                .map(|id| PhysicalDiskId((*id).to_owned()))
                .collect(),
        )
    }

    #[test]
    fn refuses_the_same_physical_disk_even_through_another_partition() {
        // Say E: and F: are two partitions of one USB stick, disk 2: both
        // report the same physical disk, so saving to F: is refused.
        let source_e = disks(&["disk2"]);
        let output_f = disks(&["disk2"]);
        assert!(check_output_not_on_source(&source_e, &output_f).is_err());

        // A spanned output volume that includes the source disk is refused too.
        let spanned = disks(&["disk0", "disk2"]);
        assert!(check_output_not_on_source(&source_e, &spanned).is_err());
    }

    #[test]
    fn allows_a_different_physical_disk() {
        let usb = disks(&["disk2"]);
        let internal = disks(&["disk0"]);
        assert_eq!(check_output_not_on_source(&usb, &internal), Ok(()));
    }

    #[test]
    fn refuses_when_either_identity_is_unknown() {
        let known = disks(&["disk0"]);
        let unknown = DiskIdentity::Unknown;
        assert!(check_output_not_on_source(&unknown, &known).is_err());
        assert!(check_output_not_on_source(&known, &unknown).is_err());
        assert!(check_output_not_on_source(&unknown, &unknown).is_err());
        // "Known" but empty is treated as unknown.
        assert!(check_output_not_on_source(&disks(&[]), &known).is_err());
    }
}
