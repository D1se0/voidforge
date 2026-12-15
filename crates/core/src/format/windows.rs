//! Windows: Storage cmdlets script generated from the plan. Every interpolated value is a number,
//! a fixed keyword, or a label that passed `valid_label`, so nothing user-controlled can inject code.
use super::plan::*;

fn fs_name(fs: Fs) -> &'static str {
    match fs {
        Fs::Ntfs => "NTFS",
        Fs::Exfat => "exFAT",
        Fs::Fat32 => "FAT32",
        Fs::Fat16 => "FAT",
        _ => unreachable!("rejected by resolve() for Windows"),
    }
}

/// `disk` is the Windows disk number (never a path). Every new partition gets a drive letter.
pub fn script(disk: u32, plan: &FormatPlan, parts: &[Resolved]) -> String {
    script_with(disk, plan, parts, true)
}

/// `letters = false` leaves the new volumes without a drive letter (not mounted) until the user assigns one.
pub fn script_with(disk: u32, plan: &FormatPlan, parts: &[Resolved], letters: bool) -> String {
    let mut s = String::from("$ErrorActionPreference = 'Stop'\n");
    s += &format!("$d = Get-Disk -Number {disk}\nif ($d.IsBoot -or $d.IsSystem) {{ throw 'refusing: system disk' }}\n");
    s += &format!("if ($d.IsOffline) {{ Set-Disk -Number {disk} -IsOffline $false }}\nif ($d.IsReadOnly) {{ Set-Disk -Number {disk} -IsReadOnly $false }}\n");
    s += &format!("if ($d.PartitionStyle -ne 'RAW') {{ Clear-Disk -Number {disk} -RemoveData -RemoveOEM -Confirm:$false }}\n");
    s += &format!(
        "Initialize-Disk -Number {disk} -PartitionStyle {}\n",
        if plan.table == TableKind::Gpt {
            "GPT"
        } else {
            "MBR"
        }
    );
    for (i, p) in parts.iter().enumerate() {
        let last = i + 1 == parts.len() && p.spec.size_mib.is_none();
        let size = if last {
            "-UseMaximumSize".to_string()
        } else {
            format!("-Size {}", p.size_bytes)
        };
        let active = if plan.table == TableKind::Mbr && p.spec.boot {
            " -IsActive"
        } else {
            ""
        };
        let letter = if letters { " -AssignDriveLetter" } else { "" };
        s += &format!("$p{i} = New-Partition -DiskNumber {disk} {size}{letter}{active}\n");
        let mut f = format!(
            "Format-Volume -Partition $p{i} -FileSystem {} -Confirm:$false",
            fs_name(p.spec.fs)
        );
        if let Some(l) = &p.spec.label {
            f += &format!(" -NewFileSystemLabel '{l}'");
        }
        if let Some(k) = p.spec.cluster_kib {
            f += &format!(" -AllocationUnitSize {}", k as u64 * 1024);
        }
        if !plan.quick {
            f += " -Full";
        }
        s += &f;
        s += " | Out-Null\n";
    }
    s += &format!("$r = Get-Partition -DiskNumber {disk} | ForEach-Object {{ $v = $_ | Get-Volume -ErrorAction SilentlyContinue; [pscustomobject]@{{ Index=$_.PartitionNumber; Offset=$_.Offset; Size=$_.Size; Type=[string]$_.Type; FileSystem=[string]$v.FileSystem; Label=[string]$v.FileSystemLabel; DriveLetter=[string]$_.DriveLetter }} }}\nConvertTo-Json -InputObject @($r) -Compress\n");
    s
}
