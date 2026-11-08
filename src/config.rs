use anyhow::{Context, Result, ensure};
use std::{
    fs::{self, File, OpenOptions},
    io::Read,
    path::{Path, PathBuf},
};
use url::Url;

pub struct State {
    pub root: PathBuf,
}

impl State {
    pub fn open() -> Result<Self> {
        let base = std::env::var_os("LOCALAPPDATA")
            .context("Kailangan ang LOCALAPPDATA; Windows ang supported live platform.")?;
        let state = Self {
            root: PathBuf::from(base).join("MessengerTasks"),
        };
        fs::create_dir_all(&state.root).context("Hindi magawa ang local state directory.")?;
        Ok(state)
    }

    pub fn lock(&self) -> Result<Lock> {
        let path = self.root.join("session.lock");
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .context("May active session o stale session.lock. Tingnan ang recovery sa README.")?;
        Ok(Lock(path))
    }

    pub fn load(&self) -> Result<Vec<String>> {
        let path = self.root.join("chats.json");
        if !path.exists() {
            return Ok(vec![]);
        }
        let bytes = read_bounded(&path, 65_536)?;
        let chats: Vec<String> =
            serde_json::from_slice(&bytes).map_err(|_| anyhow::anyhow!("Invalid chats.json."))?;
        ensure!(chats.len() <= 50, "Sobra sa 50 ang allowed chats.");
        chats.iter().map(|chat| canonical_thread(chat)).collect()
    }

    pub fn save(&self, chats: &[String]) -> Result<()> {
        let path = self.root.join("chats.json");
        fs::write(path, serde_json::to_vec_pretty(chats)?).context("Hindi ma-save ang allowlist.")
    }
}

pub struct Lock(PathBuf);

impl Drop for Lock {
    fn drop(&mut self) {
        if fs::remove_file(&self.0).is_err() {
            crate::events::emit("session.lock_cleanup", "failure");
        }
    }
}

pub fn read_bounded(path: &Path, maximum: u64) -> Result<Vec<u8>> {
    let file = File::open(path).context("Hindi mabuksan ang input file.")?;
    let mut bytes = vec![];
    file.take(maximum + 1)
        .read_to_end(&mut bytes)
        .context("Hindi mabasa ang input file.")?;
    ensure!(bytes.len() as u64 <= maximum, "Lampas sa input size limit.");
    Ok(bytes)
}

pub fn canonical_thread(input: &str) -> Result<String> {
    let url = Url::parse(input).map_err(|_| anyhow::anyhow!("Invalid thread URL."))?;
    ensure!(
        url.scheme() == "https"
            && url.username().is_empty()
            && url.password().is_none()
            && url.port().is_none()
            && url.query().is_none()
            && url.fragment().is_none(),
        "HTTPS thread URL lang, walang credentials, port, query, o fragment."
    );
    let prefix = match url.host_str() {
        Some("www.messenger.com" | "messenger.com") => "/t/",
        Some("www.facebook.com" | "facebook.com") => "/messages/t/",
        _ => anyhow::bail!("Messenger o Facebook thread URL lang ang allowed."),
    };
    let id = url.path().strip_prefix(prefix).unwrap_or("");
    ensure!(
        !id.is_empty()
            && id.len() <= 128
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'),
        "Kailangan ang exact thread URL na may valid chat ID."
    );
    Ok(format!("https://www.facebook.com/messages/t/{id}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonicalizes_supported_hosts() {
        assert_eq!(
            canonical_thread("https://messenger.com/t/123").unwrap(),
            "https://www.facebook.com/messages/t/123"
        );
    }

    #[test]
    fn rejects_untrusted_and_ambiguous_urls() {
        for url in [
            "http://messenger.com/t/1",
            "https://messenger.com.evil/t/1",
            "https://user@messenger.com/t/1",
            "https://messenger.com/t/1?x=2",
            "https://messenger.com/t/1#x",
            "https://messenger.com/t/../settings",
            "https://messenger.com/t/a%2fb",
            "https://facebook.com/messages/t/",
            "https://messenger.com/t/1/extra",
        ] {
            assert!(canonical_thread(url).is_err(), "accepted {url}");
        }
    }

    #[test]
    fn state_roundtrip_and_exclusive_lock() {
        let dir = tempfile::tempdir().unwrap();
        let state = State {
            root: dir.path().to_owned(),
        };
        assert!(state.load().unwrap().is_empty());
        let lock = state.lock().unwrap();
        assert!(state.lock().is_err());
        state.save(&["https://messenger.com/t/123".into()]).unwrap();
        assert_eq!(state.load().unwrap().len(), 1);
        drop(lock);
        assert!(state.lock().is_ok());
    }

    #[test]
    fn input_size_is_bounded() {
        let file = tempfile::NamedTempFile::new().unwrap();
        fs::write(file.path(), "12345").unwrap();
        assert!(read_bounded(file.path(), 4).is_err());
        assert_eq!(read_bounded(file.path(), 5).unwrap().len(), 5);
    }
}
