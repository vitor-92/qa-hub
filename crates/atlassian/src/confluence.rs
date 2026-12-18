//! Confluence Cloud REST API v2.

use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use url::Url;

use crate::client::AtlassianClient;
use crate::error::{Error, Result};

const MAX_PAGES: usize = 200;

/// Confluence operations. Get one from [`AtlassianClient::confluence`].
#[derive(Clone, Copy, Debug)]
pub struct Confluence<'a> {
    client: &'a AtlassianClient,
}

/// A Confluence space.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Space {
    pub id: String,
    pub key: String,
    pub name: String,
    /// `global`, `personal`, ...
    #[serde(default, rename = "type")]
    pub kind: Option<String>,
    /// `current` or `archived`.
    #[serde(default)]
    pub status: Option<String>,
}

/// A Confluence page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Page {
    pub id: String,
    pub title: String,
    pub space_id: String,
    pub parent_id: Option<String>,
    /// `current`, `draft`, `archived`, ...
    pub status: String,
    /// The version number to pass to [`Confluence::update_page`].
    pub version: u32,
    /// The body in storage format (XHTML), when it was requested.
    pub body_storage: Option<String>,
    /// The browser URL, when Confluence returned one.
    pub url: Option<String>,
}

#[derive(Deserialize)]
struct Links {
    #[serde(default)]
    next: Option<String>,
    #[serde(default)]
    webui: Option<String>,
    #[serde(default)]
    base: Option<String>,
}

#[derive(Deserialize)]
struct SpacePage {
    #[serde(default)]
    results: Vec<Space>,
    #[serde(default, rename = "_links")]
    links: Option<Links>,
}

#[derive(Deserialize)]
struct VersionWire {
    number: u32,
}

#[derive(Deserialize)]
struct StorageWire {
    value: String,
}

#[derive(Deserialize)]
struct BodyWire {
    #[serde(default)]
    storage: Option<StorageWire>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PageWire {
    id: String,
    title: String,
    space_id: String,
    #[serde(default)]
    parent_id: Option<String>,
    #[serde(default)]
    status: Option<String>,
    version: VersionWire,
    #[serde(default)]
    body: Option<BodyWire>,
    #[serde(default, rename = "_links")]
    links: Option<Links>,
}

#[derive(Deserialize)]
struct PageList {
    #[serde(default)]
    results: Vec<PageWire>,
}

impl<'a> Confluence<'a> {
    pub(crate) fn new(client: &'a AtlassianClient) -> Self {
        Self { client }
    }

    fn api(&self, rest: &[&str]) -> Result<Url> {
        let mut segments = vec!["wiki", "api", "v2"];
        segments.extend_from_slice(rest);
        self.client.url(&segments)
    }

    fn page_from_wire(&self, wire: PageWire) -> Page {
        let url = wire.links.and_then(|links| {
            let webui = links.webui?;
            let base = links
                .base
                .unwrap_or_else(|| format!("{}wiki", self.client.site().base_url()));
            Some(format!("{}{}", base.trim_end_matches('/'), webui))
        });
        Page {
            id: wire.id,
            title: wire.title,
            space_id: wire.space_id,
            parent_id: wire.parent_id.filter(|p| !p.is_empty()),
            status: wire.status.unwrap_or_else(|| "current".into()),
            version: wire.version.number,
            body_storage: wire.body.and_then(|b| b.storage).map(|s| s.value),
            url,
        }
    }

    /// `GET /wiki/api/v2/spaces`, following the cursor of every page.
    pub async fn list_spaces(&self) -> Result<Vec<Space>> {
        let mut spaces = Vec::new();
        let mut cursor: Option<String> = None;
        for _ in 0..MAX_PAGES {
            let mut url = self.api(&["spaces"])?;
            {
                let mut query = url.query_pairs_mut();
                query.append_pair("limit", "250");
                if let Some(cursor) = &cursor {
                    query.append_pair("cursor", cursor);
                }
            }
            let page: SpacePage = self.client.get_json(url).await?;
            spaces.extend(page.results);
            cursor = page
                .links
                .and_then(|l| l.next)
                .and_then(|next| cursor_from_next(&next));
            if cursor.is_none() {
                break;
            }
        }
        Ok(spaces)
    }

