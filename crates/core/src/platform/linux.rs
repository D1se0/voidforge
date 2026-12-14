use super::CommandRunner;
use crate::device::*;
use serde::Deserialize;

pub const LSBLK_ARGS: &[&str] = &[
    "-J", "-b", "-o",
    "NAME,PATH,TYPE,SIZE,MODEL,SERIAL,TRAN,ROTA,RM,RO,FSTYPE,LABEL,MOUNTPOINTS,PARTTYPE,PARTFLAGS,PTTYPE,PKNAME",
];

const GPT_EFI: &str = "c12a7328-f81f-11d2-ba4b-00a0c93ec93b";
const GPT_BIOS_BOOT: &str = "21686148-6449-6e6f-744e-656564454649";

#[derive(Debug, Deserialize)]
struct Lsblk {
    blockdevices: Vec<Node>,
}

#[derive(Debug, Deserialize, Default)]
struct Node {
    name: String,
    path: Option<String>,
    #[serde(rename = "type")]
    kind: String,
    size: Option<u64>,
    model: Option<String>,
    serial: Option<String>,
    tran: Option<String>,
    rota: Option<bool>,
    rm: Option<bool>,
    fstype: Option<String>,
    label: Option<String>,
    #[serde(default)]
    mountpoints: Vec<Option<String>>,
    parttype: Option<String>,
    #[serde(default)]
    children: Vec<Node>,
}

fn collect_mounts(n: &Node, out: &mut Vec<String>) {
    out.extend(n.mountpoints.iter().flatten().cloned());
    for c in &n.children {
        collect_mounts(c, out);
    }
}

fn part_number(name: &str, fallback: u32) -> u32 {
    let digits: String = name
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit())
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    digits.parse().unwrap_or(fallback)
}

fn bus_of(n: &Node) -> Bus {
    let model = n.model.clone().unwrap_or_default().to_ascii_lowercase();
    if n.kind == "loop" {
        return Bus::Loop;
    }
    if ["vmware", "virtual", "qemu", "vbox"]
        .iter()
        .any(|v| model.contains(v))
    {
        return Bus::Virtual;
    }
    match n.tran.as_deref() {
        Some("nvme") => Bus::Nvme,
        Some("usb") => Bus::Usb,
        Some("sata") | Some("ata") | Some("sas") => Bus::Sata,
        _ => Bus::Unknown,
    }
}

/// Parses `lsblk -J -b` output into devices (disks and loop devices; optical/floppy skipped).
pub fn parse_lsblk(json: &str) -> Result<Vec<DeviceInfo>, DeviceError> {
    let l: Lsblk = serde_json::from_str(json)
        .map_err(|e| DeviceError::Enumeration(format!("lsblk json: {e}")))?;
    let mut devs = Vec::new();
    let (mut disk_n, mut loop_n) = (0u32, 0u32);
    let mut nodes: Vec<&Node> = l
        .blockdevices
        .iter()
        .filter(|n| n.kind == "disk" || n.kind == "loop")
        .collect();
    nodes.sort_by(|a, b| (a.name.len(), &a.name).cmp(&(b.name.len(), &b.name)));
    for n in nodes {
        let path = n.path.clone().unwrap_or_else(|| format!("/dev/{}", n.name));
        let id = if n.kind == "loop" {
            loop_n += 1;
            format!("LOOP-{}", part_number(&n.name, loop_n))
        } else {
            let id = format!("DISK-{disk_n}");
            disk_n += 1;
            id
        };
        let mut partitions = Vec::new();
        for (i, c) in n.children.iter().filter(|c| c.kind == "part").enumerate() {
            let mut mounts = Vec::new();
            collect_mounts(c, &mut mounts);
            let is_swap = mounts.iter().any(|m| m == "[SWAP]")
                || c.fstype.as_deref() == Some("swap") && !mounts.is_empty();
            mounts.retain(|m| m != "[SWAP]");
            let pt = c.parttype.clone().unwrap_or_default().to_ascii_lowercase();
            partitions.push(PartitionInfo {
                index: part_number(&c.name, i as u32 + 1),
                start_bytes: 0,
                size_bytes: c.size.unwrap_or(0),
                fs: c.fstype.clone(),
                label: c.label.clone(),
                mountpoints: mounts,
                is_efi: pt == GPT_EFI || pt == "0xef",
                is_swap,
                is_boot: pt == GPT_BIOS_BOOT,
            });
        }
        // Filesystem / LVM / crypt directly on the whole device (or non-"part" children in use).
        let mut whole = Vec::new();
        n.mountpoints
            .iter()
            .flatten()
            .for_each(|m| whole.push(m.clone()));
        for c in n.children.iter().filter(|c| c.kind != "part") {
            collect_mounts(c, &mut whole);
        }
        let whole_swap = whole.iter().any(|m| m == "[SWAP]");
        whole.retain(|m| m != "[SWAP]");
        if !whole.is_empty() || whole_swap || (n.fstype.is_some() && partitions.is_empty()) {
            partitions.push(PartitionInfo {
                index: 0,
                size_bytes: n.size.unwrap_or(0),
                fs: n.fstype.clone(),
                label: n.label.clone(),
                mountpoints: whole,
                is_swap: whole_swap,
                ..Default::default()
            });
        }
        devs.push(DeviceInfo {
            id,
            path,
            model: n.model.clone().unwrap_or_default().trim().to_string(),
            serial: n.serial.clone().filter(|s| !s.trim().is_empty()),
            size_bytes: n.size.unwrap_or(0),
            bus: bus_of(n),
            rotational: if n.kind == "loop" { None } else { n.rota },
            removable: n.rm.unwrap_or(false),
            partitions,
            os_system_flag: false,
        });
    }
    Ok(devs)
}

