//! Network-independent Stable release policy and signed package verification.
use crate::semver::Version;
use ed25519_dalek::{Signature, VerifyingKey};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
const KEY: &str = include_str!("../assets/update-public.txt");
pub const LATEST: &str = "https://api.github.com/repos/hector-geek/HecLoop/releases/latest";
pub const MAX_EXE: usize = 32 * 1024 * 1024;
pub const MAX_JSON: usize = 4096;
pub const MAX_API: usize = 1024 * 1024;
pub const EXE: &str = "HecLoop.exe";
pub const MANIFEST: &str = "update.json";
pub const SIGNATURE: &str = "update.json.sig";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Offline,
    Source,
    Rate,
    RetryAfter(u64),
    Invalid,
    Untrusted,
    Signature,
    Integrity,
    Storage,
    Busy,
    Rollback,
    Cancelled,
}
pub type Result<T> = std::result::Result<T, Error>;

pub fn version(raw: &str) -> Result<Version> {
    raw.parse::<Version>()
        .ok()
        .filter(|v| v.major.max(v.minor).max(v.patch) <= 65535)
        .ok_or(Error::Invalid)
}
pub fn url(v: Version, name: &str) -> String {
    format!(
        "{}/releases/download/v{v}/{name}",
        env!("CARGO_PKG_REPOSITORY")
    )
}
pub fn latest(bytes: &[u8]) -> Result<Option<Version>> {
    if bytes.len() > MAX_API {
        return Err(Error::Invalid);
    }
    let doc: Value = serde_json::from_slice(bytes).map_err(|_| Error::Invalid)?;
    if doc["draft"] != false
        || doc["prerelease"] != false
        || doc["published_at"].as_str().is_none_or(|s| s.is_empty())
    {
        return Err(Error::Invalid);
    }
    let v = version(
        doc["tag_name"]
            .as_str()
            .and_then(|s| s.strip_prefix('v'))
            .ok_or(Error::Invalid)?,
    )?;
    if v <= version(CURRENT)? {
        return Ok(None);
    }
    let assets = doc["assets"].as_array().ok_or(Error::Invalid)?;
    for name in [MANIFEST, SIGNATURE, EXE] {
        let mut found = assets.iter().filter(|a| a["name"] == name);
        let a = found.next().ok_or(Error::Invalid)?;
        if found.next().is_some()
            || a["state"] != "uploaded"
            || a["browser_download_url"] != url(v, name)
        {
            return Err(Error::Invalid);
        }
    }
    Ok(Some(v))
}

