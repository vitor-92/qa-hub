use anyhow::Context;
use async_trait::async_trait;
use axum::body::Bytes;
use object_store::{
    Attribute, Attributes, ObjectStore, ObjectStoreExt, PutOptions, PutPayload,
    aws::{AmazonS3, AmazonS3Builder},
    path::Path,
};

use super::{ObjectKey, Storage, StorageError};
use crate::config::S3Config;

/// Objects in an S3-compatible bucket. Works with MinIO (path-style requests
/// to `S3_ENDPOINT`, plain HTTP allowed for a local endpoint) and AWS S3. The
/// bucket stays private: downloads go through the API.
#[derive(Debug)]
pub struct S3Storage {
    store: AmazonS3,
}

impl S3Storage {
    /// # Errors
    /// When the client cannot be built from the configuration.
    pub fn new(config: &S3Config) -> anyhow::Result<Self> {
        let mut builder = AmazonS3Builder::new()
            .with_bucket_name(&config.bucket)
            .with_region(&config.region)
            .with_access_key_id(&config.access_key_id)
            .with_secret_access_key(&config.secret_access_key.0);
        if let Some(endpoint) = &config.endpoint {
            builder = builder
                .with_endpoint(endpoint)
                // MinIO and most self-hosted stores expect path-style
                // requests; plain HTTP is only for a local endpoint.
                .with_virtual_hosted_style_request(false)
                .with_allow_http(endpoint.starts_with("http://"));
        }
        let store = builder
            .build()
            .context("configuring the S3 evidence storage")?;
        Ok(Self { store })
    }
}

fn path(key: &ObjectKey) -> Path {
    Path::from(key.as_str())
}

fn backend_error(error: object_store::Error, what: &str, key: &ObjectKey) -> StorageError {
    match error {
        object_store::Error::NotFound { .. } => StorageError::NotFound,
        other => StorageError::Backend(anyhow::Error::from(other).context(format!("{what} {key}"))),
    }
}

#[async_trait]
impl Storage for S3Storage {
    fn backend(&self) -> &'static str {
        "s3"
    }

    async fn put(
        &self,
        key: &ObjectKey,
        bytes: Bytes,
        content_type: &str,
    ) -> Result<(), StorageError> {
        let mut attributes = Attributes::new();
        attributes.insert(Attribute::ContentType, content_type.to_owned().into());
        self.store
            .put_opts(
                &path(key),
                PutPayload::from_bytes(bytes),
                PutOptions {
                    attributes,
                    ..PutOptions::default()
                },
            )
            .await
            .map_err(|error| backend_error(error, "uploading", key))?;
        Ok(())
    }

    async fn get(&self, key: &ObjectKey) -> Result<Bytes, StorageError> {
        let result = self
            .store
            .get(&path(key))
            .await
            .map_err(|error| backend_error(error, "reading", key))?;
        result
            .bytes()
            .await
            .map_err(|error| backend_error(error, "reading", key))
    }

    async fn delete(&self, key: &ObjectKey) -> Result<(), StorageError> {
        match self.store.delete(&path(key)).await {
            Ok(()) | Err(object_store::Error::NotFound { .. }) => Ok(()),
            Err(error) => Err(backend_error(error, "deleting", key)),
        }
    }
}
