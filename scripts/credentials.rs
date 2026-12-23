//! Only credentials explicitly saved by this app under the current login.
//!
//! Windows: Credential Manager (`CredWriteW`/`CredReadW`).
//! Linux uses Secret Service via secret-tool. Only the public SSH fingerprint is
//! kept locally so the UI never has to unlock the keyring to draw a button.
use std::{io, net::Ipv4Addr};
#[cfg(windows)]
use zeroize::Zeroize;
use zeroize::Zeroizing;
pub type Secret = Zeroizing<String>;

pub fn target(user: &str, ip: Ipv4Addr) -> String {
    format!("FrameFingerTuning/SSH/{user}@{ip}:22")
}

#[cfg(windows)]
fn unavailable() -> io::Error {
    io::Error::other("无法访问 Windows 凭据管理器。")
}
#[cfg(unix)]
fn unavailable() -> io::Error {
    io::Error::other("无法访问凭据存储。")
}

pub struct Entry {
    pub fingerprint: String,
    pub password: Secret,
}

// The fingerprint is pinned with this credential. An address change or a host
// key mismatch never sends the saved password to another endpoint.

#[cfg(windows)]
mod win {
    use super::*;
    use std::ptr;
    use windows_sys::Win32::Security::Credentials::*;
    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }
    pub fn save(name: &str, user: &str, fingerprint: &str, pw: &str) -> io::Result<()> {
        let mut target = wide(name);
        let mut user = wide(user);
        let mut data = Zeroizing::new(Vec::new());
        data.extend_from_slice(fingerprint.as_bytes());
        data.push(0);
        data.extend_from_slice(pw.as_bytes());
        if data.len() > 2560 || pw.is_empty() || pw.contains('\0') {
            return Err(unavailable());
        }
        let cred = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: target.as_mut_ptr(),
            UserName: user.as_mut_ptr(),
            CredentialBlobSize: data.len() as u32,
            CredentialBlob: data.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            ..Default::default()
        };
        if unsafe { CredWriteW(&cred, 0) } == 0 {
            return Err(unavailable());
        }
        Ok(())
    }
    fn read<T>(name: &str, parse: impl FnOnce(&[u8]) -> io::Result<T>) -> io::Result<Option<T>> {
        let mut c = ptr::null_mut();
        if unsafe { CredReadW(wide(name).as_ptr(), CRED_TYPE_GENERIC, 0, &mut c) } == 0 {
            if io::Error::last_os_error().raw_os_error() == Some(1168) {
                return Ok(None);
            }
            return Err(unavailable());
        }
        if c.is_null() {
            return Err(unavailable());
        }
        unsafe {
            let result = if (*c).CredentialBlob.is_null() || (*c).CredentialBlobSize > 2560 {
                Err(unavailable())
            } else {
                let bytes = std::slice::from_raw_parts_mut(
                    (*c).CredentialBlob,
                    (*c).CredentialBlobSize as usize,
                );
                let v = parse(bytes);
                bytes.zeroize();
                v
            };
            CredFree(c.cast());
            result.map(Some)
        }
    }
    pub fn exists(name: &str) -> bool {
        read(name, |_| Ok(())).ok().flatten().is_some()
    }
    pub fn load(name: &str) -> io::Result<Option<Entry>> {
        read(name, |bytes| {
            let (fp, password) = std::str::from_utf8(bytes)
                .ok()
                .and_then(|s| s.split_once('\0'))
                .ok_or_else(unavailable)?;
            if !fp.starts_with("SHA256:") || password.is_empty() {
                return Err(unavailable());
            }
            Ok(Entry {
                fingerprint: fp.into(),
                password: Zeroizing::new(password.to_owned()),
            })
        })
    }
    pub fn forget(name: &str) -> io::Result<()> {
        if unsafe { CredDeleteW(wide(name).as_ptr(), CRED_TYPE_GENERIC, 0) } == 0
            && io::Error::last_os_error().raw_os_error() != Some(1168)
        {
            return Err(unavailable());
        }
        Ok(())
    }
}

#[cfg(unix)]
mod unix_impl {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::{
        fs,
        io::Write,
        path::PathBuf,
        process::{Command, Stdio},
    };

