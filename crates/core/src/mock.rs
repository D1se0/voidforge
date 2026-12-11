//! Mock devices for unit tests (never touches real hardware).
use crate::device::*;

pub struct MockProvider(pub Vec<DeviceInfo>);

impl DeviceProvider for MockProvider {
    fn list(&self) -> Result<Vec<DeviceInfo>, DeviceError> {
        Ok(self.0.clone())
    }
}

pub fn system_disk() -> DeviceInfo {
    DeviceInfo {
        id: "DISK-0".into(),
        path: "/dev/sda".into(),
        model: "Mock System".into(),
        serial: Some("SYS0000AAAA".into()),
        size_bytes: 64 << 30,
        bus: Bus::Sata,
        rotational: Some(false),
        removable: false,
        os_system_flag: false,
        partitions: vec![
            PartitionInfo {
                index: 1,
                size_bytes: 512 << 20,
                fs: Some("vfat".into()),
                is_efi: true,
                mountpoints: vec!["/boot/efi".into()],
                ..Default::default()
            },
            PartitionInfo {
                index: 2,
                size_bytes: 60 << 30,
                fs: Some("ext4".into()),
                mountpoints: vec!["/".into()],
                ..Default::default()
            },
        ],
    }
}

pub fn test_disk() -> DeviceInfo {
    DeviceInfo {
        id: "DISK-1".into(),
        path: "/dev/sdb".into(),
        model: "Mock Test".into(),
        serial: Some("TST1234WXYZ".into()),
        size_bytes: 20 << 30,
        bus: Bus::Virtual,
        rotational: Some(false),
        removable: false,
        os_system_flag: false,
        partitions: vec![],
    }
}

pub fn windows_system_disk() -> DeviceInfo {
    DeviceInfo {
        id: "DISK-0".into(),
        path: r"\\.\PHYSICALDRIVE0".into(),
        model: "Mock NVMe".into(),
        serial: Some("WIN0000BBBB".into()),
        size_bytes: 64 << 30,
        bus: Bus::Nvme,
        rotational: Some(false),
        removable: false,
        os_system_flag: true,
        partitions: vec![PartitionInfo {
            index: 3,
            mountpoints: vec![r"C:\".into()],
            ..Default::default()
        }],
    }
}
