use std::{collections::HashMap, sync::Mutex};

use async_trait::async_trait;
use axum::body::Bytes;

use super::{ObjectKey, Storage, StorageError};

/// Objects kept in a map in process memory. For tests: nothing survives a
/// restart and nothing is shared between processes.
#[derive(Debug, Default)]
pub struct MemoryStorage {
    objects: Mutex<HashMap<String, Bytes>>,
}

impl MemoryStorage {
    /// How many objects are stored, so tests can check that a delete cleaned up.
    #[must_use]
    pub fn len(&self) -> usize {
        self.objects.lock().map_or(0, |objects| objects.len())
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

fn poisoned() -> StorageError {
    StorageError::Backend(anyhow::anyhow!("memory storage lock poisoned"))
}

#[async_trait]
impl Storage for MemoryStorage {
    fn backend(&self) -> &'static str {
        "memory"
    }

    async fn put(
        &self,
        key: &ObjectKey,
        bytes: Bytes,
        _content_type: &str,
    ) -> Result<(), StorageError> {
        self.objects
            .lock()
            .map_err(|_| poisoned())?
            .insert(key.as_str().to_owned(), bytes);
        Ok(())
    }

    async fn get(&self, key: &ObjectKey) -> Result<Bytes, StorageError> {
        self.objects
            .lock()
            .map_err(|_| poisoned())?
            .get(key.as_str())
            .cloned()
            .ok_or(StorageError::NotFound)
    }

    async fn delete(&self, key: &ObjectKey) -> Result<(), StorageError> {
        self.objects
            .lock()
            .map_err(|_| poisoned())?
            .remove(key.as_str());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn stores_reads_and_deletes() {
        let storage = MemoryStorage::default();
        let key = ObjectKey::parse("a/b.png").unwrap();
        storage
            .put(&key, Bytes::from_static(b"png"), "image/png")
            .await
            .unwrap();
        assert_eq!(storage.get(&key).await.unwrap(), Bytes::from_static(b"png"));
        storage.delete(&key).await.unwrap();
        storage.delete(&key).await.unwrap();
        assert!(matches!(
            storage.get(&key).await,
            Err(StorageError::NotFound)
        ));
        assert!(storage.is_empty());
    }
}