    fn key(name: &str) -> String {
        format!("{:x}", Sha256::digest(name.as_bytes()))
    }
    fn marker(name: &str) -> io::Result<PathBuf> {
        Ok(crate::pc_dir()?.join("logins").join(key(name)))
    }
    fn command(action: &str, name: &str) -> Command {
        let mut cmd = Command::new("/usr/bin/secret-tool");
        cmd.arg(action);
        if action == "store" {
            cmd.arg("--label=Frame Finger Tuning SSH");
        }
        cmd.args(["application", "frame-finger-tuning", "target", &key(name)])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .stdout(Stdio::null());
        cmd
    }
    fn encode(fp: &str, pw: &str) -> io::Result<Secret> {
        if !fp.starts_with("SHA256:")
            || fp.contains(['\n', '\r', '\0'])
            || pw.is_empty()
            || pw.contains(['\n', '\r', '\0'])
            || fp.len() + pw.len() > 2559
        {
            return Err(unavailable());
        }
        Ok(Zeroizing::new(format!("{fp}\n{pw}")))
    }
    fn decode(data: &[u8]) -> io::Result<Entry> {
        let text = std::str::from_utf8(data).map_err(|_| unavailable())?;
        let (fp, pw) = text
            .strip_suffix('\n')
            .unwrap_or(text)
            .split_once('\n')
            .ok_or_else(unavailable)?;
        encode(fp, pw)?;
        Ok(Entry {
            fingerprint: fp.into(),
            password: Zeroizing::new(pw.to_owned()),
        })
    }
    pub fn save(name: &str, _user: &str, fp: &str, pw: &str) -> io::Result<()> {
        let data = encode(fp, pw)?;
        let path = marker(name)?;
        fs::create_dir_all(path.parent().ok_or_else(unavailable)?)?;
        let mut child = command("store", name).stdin(Stdio::piped()).spawn()?;
        let written = child
            .stdin
            .take()
            .ok_or_else(unavailable)?
            .write_all(data.as_bytes());
        if !child.wait()?.success() || written.is_err() {
            return Err(unavailable());
        }
        fs::write(path, fp)
    }
    // A manually entered password can use the saved public fingerprint even
    // if the keyring is locked. Never discard the pin on a lookup failure.
    pub fn pin(name: &str) -> io::Result<Option<String>> {
        if !exists(name) {
            return Ok(None);
        }
        let fp = fs::read_to_string(marker(name)?)?;
        if !fp.starts_with("SHA256:") || fp.len() > 128 {
            return Err(unavailable());
        }
        Ok(Some(fp))
    }
    pub fn exists(name: &str) -> bool {
        marker(name).is_ok_and(|p| p.is_file())
    }
    pub fn load(name: &str) -> io::Result<Option<Entry>> {
        if !exists(name) {
            return Ok(None);
        }
        let result = command("lookup", name).stdout(Stdio::piped()).output()?;
        let data = Zeroizing::new(result.stdout);
        if !result.status.success() {
            return Err(unavailable());
        }
        let entry = decode(&data)?;
        if pin(name)?.as_deref() != Some(entry.fingerprint.as_str()) {
            return Err(unavailable());
        }
        Ok(Some(entry))
    }
    pub fn forget(name: &str) -> io::Result<()> {
        if !exists(name) {
            return Ok(());
        }
        if !command("clear", name).status()?.success() {
            return Err(unavailable());
        }
        fs::remove_file(marker(name)?)
    }
    #[test]
    fn keyring_entry_roundtrip() {
        let data = encode("SHA256:example", " pass-測試 ").unwrap();
        for line in [data.to_string(), format!("{}\n", data.as_str())] {
            let v = decode(line.as_bytes()).unwrap();
            assert_eq!(v.password.as_str(), " pass-測試 ");
            assert_eq!(v.fingerprint, "SHA256:example");
        }
        assert!(decode(b"no-pin").is_err());
        assert!(encode("SHA256:x", "\n").is_err());
        assert_ne!(key("a"), key("b"));
    }
}

#[cfg(windows)]
pub fn save(name: &str, user: &str, fingerprint: &str, pw: &str) -> io::Result<()> {
    win::save(name, user, fingerprint, pw)
}
#[cfg(windows)]
pub fn exists(name: &str) -> bool {
    win::exists(name)
}
#[cfg(windows)]
pub fn load(name: &str) -> io::Result<Option<Entry>> {
    win::load(name)
}
#[cfg(windows)]
pub fn forget(name: &str) -> io::Result<()> {
    win::forget(name)
}
#[cfg(unix)]
pub use unix_impl::pin;
#[cfg(unix)]
pub fn save(name: &str, user: &str, fingerprint: &str, pw: &str) -> io::Result<()> {
    unix_impl::save(name, user, fingerprint, pw)
}
#[cfg(unix)]
pub fn exists(name: &str) -> bool {
    unix_impl::exists(name)
}
#[cfg(unix)]
pub fn load(name: &str) -> io::Result<Option<Entry>> {
    unix_impl::load(name)
}
#[cfg(unix)]
pub fn forget(name: &str) -> io::Result<()> {
    unix_impl::forget(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[cfg_attr(unix, ignore = "Requires a disposable desktop keyring")]
    fn store_and_forget() {
        let name = format!(
            "FrameFingerTuning/DisposableTest/{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        assert!(!exists(&name));
        save(&name, "test", "SHA256:sample", "example-only-測試").unwrap();
        let entry = load(&name).unwrap().unwrap();
        forget(&name).unwrap();
        assert_eq!(entry.fingerprint, "SHA256:sample");
        assert!(entry.password.as_str() == "example-only-測試");
        assert!(!exists(&name));
    }
    #[test]
    fn identity() {
        let ip = Ipv4Addr::new(10, 0, 0, 2);
        assert_ne!(target("user", ip), target("other", ip));
        assert_ne!(
            target("user", ip),
            target("user", Ipv4Addr::new(10, 0, 0, 3))
        );
    }
}
