use anyhow::{Context, Result};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use rand::{Rng, distributions::Alphanumeric, thread_rng};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;

#[derive(Debug, Serialize, Deserialize)]
struct PersistedState {
    host_id: String,
    secret_key: String,
    enrolled: bool,
    host_name: String,
}

pub struct AgentIdentity {
    state_path: PathBuf,
    code_path: PathBuf,
    state: PersistedState,
    signing_key: SigningKey,
}

impl AgentIdentity {
    pub fn load(data_dir: &Path, host_name: &str) -> Result<Self> {
        fs::create_dir_all(data_dir)
            .with_context(|| format!("create agent data directory {}", data_dir.display()))?;
        let state_path = data_dir.join("agent-state.json");
        let code_path = data_dir.join("enrollment-code.txt");

        let state = if state_path.exists() {
            let raw = fs::read_to_string(&state_path).context("read agent state")?;
            serde_json::from_str::<PersistedState>(&raw).context("parse agent state")?
        } else {
            PersistedState {
                host_id: Uuid::new_v4().to_string(),
                secret_key: URL_SAFE_NO_PAD.encode(thread_rng().r#gen::<[u8; 32]>()),
                enrolled: false,
                host_name: host_name.to_string(),
            }
        };

        let secret = URL_SAFE_NO_PAD
            .decode(&state.secret_key)
            .context("decode persisted signing key")?;
        let secret_bytes: [u8; 32] = secret
            .try_into()
            .map_err(|_| anyhow::anyhow!("signing key has wrong length"))?;
        let signing_key = SigningKey::from_bytes(&secret_bytes);
        let identity = Self {
            state_path,
            code_path,
            state,
            signing_key,
        };
        identity.save()?;
        Ok(identity)
    }

    pub fn host_id(&self) -> &str {
        &self.state.host_id
    }

    pub fn host_name(&self) -> &str {
        &self.state.host_name
    }

    pub fn enrolled(&self) -> bool {
        self.state.enrolled
    }

    pub fn public_key_base64url(&self) -> String {
        URL_SAFE_NO_PAD.encode(VerifyingKey::from(&self.signing_key).to_bytes())
    }

    pub fn sign_base64url(&self, message: &[u8]) -> String {
        let signature: Signature = self.signing_key.sign(message);
        URL_SAFE_NO_PAD.encode(signature.to_bytes())
    }

    pub fn mark_enrolled(&mut self) -> Result<()> {
        self.state.enrolled = true;
        self.save()?;
        if self.code_path.exists() {
            fs::remove_file(&self.code_path).ok();
        }
        Ok(())
    }

    pub fn create_enrollment_code(&self) -> Result<(String, String)> {
        let raw: String = thread_rng()
            .sample_iter(&Alphanumeric)
            .take(8)
            .map(char::from)
            .map(|character| character.to_ascii_uppercase())
            .collect();
        let code = format!("{}-{}", &raw[0..4], &raw[4..8]);
        let normalized: String = code
            .chars()
            .filter(|character| character.is_ascii_alphanumeric())
            .map(|character| character.to_ascii_uppercase())
            .collect();
        let hash = hex::encode(Sha256::digest(normalized.as_bytes()));
        fs::write(&self.code_path, format!("{code}\n"))?;
        Ok((code, hash))
    }

    fn save(&self) -> Result<()> {
        let raw = serde_json::to_string_pretty(&self.state)?;
        fs::write(&self.state_path, raw)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::AgentIdentity;
    use tempfile::tempdir;

    #[test]
    fn identity_persists_host_id_and_signing_key() {
        let directory = tempdir().expect("tempdir");
        let first = AgentIdentity::load(directory.path(), "Test Host").expect("first identity");
        let host_id = first.host_id().to_string();
        let public_key = first.public_key_base64url();
        drop(first);

        let second =
            AgentIdentity::load(directory.path(), "Renamed Host").expect("second identity");
        assert_eq!(second.host_id(), host_id);
        assert_eq!(second.public_key_base64url(), public_key);
        assert!(!second.enrolled());
    }

    #[test]
    fn enrollment_code_is_hashed_and_removed_after_enrollment() {
        let directory = tempdir().expect("tempdir");
        let mut identity = AgentIdentity::load(directory.path(), "Test Host").expect("identity");
        let (code, code_hash) = identity.create_enrollment_code().expect("enrollment code");
        assert_eq!(code.len(), 9);
        assert_eq!(code.chars().nth(4), Some('-'));
        assert_eq!(code_hash.len(), 64);
        assert!(directory.path().join("enrollment-code.txt").exists());

        identity.mark_enrolled().expect("mark enrolled");
        assert!(identity.enrolled());
        assert!(!directory.path().join("enrollment-code.txt").exists());
    }
}