    /// `GET /wiki/api/v2/pages/{id}?body-format=storage`.
    pub async fn get_page(&self, id: &str) -> Result<Page> {
        let mut url = self.api(&["pages", id])?;
        url.query_pairs_mut().append_pair("body-format", "storage");
        let wire: PageWire = self.client.get_json(url).await?;
        Ok(self.page_from_wire(wire))
    }

    /// `POST /wiki/api/v2/pages`: a published page with a storage-format
    /// body, under `parent_id` or at the space root.
    pub async fn create_page(
        &self,
        space_id: &str,
        parent_id: Option<&str>,
        title: &str,
        storage_body: &str,
    ) -> Result<Page> {
        if title.trim().is_empty() {
            return Err(Error::InvalidInput("the page title is empty".into()));
        }
        let mut body = json!({
            "spaceId": space_id,
            "status": "current",
            "title": title,
            "body": { "representation": "storage", "value": storage_body },
        });
        if let (Some(parent), Some(map)) = (parent_id, body.as_object_mut()) {
            map.insert("parentId".into(), Value::String(parent.to_owned()));
        }
        let wire: PageWire = self
            .client
            .send_json(Method::POST, self.api(&["pages"])?, &body)
            .await?;
        Ok(self.page_from_wire(wire))
    }

    /// `PUT /wiki/api/v2/pages/{id}`. Pass the version you read
    /// (`page.version`); this sends `current_version + 1`, as Confluence
    /// requires. When someone saved in between, Confluence answers 409 and
    /// this returns [`Error::Conflict`]: read the page again and retry.
    pub async fn update_page(
        &self,
        id: &str,
        title: &str,
        storage_body: &str,
        current_version: u32,
    ) -> Result<Page> {
        if title.trim().is_empty() {
            return Err(Error::InvalidInput("the page title is empty".into()));
        }
        let next = current_version
            .checked_add(1)
            .ok_or_else(|| Error::InvalidInput("the version number overflowed".into()))?;
        let body = json!({
            "id": id,
            "status": "current",
            "title": title,
            "body": { "representation": "storage", "value": storage_body },
            "version": { "number": next, "message": "Updated by QA Hub" },
        });
        let wire: PageWire = self
            .client
            .send_json(Method::PUT, self.api(&["pages", id])?, &body)
            .await?;
        Ok(self.page_from_wire(wire))
    }

    /// `GET /wiki/api/v2/pages?space-id=..&title=..`: the current page with
    /// exactly this title in the space, with its storage body, if any.
    /// Titles are unique per space in Confluence.
    pub async fn find_page_by_title(&self, space_id: &str, title: &str) -> Result<Option<Page>> {
        let mut url = self.api(&["pages"])?;
        url.query_pairs_mut()
            .append_pair("space-id", space_id)
            .append_pair("title", title)
            .append_pair("status", "current")
            .append_pair("body-format", "storage")
            .append_pair("limit", "1");
        let list: PageList = self.client.get_json(url).await?;
        Ok(list
            .results
            .into_iter()
            .next()
            .map(|wire| self.page_from_wire(wire)))
    }
}

/// Takes the `cursor` out of a `_links.next` value such as
/// `/wiki/api/v2/spaces?cursor=abc&limit=250`. Only the cursor is reused, so
/// a `next` link pointing at another host is never followed.
fn cursor_from_next(next: &str) -> Option<String> {
    let base = Url::parse("http://placeholder.invalid").ok()?;
    let url = base.join(next).ok()?;
    url.query_pairs()
        .find(|(k, _)| k == "cursor")
        .map(|(_, v)| v.into_owned())
        .filter(|v| !v.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_the_cursor_from_next_links() {
        assert_eq!(
            cursor_from_next("/wiki/api/v2/spaces?cursor=YWJj%3D&limit=250").as_deref(),
            Some("YWJj=")
        );
        assert_eq!(
            cursor_from_next("https://elsewhere.example/x?cursor=c1").as_deref(),
            Some("c1")
        );
        assert_eq!(cursor_from_next("/wiki/api/v2/spaces?limit=250"), None);
    }
}
