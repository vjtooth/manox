//! API keys in the OS keychain (service `manox`). Values go in over IPC and never come back out;
//! only the core reads them (`get`) to open its own connections.

use keyring::{Entry, Error};
use serde::Serialize;

pub const SERVICE: &str = "manox";

/// The only key names that may cross IPC, mapped to their keychain accounts.
const ACCOUNTS: [(&str, &str); 2] = [
    ("gemini", "gemini_api_key"),
    ("openrouter", "openrouter_api_key"),
];

/// Error codes sent to the UI; the UI maps them to localised text.
#[derive(Debug, PartialEq, Eq)]
pub enum SecretError {
    UnknownName,
    EmptyValue,
    Keychain,
}

impl SecretError {
    pub fn code(&self) -> &'static str {
        match self {
            SecretError::UnknownName => "unknown_name",
            SecretError::EmptyValue => "empty_value",
            SecretError::Keychain => "keychain",
        }
    }
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct SecretStatus {
    pub gemini: bool,
    pub openrouter: bool,
}

pub struct Secrets {
    // Same order as ACCOUNTS. Entries are kept so the mock backend keeps its state in tests.
    entries: [Entry; 2],
}

impl Secrets {
    /// Entries in the real OS keychain.
    pub fn os() -> Result<Self, SecretError> {
        let entry = |account| Entry::new(SERVICE, account).map_err(|_| SecretError::Keychain);
        Ok(Self {
            entries: [entry(ACCOUNTS[0].1)?, entry(ACCOUNTS[1].1)?],
        })
    }

    fn entry(&self, name: &str) -> Result<&Entry, SecretError> {
        ACCOUNTS
            .iter()
            .position(|(n, _)| *n == name)
            .map(|i| &self.entries[i])
            .ok_or(SecretError::UnknownName)
    }

    fn is_set(entry: &Entry) -> Result<bool, SecretError> {
        // keyring 3 has no portable existence check, so read and drop the value at once.
        // On macOS this read can show a keychain access prompt for an unsigned or rebuilt app.
        match entry.get_password() {
            Ok(value) => {
                drop(value);
                Ok(true)
            }
            // A stored value that is not UTF-8 still means the key is set.
            Err(Error::BadEncoding(bytes)) => {
                drop(bytes);
                Ok(true)
            }
            Err(Error::NoEntry) => Ok(false),
            Err(_) => Err(SecretError::Keychain),
        }
    }

    pub fn has(&self, name: &str) -> Result<bool, SecretError> {
        Self::is_set(self.entry(name)?)
    }

    /// The key value, for the core's own use (the talker connection). Never send it over IPC or log it.
    pub fn get(&self, name: &str) -> Result<Option<String>, SecretError> {
        match self.entry(name)?.get_password() {
            Ok(value) => Ok(Some(value)),
            Err(Error::NoEntry) => Ok(None),
            Err(_) => Err(SecretError::Keychain),
        }
    }

    pub fn status(&self) -> Result<SecretStatus, SecretError> {
        Ok(SecretStatus {
            gemini: self.has("gemini")?,
            openrouter: self.has("openrouter")?,
        })
    }

    pub fn set(&self, name: &str, value: &str) -> Result<(), SecretError> {
        let entry = self.entry(name)?;
        let value = value.trim();
        if value.is_empty() {
            return Err(SecretError::EmptyValue);
        }
        entry.set_password(value).map_err(|_| SecretError::Keychain)
    }

    pub fn delete(&self, name: &str) -> Result<(), SecretError> {
        match self.entry(name)?.delete_credential() {
            Ok(()) | Err(Error::NoEntry) => Ok(()),
            Err(_) => Err(SecretError::Keychain),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use keyring::mock::MockCredential;

    fn mock() -> Secrets {
        let entry = || Entry::new_with_credential(Box::new(MockCredential::default()));
        Secrets {
            entries: [entry(), entry()],
        }
    }

    fn fail_next(s: &Secrets, name: &str) {
        let cred = s.entry(name).unwrap().get_credential();
        let cred = cred.downcast_ref::<MockCredential>().unwrap();
        cred.set_error(Error::PlatformFailure("locked".into()));
    }

    #[test]
    fn secrets_set_then_status() {
        let s = mock();
        assert_eq!(
            s.status().unwrap(),
            SecretStatus {
                gemini: false,
                openrouter: false
            }
        );
        s.set("gemini", "  g-key \n").unwrap();
        assert_eq!(
            s.status().unwrap(),
            SecretStatus {
                gemini: true,
                openrouter: false
            }
        );
        assert_eq!(s.entry("gemini").unwrap().get_password().unwrap(), "g-key");
        assert_eq!(s.get("gemini").unwrap().as_deref(), Some("g-key"));
        assert_eq!(s.get("openrouter").unwrap(), None);
    }

    #[test]
    fn secrets_replace() {
        let s = mock();
        s.set("openrouter", "old").unwrap();
        s.set("openrouter", "new").unwrap();
        assert_eq!(
            s.entry("openrouter").unwrap().get_password().unwrap(),
            "new"
        );
    }

    #[test]
    fn secrets_delete() {
        let s = mock();
        s.set("openrouter", "k").unwrap();
        s.delete("openrouter").unwrap();
        assert!(!s.has("openrouter").unwrap());
        // Deleting a missing key is not an error.
        s.delete("openrouter").unwrap();
    }

    #[test]
    fn secrets_unknown_name_rejected() {
        let s = mock();
        assert_eq!(s.set("aws", "k"), Err(SecretError::UnknownName));
        assert_eq!(s.delete("gemini_api_key"), Err(SecretError::UnknownName));
        assert_eq!(s.has(""), Err(SecretError::UnknownName));
    }

    #[test]
    fn secrets_empty_value_rejected() {
        let s = mock();
        assert_eq!(s.set("gemini", "   "), Err(SecretError::EmptyValue));
        assert!(!s.has("gemini").unwrap());
    }

    #[test]
    fn secrets_bad_encoding_counts_as_set() {
        let s = mock();
        let cred = s.entry("gemini").unwrap().get_credential();
        let cred = cred.downcast_ref::<MockCredential>().unwrap();
        cred.set_error(Error::BadEncoding(vec![0xff, 0xfe]));
        assert!(s.has("gemini").unwrap());
    }

    #[test]
    fn secrets_backend_error_reported() {
        let s = mock();
        fail_next(&s, "gemini");
        assert_eq!(s.set("gemini", "k"), Err(SecretError::Keychain));
        assert!(!s.has("gemini").unwrap());
        fail_next(&s, "gemini");
        assert_eq!(s.status(), Err(SecretError::Keychain));
        s.set("gemini", "k").unwrap();
        fail_next(&s, "gemini");
        assert_eq!(s.delete("gemini"), Err(SecretError::Keychain));
    }
}
