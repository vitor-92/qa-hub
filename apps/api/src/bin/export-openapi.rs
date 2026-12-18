//! Prints the OpenAPI document to stdout. The TypeScript client in
//! `packages/api-client` is generated from this output, and CI fails when the
//! committed copy is stale.

use anyhow::Result;

fn main() -> Result<()> {
    println!("{}", qa_hub_api::http::openapi().to_pretty_json()?);
    Ok(())
}
