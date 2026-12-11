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

pub struct LinuxProvider<R: CommandRunner> {
    runner: R,
}

impl<R: CommandRunner> LinuxProvider<R> {
    pub fn new(runner: R) -> Self {
        LinuxProvider { runner }
    }
}

impl<R: CommandRunner> DeviceProvider for LinuxProvider<R> {
    fn list(&self) -> Result<Vec<DeviceInfo>, DeviceError> {
        parse_lsblk(&self.runner.run("lsblk", LSBLK_ARGS, None)?)
    }
}