pub fn status(code: u32) -> Result<bool> {
    match code {
        200 => Ok(false),
        301 | 302 | 303 | 307 | 308 => Ok(true),
        403 | 429 => Err(Error::Rate),
        404 => Err(Error::Source),
        _ => Err(Error::Offline),
    }
}
pub fn destination(address: &str, redirect: bool) -> Result<(&str, &str)> {
    let (host, path) = address
        .strip_prefix("https://")
        .and_then(|u| u.split_once('/'))
        .ok_or(Error::Invalid)?;
    if address.len() > 8192
        || !address
            .bytes()
            .all(|b| b.is_ascii_graphic() && b != b'\\' && b != b'#')
        || path.is_empty()
    {
        return Err(Error::Invalid);
    }
    let download = host == "github.com"
        && path.starts_with("hector-geek/HecLoop/releases/download/")
        && !path.contains("..");
    let valid = if redirect {
        download
            || matches!(
                host,
                "release-assets.githubusercontent.com" | "objects.githubusercontent.com"
            )
    } else {
        address == LATEST || download
    };
    valid.then_some((host, path)).ok_or(Error::Invalid)
}
pub fn digest(data: &[u8]) -> String {
    use std::fmt::Write;
    let mut hex = String::with_capacity(64);
    for byte in Sha256::digest(data) {
        write!(hex, "{byte:02x}").expect("writing to String");
    }
    hex
}
fn trusted_key() -> Result<VerifyingKey> {
    let s = KEY.trim_end_matches(['\r', '\n']);
    if s.len() != 64 || !s.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(Error::Untrusted);
    }
    let mut raw = [0; 32];
    for (i, b) in raw.iter_mut().enumerate() {
        *b = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).map_err(|_| Error::Untrusted)?;
    }
    VerifyingKey::from_bytes(&raw)
        .ok()
        .filter(|k| !k.is_weak())
        .ok_or(Error::Untrusted)
}
#[derive(Debug)]
pub struct Manifest {
    pub version: Version,
    pub size: usize,
    hash: String,
}
impl Manifest {
    pub fn verify(raw: &[u8], sig: &[u8], expected: Option<Version>) -> Result<Self> {
        Self::verify_with(raw, sig, expected, &trusted_key()?)
    }
    fn verify_with(
        raw: &[u8],
        sig: &[u8],
        expected: Option<Version>,
        key: &VerifyingKey,
    ) -> Result<Self> {
        if raw.len() > MAX_JSON {
            return Err(Error::Invalid);
        }
        let sig = Signature::from_slice(sig).map_err(|_| Error::Signature)?;
        key.verify_strict(raw, &sig).map_err(|_| Error::Signature)?;
        let doc: Value = serde_json::from_slice(raw).map_err(|_| Error::Invalid)?;
        let v = version(doc["version"].as_str().ok_or(Error::Invalid)?)?;
        let size = doc["size"]
            .as_u64()
            .filter(|n| (512..=MAX_EXE as u64).contains(n))
            .ok_or(Error::Invalid)? as usize;
        let hash = doc["sha256"]
            .as_str()
            .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
            .ok_or(Error::Invalid)?;
        let canonical = json!({"product":"HecLoop","platform":"windows-x64","file":EXE,"version":v.to_string(),"size":size,"sha256":hash});
        if v <= version(CURRENT)?
            || expected.is_some_and(|x| x != v)
            || raw != format!("{canonical}\n").as_bytes()
        {
            return Err(Error::Invalid);
        }
        Ok(Self {
            version: v,
            size,
            hash: hash.into(),
        })
    }
    pub fn check_exe(&self, bytes: &[u8]) -> Result<()> {
        if self.size != bytes.len()
            || self.hash != digest(bytes)
            || !windows_gui(bytes, self.version)
        {
            return Err(Error::Integrity);
        }
        Ok(())
    }
}
fn windows_gui(b: &[u8], v: Version) -> bool {
    if b.len() < 512 || !b.starts_with(b"MZ") {
        return false;
    }
    let p = u32::from_le_bytes(b[60..64].try_into().unwrap()) as usize;
    let Some(h) = b.get(p..).filter(|h| h.len() >= 94) else {
        return false;
    };
    if !h.starts_with(b"PE\0\0\x64\x86")
        || h[22] & 2 == 0
        || h[23] & 32 != 0
        || h[24..26] != [11, 2]
        || h[92..94] != [2, 0]
    {
        return false;
    }
    let mut fixed = vec![0xbd, 0x04, 0xef, 0xfe, 0, 0, 1, 0];
    for x in [v.minor, v.major, 0, v.patch].repeat(2) {
        fixed.extend((x as u16).to_le_bytes());
    }
    let name: Vec<u8> = format!("{EXE}\0")
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    b.windows(fixed.len()).any(|a| a == fixed) && b.windows(name.len()).any(|a| a == name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    #[test]
    fn api_and_transport() {
        let v = version("10.2.3").unwrap();
        let assets = [EXE, MANIFEST, SIGNATURE]
            .map(|n| json!({"name":n,"state":"uploaded","browser_download_url":url(v,n)}));
        let mut a = json!({"tag_name":"v10.2.3","published_at":"2026-01-01","draft":false,"prerelease":false,"assets":assets});
        let read = |d: &Value| latest(d.to_string().as_bytes());
        assert_eq!(read(&a), Ok(Some(v)));
        for key in ["draft", "prerelease"] {
            a[key] = true.into();
            assert!(read(&a).is_err());
            a[key] = false.into();
        }
        for tag in [
            "10.2.3",
            "v01.1.2",
            "v4.0.0-rc",
            "v4.0.0-beta.1",
            "v3.1.1+dev",
            "v65536.0.0",
        ] {
            a["tag_name"] = tag.into();
            assert!(read(&a).is_err());
        }
        for tag in ["v1.2.3", &format!("v{CURRENT}")] {
            a["tag_name"] = tag.into();
            assert_eq!(read(&a), Ok(None));
        }
        a["tag_name"] = "v10.2.3".into();
        a["assets"][0]["browser_download_url"] = "https://example.invalid/".into();
        assert!(read(&a).is_err());
        assert_eq!(status(404), Err(Error::Source));
        assert_eq!(status(429), Err(Error::Rate));
        assert_eq!(status(503), Err(Error::Offline));
        for address in [
            "http://github.com/hector-geek/HecLoop/releases/download/v3.1.1/HecLoop.exe",
            concat!("https://", "github.com@", "evil.invalid/x"),
            "https://release-assets.githubusercontent.com.evil.invalid/x",
            "https://api.github.com/x",
            concat!("https://", "github.com:8443/x"),
        ] {
            assert!(destination(address, true).is_err());
        }
        assert!(destination("https://release-assets.githubusercontent.com/d?x=3", true).is_ok());
    }
    #[test]
    fn signed_pe_requires_exact_bytes_architecture_and_newer_version() {
        let sk = SigningKey::from_bytes(&[17; 32]);
        let key = sk.verifying_key();
        let mut pe = vec![0; 1024];
        pe[..2].copy_from_slice(b"MZ");
        pe[60] = 128;
        pe[128..134].copy_from_slice(b"PE\0\0\x64\x86");
        pe[150] = 2;
        pe[152..154].copy_from_slice(&[11, 2]);
        pe[220] = 2;
        let mut fields = vec![0xbd, 4, 0xef, 0xfe, 0, 0, 1, 0];
        for n in [0u16, 10, 0, 1].repeat(2) {
            fields.extend(n.to_le_bytes());
        }
        fields.extend(format!("{EXE}\0").encode_utf16().flat_map(u16::to_le_bytes));
        pe[256..256 + fields.len()].copy_from_slice(&fields);
        let sign = |image: &[u8], v: &str| {
            let doc = json!({"file":EXE,"product":"HecLoop","version":v,"sha256":digest(image),"platform":"windows-x64","size":image.len()});
            let bytes = format!("{doc}\n");
            let raw = bytes.as_bytes();
            assert!(Manifest::verify_with(raw, &[], None, &key).is_err());
            Manifest::verify_with(raw, &sk.sign(raw).to_bytes(), None, &key)
        };
        let m = sign(&pe, "10.0.1").unwrap();
        assert_eq!(m.check_exe(&pe), Ok(()));
        assert!(sign(&pe, CURRENT).is_err());
        assert!(sign(&pe, "1.0.0").is_err());
        assert!(m.check_exe(&pe[..1000]).is_err());
        pe[900] ^= 1;
        assert!(m.check_exe(&pe).is_err());
        pe[132] = 0x4c;
        assert!(sign(&pe, "10.0.1").unwrap().check_exe(&pe).is_err());
    }
    #[test]
    fn signed_metadata() {
        let sk = SigningKey::from_bytes(&[17; 32]);
        let key = sk.verifying_key();
        assert_ne!(trusted_key().unwrap(), key);
        let payload = vec![0u8; 1024];
        let mut doc = json!({"product":"HecLoop","platform":"windows-x64","file":EXE,"version":"10.2.3","size":1024,"sha256":digest(&payload)});
        let raw = format!("{doc}\n").into_bytes();
        let signature = sk.sign(&raw).to_bytes();
        assert!(matches!(
            Manifest::verify(&raw, &signature, None),
            Err(Error::Signature)
        ));
        let mut altered = raw.clone();
        altered[1] ^= 1;
        assert!(matches!(
            Manifest::verify_with(&altered, &signature, None, &key),
            Err(Error::Signature)
        ));
        let m = Manifest::verify_with(&raw, &signature, None, &key).unwrap();
        assert_eq!(m.check_exe(&payload), Err(Error::Integrity));
        assert!(
            Manifest::verify_with(&raw, &signature, Some(version("10.2.4").unwrap()), &key)
                .is_err()
        );
        assert!(Manifest::verify_with(&raw, &[0; 64], None, &key).is_err());
        for field in ["file", "platform", "version", "product", "sha256", "size"] {
            let saved = doc[field].clone();
            doc[field] = "0.1.1".into();
            let raw = format!("{doc}\n").into_bytes();
            assert!(Manifest::verify_with(&raw, &sk.sign(&raw).to_bytes(), None, &key).is_err());
            doc[field] = saved;
        }
    }
}