/// Hot-plug safety: `DISK-N` is the position in the listing, so plugging a disk in could renumber the others between
/// the moment the user looks at the list and the moment an operation is prepared. This registry remembers which id each
/// physical disk got the first time it was seen and never reuses an id while the process lives; the first listing keeps
/// the plain ordinal numbering.
#[derive(Default)]
pub struct IdRegistry {
    seen: Vec<(String, u32)>,
}

fn disk_key(d: &DeviceInfo) -> String {
    match &d.serial {
        Some(s) => format!("serial:{s}:{}", d.size_bytes),
        None => format!("path:{}:{}:{}", d.path, d.model, d.size_bytes),
    }
}

impl IdRegistry {
    pub fn stabilise(&mut self, devs: &mut [DeviceInfo]) {
        let first = self.seen.is_empty();
        for d in devs.iter_mut().filter(|d| d.id.starts_with("DISK-")) {
            let key = disk_key(d);
            let n = match self.seen.iter().find(|(k, _)| *k == key) {
                Some((_, n)) => *n,
                None => {
                    let n = if first {
                        d.id[5..].parse().unwrap_or(0)
                    } else {
                        self.seen.iter().map(|(_, n)| n + 1).max().unwrap_or(0)
                    };
                    self.seen.push((key, n));
                    n
                }
            };
            d.id = format!("DISK-{n}");
        }
    }
}

pub type SharedIds = std::sync::Arc<std::sync::Mutex<IdRegistry>>;

pub struct LinuxProvider<R: CommandRunner> {
    runner: R,
    ids: SharedIds,
}

impl<R: CommandRunner> LinuxProvider<R> {
    pub fn new(runner: R) -> Self {
        LinuxProvider {
            runner,
            ids: Default::default(),
        }
    }
    /// Provider sharing one id registry across instances (the helper builds a provider per request).
    pub fn with_ids(runner: R, ids: SharedIds) -> Self {
        LinuxProvider { runner, ids }
    }
}

impl<R: CommandRunner> DeviceProvider for LinuxProvider<R> {
    fn list(&self) -> Result<Vec<DeviceInfo>, DeviceError> {
        let mut devs = parse_lsblk(&self.runner.run("lsblk", LSBLK_ARGS, None)?)?;
        self.ids
            .lock()
            .map_err(|_| DeviceError::Enumeration("id registry poisoned".into()))?
            .stabilise(&mut devs);
        Ok(devs)
    }
}

#[cfg(test)]
mod id_tests {
    use super::*;

    fn disk(id: &str, path: &str, serial: &str) -> DeviceInfo {
        DeviceInfo {
            id: id.into(),
            path: path.into(),
            model: "M".into(),
            serial: Some(serial.into()),
            size_bytes: 100,
            bus: Bus::Sata,
            rotational: None,
            removable: false,
            partitions: vec![],
            os_system_flag: false,
        }
    }

    #[test]
    fn plugging_a_disk_never_renumbers_the_others() {
        let mut reg = IdRegistry::default();
        let mut a = vec![
            disk("DISK-0", "/dev/sda", "AAA"),
            disk("DISK-1", "/dev/sdb", "BBB"),
        ];
        reg.stabilise(&mut a);
        assert_eq!((a[0].id.as_str(), a[1].id.as_str()), ("DISK-0", "DISK-1"));
        // a new disk that sorts BEFORE sdb shifts the ordinals of the plain listing
        let mut b = vec![
            disk("DISK-0", "/dev/sda", "AAA"),
            disk("DISK-1", "/dev/sdaa", "NEW"),
            disk("DISK-2", "/dev/sdb", "BBB"),
        ];
        reg.stabilise(&mut b);
        assert_eq!(b[0].id, "DISK-0");
        assert_eq!(b[2].id, "DISK-1", "sdb keeps its id");
        assert_eq!(b[1].id, "DISK-2", "the new disk gets a fresh id");
        // unplug and replug: the same disk comes back with the same id, ids are never reused
        let mut c = vec![
            disk("DISK-0", "/dev/sda", "AAA"),
            disk("DISK-1", "/dev/sdb", "BBB"),
        ];
        reg.stabilise(&mut c);
        assert_eq!(c[1].id, "DISK-1");
        let mut d = vec![
            disk("DISK-0", "/dev/sda", "AAA"),
            disk("DISK-1", "/dev/sdc", "ZZZ"),
        ];
        reg.stabilise(&mut d);
        assert_eq!(d[1].id, "DISK-3");
    }
}
