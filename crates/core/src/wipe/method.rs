//! Wipe methods and their pass sequences.
use super::prng;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PassKind {
    /// Repeating byte pattern (1..=3 bytes), phase-aligned to the absolute disk offset.
    Pattern(Vec<u8>),
    Random,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PassSpec {
    pub kind: PassKind,
    /// Key for `Random` passes (kept in the checkpoint so the pass can be re-generated/verified).
    pub seed: [u8; 32],
}

impl PassSpec {
    pub fn pattern(p: &[u8]) -> Self {
        PassSpec {
            kind: PassKind::Pattern(p.to_vec()),
            seed: [0; 32],
        }
    }
    pub fn random() -> Self {
        PassSpec {
            kind: PassKind::Random,
            seed: prng::random_seed(),
        }
    }
    /// Fills `buf` with this pass' content for absolute disk offset `offset`.
    pub fn fill(&self, offset: u64, buf: &mut [u8]) {
        match &self.kind {
            PassKind::Pattern(p) if p.len() == 1 => buf.fill(p[0]),
            PassKind::Pattern(p) => {
                let l = p.len() as u64;
                for (i, b) in buf.iter_mut().enumerate() {
                    *b = p[((offset + i as u64) % l) as usize];
                }
            }
            PassKind::Random => prng::fill(&self.seed, offset, buf),
        }
    }
    pub fn label(&self) -> String {
        match &self.kind {
            PassKind::Pattern(p) => format!("pattern 0x{}", hex::encode(p)),
            PassKind::Random => "random".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Method {
    Zero,
    One,
    Custom(Vec<u8>),
    Random,
    Dod3,
    DodEce,
    Schneier,
    Gutmann,
    HmgBaseline,
    HmgEnhanced,
    Nist80088Clear,
    /// Quick: first/last 16 MiB zeroed (partition tables, FS signatures).
    Headers,
}

pub const HEADER_BYTES: u64 = 16 << 20;

pub struct MethodInfo {
    pub id: &'static str,
    pub passes: usize,
    pub ssd_suitable: bool,
    pub description: &'static str,
}

const GUTMANN_MID: [&[u8]; 27] = [
    &[0x55],
    &[0xAA],
    &[0x92, 0x49, 0x24],
    &[0x49, 0x24, 0x92],
    &[0x24, 0x92, 0x49],
    &[0x00],
    &[0x11],
    &[0x22],
    &[0x33],
    &[0x44],
    &[0x55],
    &[0x66],
    &[0x77],
    &[0x88],
    &[0x99],
    &[0xAA],
    &[0xBB],
    &[0xCC],
    &[0xDD],
    &[0xEE],
    &[0xFF],
    &[0x92, 0x49, 0x24],
    &[0x49, 0x24, 0x92],
    &[0x24, 0x92, 0x49],
    &[0x6D, 0xB6, 0xDB],
    &[0xB6, 0xDB, 0x6D],
    &[0xDB, 0x6D, 0xB6],
];

impl Method {
    pub fn parse(s: &str) -> Result<Method, String> {
        let l = s.trim().to_ascii_lowercase();
        if let Some(h) = l.strip_prefix("pattern:") {
            let b = hex::decode(h).map_err(|e| format!("bad pattern hex: {e}"))?;
            if b.is_empty() || b.len() > 3 {
                return Err("pattern must be 1 to 3 bytes".into());
            }
            return Ok(Method::Custom(b));
        }
        Ok(match l.as_str() {
            "zero" => Method::Zero,
            "one" => Method::One,
            "random" => Method::Random,
            "dod" | "dod3" => Method::Dod3,
            "dod-ece" | "dodece" => Method::DodEce,
            "schneier" => Method::Schneier,
            "gutmann" => Method::Gutmann,
            "hmg-baseline" => Method::HmgBaseline,
            "hmg-enhanced" | "hmg" => Method::HmgEnhanced,
            "nist-clear" | "nist" => Method::Nist80088Clear,
            "headers" => Method::Headers,
            o => return Err(format!("unknown method '{o}'")),
        })
    }

    /// Concrete pass list; random passes get a fresh seed.
    pub fn passes(&self) -> Vec<PassSpec> {
        use PassSpec as P;
        match self {
            Method::Zero | Method::HmgBaseline | Method::Nist80088Clear | Method::Headers => {
                vec![P::pattern(&[0x00])]
            }
            Method::One => vec![P::pattern(&[0xFF])],
            Method::Custom(p) => vec![P::pattern(p)],
            Method::Random => vec![P::random()],
            Method::Dod3 => vec![P::pattern(&[0x00]), P::pattern(&[0xFF]), P::random()],
            // DoD 5220.22-M ECE: DoD(E) + random + DoD(E)
            Method::DodEce => vec![
                P::pattern(&[0x00]),
                P::pattern(&[0xFF]),
                P::random(),
                P::random(),
                P::pattern(&[0x00]),
                P::pattern(&[0xFF]),
                P::random(),
            ],
            Method::Schneier => vec![
                P::pattern(&[0xFF]),
                P::pattern(&[0x00]),
                P::random(),
                P::random(),
                P::random(),
                P::random(),
                P::random(),
            ],
            Method::HmgEnhanced => vec![P::pattern(&[0x00]), P::pattern(&[0xFF]), P::random()],
            Method::Gutmann => {
                let mut v: Vec<P> = (0..4).map(|_| P::random()).collect();
                v.extend(GUTMANN_MID.iter().map(|p| P::pattern(p)));
                v.extend((0..4).map(|_| P::random()));
                v
            }
        }
    }

    /// Byte regions to overwrite for a device of `size` bytes.
    pub fn regions(&self, size: u64) -> Vec<(u64, u64)> {
        match self {
            Method::Headers if size > 2 * HEADER_BYTES => {
                vec![(0, HEADER_BYTES), (size - HEADER_BYTES, HEADER_BYTES)]
            }
            _ => vec![(0, size)],
        }
    }

    pub fn info(&self) -> MethodInfo {
        let (id, ssd, description) = match self {
            Method::Zero => ("zero", true, "Single pass of 0x00. Enough for modern drives (NIST 800-88 Clear)."),
            Method::One => ("one", true, "Single pass of 0xFF."),
            Method::Custom(_) => ("pattern", true, "Single pass of a custom 1-3 byte pattern."),
            Method::Random => ("random", true, "Single pass of ChaCha20 CSPRNG data."),
            Method::Dod3 => ("dod", false, "DoD 5220.22-M: 0x00, 0xFF, random (3 passes)."),
            Method::DodEce => ("dod-ece", false, "DoD 5220.22-M ECE: 7 passes."),
            Method::Schneier => ("schneier", false, "Schneier: 0xFF, 0x00, 5 random passes."),
            Method::Gutmann => ("gutmann", false, "Gutmann 35 passes; designed for obsolete MFM/RLL drives, overkill today."),
            Method::HmgBaseline => ("hmg-baseline", true, "HMG IS5 baseline: 1 pass of zeros."),
            Method::HmgEnhanced => ("hmg-enhanced", false, "HMG IS5 enhanced: 0x00, 0xFF, random with verification."),
            Method::Nist80088Clear => ("nist-clear", true, "NIST 800-88 Clear: 1 overwrite pass + verification. Sufficient unless the drive leaves the organisation at high sensitivity."),
            Method::Headers => ("headers", true, "Quick: zero the first/last 16 MiB (partition tables, FS signatures). NOT a secure erase."),
        };
        MethodInfo {
            id,
            passes: self.passes().len(),
            ssd_suitable: ssd,
            description,
        }
    }
}
