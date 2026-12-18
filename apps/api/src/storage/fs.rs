use std::{io::ErrorKind, path::PathBuf};

use anyhow::Context;
use async_trait::async_trait;
use axum::body::Bytes;

use super::{ObjectKey, Storage, StorageError};

/// Objects stored as files under a root directory, one file per key. Writes
/// go to a temporary file that is renamed into place, so a reader never sees
/// half a file. [`ObjectKey`] only allows safe path segments, so a key cannot
/// point outside the root.
#[derive(Debug, Clone)]
pub struct FsStorage {
    root: PathBuf,
}

impl FsStorage {
    /// The directory is created on the first write.
    #[must_use]
    pub const fn new(root: PathBuf) -> Self {
        Self { root }
    }

    fn path(&self, key: &ObjectKey) -> PathBuf {
        key.as_str()
            .split('/')
            .fold(self.root.clone(), |path, segment| path.join(segment))
    }
}

#[async_trait]
impl Storage for FsStorage {
    fn backend(&self) -> &'static str {
        "fs"
    }

    async fn put(
        &self,
        key: &ObjectKey,
        bytes: Bytes,
        _content_type: &str,
    ) -> Result<(), StorageError> {
        let path = self.path(key);
        let parent = path
            .parent()
            .context("an object key always has a parent directory")?;
        tokio::fs::create_dir_all(parent)
            .await
            .with_context(|| format!("creating {}", parent.display()))?;

        let mut suffix = [0_u8; 6];
        rand::fill(&mut suffix);
        let temp = path.with_extension(format!("tmp-{}", hex::encode(suffix)));
        tokio::fs::write(&temp, &bytes)
            .await
            .with_context(|| format!("writing {}", temp.display()))?;
        if let Err(error) = tokio::fs::rename(&temp, &path).await {
            let _ = tokio::fs::remove_file(&temp).await;
            return Err(anyhow::Error::from(error)
                .context(format!("moving the upload to {}", path.display()))
                .into());
        }
        Ok(())
    }

    async fn get(&self, key: &ObjectKey) -> Result<Bytes, StorageError> {
        match tokio::fs::read(self.path(key)).await {
            Ok(bytes) => Ok(Bytes::from(bytes)),
            Err(error) if error.kind() == ErrorKind::NotFound => Err(StorageError::NotFound),
            Err(error) => Err(anyhow::Error::from(error)
                .context(format!("reading {key}"))
                .into()),
        }
    }

    async fn delete(&self, key: &ObjectKey) -> Result<(), StorageError> {
        match tokio::fs::remove_file(self.path(key)).await {
            Err(error) if error.kind() != ErrorKind::NotFound => Err(anyhow::Error::from(error)
                .context(format!("deleting {key}"))
                .into()),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn writes_files_under_the_root_and_cleans_up() {
        let mut nonce = [0_u8; 6];
        rand::fill(&mut nonce);
        let root = std::env::temp_dir().join(format!("qa-hub-fs-storage-{}", hex::encode(nonce)));
        let storage = FsStorage::new(root.clone());
        let key = ObjectKey::parse("workspaces/w1/evidence/abc").unwrap();

        storage
            .put(&key, Bytes::from_static(b"first"), "text/plain")
            .await
            .unwrap();
        storage
            .put(&key, Bytes::from_static(b"second"), "text/plain")
            .await
            .unwrap();
        assert_eq!(
            storage.get(&key).await.unwrap(),
            Bytes::from_static(b"second")
        );
        assert!(
            root.join("workspaces")
                .join("w1")
                .join("evidence")
                .join("abc")
                .is_file()
        );

        storage.delete(&key).await.unwrap();
        storage.delete(&key).await.unwrap();
        assert!(matches!(
            storage.get(&key).await,
            Err(StorageError::NotFound)
        ));
        let _ = std::fs::remove_dir_all(root);
    }
}
