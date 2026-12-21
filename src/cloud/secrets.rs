//! Provider API keys, kept out of `settings.json` and `hex settings`.
//!
//! Hex's own settings file is world-readable on Unix and `hex settings`
//! prints every value, so a provider key never goes there. Keys live in
//! `<Application Support>/providers.json` written owner-only (0600 on Unix)
//! through [`crate::durable::write_private`]; environment variables are a
//! fallback for shells, CI, and people who keep secrets in a password manager.
//! A key saved in Settings wins over the environment so the window's field
//! always means what it says.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use color_eyre::eyre::{Result, WrapErr, eyre};
use serde::{Deserialize, Serialize};

use super::catalog::{ProviderId, provider_info};

/// `providers.json` contents. Unknown fields and unknown providers are
/// ignored so a newer build's key file still opens in an older one.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
struct KeyFile {
    #[serde(default = "version")]
    version: u32,
    #[serde(default)]
    keys: BTreeMap<String, String>,
}

fn version() -> u32 {
    1
}

/// Where the private key file lives.
pub(crate) fn path() -> Result<PathBuf> {
    Ok(crate::app_paths::support_dir()?.join("providers.json"))
}

/// The key for `provider`: the saved private file first, then the
/// provider's environment variables. Empty or whitespace values count as
/// unset.
pub(crate) fn key(provider: ProviderId) -> Option<String> {
    let saved = path().ok().and_then(|path| read_keys(&path).ok());
    let env = |name: &str| std::env::var(name).ok();
    key_from(provider, saved.as_ref(), env)
}

fn key_from(
    provider: ProviderId,
    saved: Option<&BTreeMap<String, String>>,
    get_env: impl Fn(&str) -> Option<String>,
) -> Option<String> {
    if let Some(value) = saved.and_then(|keys| keys.get(provider.as_str()))
        && !value.trim().is_empty()
    {
        return Some(value.trim().to_owned());
    }
    let info = provider_info(provider);
    let mut names: Vec<String> = info.key_env.iter().map(|name| (*name).to_owned()).collect();
    let own = format!(
        "HEXTERNAL_{}_API_KEY",
        provider.as_str().to_ascii_uppercase()
    );
    names.push(own);
    names
        .into_iter()
        .filter_map(|name| get_env(&name))
        .map(|value| value.trim().to_owned())
        .find(|value| !value.is_empty())
}

/// Whether `provider` has a key, from either source.
pub(crate) fn has_key(provider: ProviderId) -> bool {
    key(provider).is_some()
}

/// Saves `key` for `provider`, replacing any previous one. A blank key
/// removes it instead.
pub(crate) fn set_key(provider: ProviderId, key: &str) -> Result<()> {
    let path = path()?;
    let mut keys = read_keys(&path).unwrap_or_default();
    let key = key.trim();
    if key.is_empty() {
        keys.remove(provider.as_str());
    } else {
        keys.insert(provider.as_str().to_owned(), key.to_owned());
    }
    write_keys(&path, &keys)
}

/// Forgets the saved key for `provider`. Environment fallbacks still apply.
pub(crate) fn remove_key(provider: ProviderId) -> Result<()> {
    set_key(provider, "")
}

/// Whether a key is saved in the private file (not merely in the environment).
pub(crate) fn saved_key(provider: ProviderId) -> Option<String> {
    read_keys(&path().ok()?)
        .ok()?
        .get(provider.as_str())
        .map(|key| key.trim().to_owned())
        .filter(|key| !key.is_empty())
}

/// The environment variables that can supply `provider`'s key.
pub(crate) fn env_vars(provider: ProviderId) -> Vec<String> {
    let mut names: Vec<String> = provider_info(provider)
        .key_env
        .iter()
        .map(|name| (*name).to_owned())
        .collect();
    names.push(format!(
        "HEXTERNAL_{}_API_KEY",
        provider.as_str().to_ascii_uppercase()
    ));
    names
}

fn read_keys(path: &Path) -> Result<BTreeMap<String, String>> {
    match std::fs::read(path) {
        Ok(bytes) => {
            let file: KeyFile = serde_json::from_slice(&bytes)
                .wrap_err("providers.json isn't valid JSON for Hexternal's provider keys")?;
            Ok(file
                .keys
                .into_iter()
                .filter(|(_, value)| !value.trim().is_empty())
                .collect())
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
        Err(error) => Err(error).wrap_err("could not read providers.json"),
    }
}

fn write_keys(path: &Path, keys: &BTreeMap<String, String>) -> Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| eyre!("providers.json has no parent folder"))?;
    crate::app_paths::create_private_dir(parent)
        .wrap_err("could not create the folder for Hexternal's provider keys")?;
    let file = KeyFile {
        version: 1,
        keys: keys.clone(),
    };
    let bytes = serde_json::to_vec_pretty(&file)?;
    crate::durable::write_private(path, &bytes).wrap_err("could not save providers.json")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(label: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "hexternal-secrets-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ))
    }

    #[test]
    fn a_saved_key_wins_over_the_environment() {
        let saved = BTreeMap::from([("openai".to_owned(), " saved ".to_owned())]);
        let key = key_from(ProviderId::OpenAi, Some(&saved), |name| {
            (name == "OPENAI_API_KEY").then(|| "env".to_owned())
        });
        assert_eq!(key.as_deref(), Some("saved"));
    }

    #[test]
    fn the_environment_is_used_when_no_key_is_saved() {
        let key = key_from(ProviderId::OpenAi, None, |name| {
            (name == "OPENAI_API_KEY").then(|| " env-key ".to_owned())
        });
        assert_eq!(key.as_deref(), Some("env-key"));
        assert_eq!(key_from(ProviderId::OpenAi, None, |_| None), None);
        // Blank values are unset, not a key.
        assert_eq!(
            key_from(ProviderId::OpenAi, None, |_| Some("  ".to_owned())),
            None
        );
    }

    #[test]
    fn a_provider_without_a_saved_key_can_still_use_its_own_env_var() {
        let key = key_from(ProviderId::Gemini, None, |name| {
            (name == "HEXTERNAL_GEMINI_API_KEY").then(|| "own".to_owned())
        });
        assert_eq!(key.as_deref(), Some("own"));
    }

    #[test]
    fn keys_round_trip_owner_only() {
        let path = temp_path("roundtrip");
        let keys = BTreeMap::from([
            ("openai".to_owned(), "sk-test".to_owned()),
            ("groq".to_owned(), "gsk-test".to_owned()),
        ]);
        write_keys(&path, &keys).unwrap();
        assert_eq!(read_keys(&path).unwrap(), keys);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "provider keys must stay owner-only");
        }
        // Blank values are ignored when read back.
        let mut blank = keys.clone();
        blank.insert("gemini".to_owned(), "   ".to_owned());
        write_keys(&path, &blank).unwrap();
        assert!(!read_keys(&path).unwrap().contains_key("gemini"));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_missing_file_reads_as_no_keys() {
        assert!(read_keys(&temp_path("missing")).unwrap().is_empty());
    }

    #[test]
    fn provider_env_vars_include_the_common_names() {
        assert!(env_vars(ProviderId::OpenAi).contains(&"OPENAI_API_KEY".to_owned()));
        assert!(env_vars(ProviderId::Gemini).contains(&"GEMINI_API_KEY".to_owned()));
        assert!(env_vars(ProviderId::Gemini).contains(&"GOOGLE_API_KEY".to_owned()));
    }
}
