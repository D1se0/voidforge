//! Erasure certificate: JSON (self-hash + optional HMAC-SHA256) and a minimal PDF rendering.
use super::engine::{Status, Verification, WipeReport};
use crate::device::DeviceInfo;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Certificate {
    pub tool: String,
    pub tool_version: String,
    pub issued_unix_ms: u128,
    pub device_id: String,
    pub device_path: String,
    pub device_model: String,
    pub device_serial: Option<String>,
    pub device_size_bytes: u64,
    pub method: String,
    pub passes: usize,
    pub status: Status,
    pub dry_run: bool,
    pub duration_ms: u128,
    pub avg_mb_per_s: f64,
    pub bytes_written: u64,
    pub verification: Verification,
    pub failed_blocks: usize,
    pub operator: String,
    /// SHA-256 over the canonical JSON of this certificate with `content_sha256` and `hmac_sha256` empty.
    pub content_sha256: String,
    /// HMAC-SHA256 with the key in `VOIDFORGE_CERT_KEY`, when set.
    pub hmac_sha256: Option<String>,
}

fn hmac(key: &[u8], msg: &[u8]) -> String {
    let mut k = if key.len() > 64 {
        Sha256::digest(key).to_vec()
    } else {
        key.to_vec()
    };
    k.resize(64, 0);
    let mut inner = Sha256::new();
    inner.update(k.iter().map(|b| b ^ 0x36).collect::<Vec<_>>());
    inner.update(msg);
    let mut outer = Sha256::new();
    outer.update(k.iter().map(|b| b ^ 0x5c).collect::<Vec<_>>());
    outer.update(inner.finalize());
    hex::encode(outer.finalize())
}

impl Certificate {
    fn canonical(&self) -> Vec<u8> {
        let mut c = self.clone();
        c.content_sha256.clear();
        c.hmac_sha256 = None;
        serde_json::to_vec(&c).expect("serialisable")
    }

    pub fn new(dev: &DeviceInfo, r: &WipeReport, hmac_key: Option<&[u8]>) -> Certificate {
        let mut c = Certificate {
            tool: "VoidForge".into(),
            tool_version: crate::VERSION.into(),
            issued_unix_ms: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0),
            device_id: dev.id.clone(),
            device_path: dev.path.clone(),
            device_model: dev.model.clone(),
            device_serial: dev.serial.clone(),
            device_size_bytes: dev.size_bytes,
            method: r.method.clone(),
            passes: r.passes,
            status: r.status.clone(),
            dry_run: r.dry_run,
            duration_ms: r.duration_ms,
            avg_mb_per_s: (r.avg_mb_per_s * 10.0).round() / 10.0,
            bytes_written: r.bytes_written,
            verification: r.verification.clone(),
            failed_blocks: r.failed_blocks.len(),
            operator: std::env::var("USER")
                .or_else(|_| std::env::var("USERNAME"))
                .unwrap_or_else(|_| "unknown".into()),
            content_sha256: String::new(),
            hmac_sha256: None,
        };
        let canon = c.canonical();
        c.content_sha256 = hex::encode(Sha256::digest(&canon));
        c.hmac_sha256 = hmac_key.map(|k| hmac(k, &canon));
        c
    }

    /// Checks the self-hash (and the HMAC when a key is given).
    pub fn verify(&self, hmac_key: Option<&[u8]>) -> bool {
        let canon = self.canonical();
        if hex::encode(Sha256::digest(&canon)) != self.content_sha256 {
            return false;
        }
        match (hmac_key, &self.hmac_sha256) {
            (Some(k), Some(h)) => hmac(k, &canon) == *h,
            (Some(_), None) => false,
            _ => true,
        }
    }

    pub fn to_pdf(&self) -> Vec<u8> {
        let ok = matches!(self.status, Status::Completed) && self.verification.ok;
        let mut lines: Vec<(bool, String)> = vec![
            (true, "VOIDFORGE - CERTIFICATE OF DATA ERASURE".into()),
            (false, String::new()),
            (
                false,
                format!(
                    "Result:        {}",
                    if self.dry_run {
                        "SIMULATION (nothing was erased)".into()
                    } else if ok {
                        "ERASED AND VERIFIED".to_string()
                    } else {
                        format!("{:?}", self.status)
                    }
                ),
            ),
            (
                false,
                format!("Device:        {} ({})", self.device_id, self.device_path),
            ),
            (false, format!("Model:         {}", self.device_model)),
            (
                false,
                format!(
                    "Serial:        {}",
                    self.device_serial.clone().unwrap_or_else(|| "n/a".into())
                ),
            ),
            (
                false,
                format!("Capacity:      {} bytes", self.device_size_bytes),
            ),
            (
                false,
                format!("Method:        {} ({} pass(es))", self.method, self.passes),
            ),
            (
                false,
                format!(
                    "Duration:      {} ms  ({:.1} MB/s avg)",
                    self.duration_ms, self.avg_mb_per_s
                ),
            ),
            (
                false,
                format!(
                    "Verification:  performed={} ok={} checked={} bytes",
                    self.verification.performed,
                    self.verification.ok,
                    self.verification.checked_bytes
                ),
            ),
            (false, format!("Failed blocks: {}", self.failed_blocks)),
            (false, format!("Operator:      {}", self.operator)),
            (
                false,
                format!("Tool version:  {} {}", self.tool, self.tool_version),
            ),
            (
                false,
                format!("Issued (unix): {}", self.issued_unix_ms / 1000),
            ),
            (false, String::new()),
            (false, "Final content SHA-256:".into()),
            (
                false,
                self.verification
                    .final_sha256
                    .clone()
                    .unwrap_or_else(|| "n/a".into()),
            ),
            (false, "Certificate SHA-256:".into()),
            (false, self.content_sha256.clone()),
        ];
        if let Some(h) = &self.hmac_sha256 {
            lines.push((false, "HMAC-SHA256:".into()));
            lines.push((false, h.clone()));
        }
        let esc = |s: &str| {
            s.chars()
                .map(|c| {
                    if c.is_ascii() && !c.is_control() {
                        c
                    } else {
                        '?'
                    }
                })
                .collect::<String>()
                .replace('\\', "\\\\")
                .replace('(', "\\(")
                .replace(')', "\\)")
        };
        let mut stream = String::from("BT\n");
        let mut y = 790;
        for (big, l) in &lines {
            stream += &format!(
                "{} Tf 1 0 0 1 50 {y} Tm ({}) Tj\n",
                if *big { "/F2 15" } else { "/F1 10" },
                esc(l)
            );
            y -= if *big { 28 } else { 16 };
        }
        stream += "ET\n";
        let objs = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents 4 0 R /Resources << /Font << /F1 5 0 R /F2 6 0 R >> >> >>".to_string(),
            format!("<< /Length {} >>\nstream\n{}endstream", stream.len(), stream),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Courier >>".to_string(),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold >>".to_string(),
        ];
        let mut out = b"%PDF-1.4\n".to_vec();
        let mut offs = vec![];
        for (i, o) in objs.iter().enumerate() {
            offs.push(out.len());
            out.extend(format!("{} 0 obj\n{}\nendobj\n", i + 1, o).into_bytes());
        }
        let xref = out.len();
        out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).into_bytes());
        for o in offs {
            out.extend(format!("{o:010} 00000 n \n").into_bytes());
        }
        out.extend(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
                objs.len() + 1
            )
            .into_bytes(),
        );
        out
    }
}
