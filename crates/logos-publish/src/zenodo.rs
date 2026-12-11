//! Zenodo through its documented deposit API: a draft deposition holding the package
//! as one zip (Zenodo keeps no folders) and the description's metadata. **Never published by
//! Logos:** this module has no call to Zenodo's publish action, and refuses any address under
//! a deposition's `actions`; the person reviews the draft and publishes it on Zenodo.
//!
//! The token is the person's own (`deposit:write`), kept in Logos's credential store
//! as [`TOKEN_SECRET`], or [`SANDBOX_TOKEN_SECRET`] for Zenodo's sandbox, and sent only to the
//! Zenodo it is for.

use std::io::Write;
use std::path::{Path, PathBuf};

use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Value, json};

use crate::package::Package;

pub const ZENODO: &str = "https://zenodo.org";
pub const SANDBOX: &str = "https://sandbox.zenodo.org";
/// The credential store's names for the person's Zenodo tokens.
pub const TOKEN_SECRET: &str = "ZENODO_TOKEN";
pub const SANDBOX_TOKEN_SECRET: &str = "ZENODO_SANDBOX_TOKEN";

#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Draft {
    pub id: String,
    /// Where the person reviews and publishes it.
    pub html: String,
    /// The files uploaded to it.
    pub files: Vec<String>,
    /// Zenodo's state for it (a draft is not submitted).
    pub submitted: bool,
}

/// `scheme://host[:port]` of a URL.
fn origin(url: &str) -> &str {
    let after = url.find("://").map_or(0, |i| i + 3);
    match url[after..].find('/') {
        Some(i) => &url[..after + i],
        None => url,
    }
}

struct Client {
    base: String,
    token: String,
    agent: ureq::Agent,
}

impl Client {
    fn request(
        &self,
        method: &str,
        url: &str,
        content_type: &str,
        body: Vec<u8>,
    ) -> Result<(u16, Value), String> {
        if url.contains("/actions/") {
            return Err(format!(
                "Logos doesn't take actions on a Zenodo deposition ({url}); publish it on \
                 Zenodo yourself"
            ));
        }
        if origin(url) != origin(&self.base) {
            return Err(format!(
                "Zenodo answered with an address on another host ({url}); the token is sent \
                 only to {}",
                origin(&self.base)
            ));
        }
        let request = ureq::http::Request::builder()
            .method(method)
            .uri(url)
            .header("Authorization", format!("Bearer {}", self.token))
            .header("Content-Type", content_type)
            .header("Accept", "application/json")
            .body(body)
            .map_err(|e| e.to_string())?;
        let mut response = self
            .agent
            .run(request)
            .map_err(|e| format!("couldn't reach {}: {e}", origin(url)))?;
        let status = response.status().as_u16();
        let text = response
            .body_mut()
            .read_to_string()
            .map_err(|e| e.to_string())?;
        let value = serde_json::from_str(&text).unwrap_or(Value::String(text));
        Ok((status, value))
    }
}

fn explain(what: &str, status: u16, body: &Value) -> String {
    let message = body["message"].as_str().unwrap_or_default();
    let errors: Vec<String> = body["errors"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|e| {
                    format!(
                        "{}: {}",
                        e["field"].as_str().unwrap_or("?"),
                        e["message"].as_str().unwrap_or("?")
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    let why = match status {
        401 => " (the token isn't valid for this Zenodo)",
        403 => " (the token lacks the deposit:write scope)",
        _ => "",
    };
    let mut out = format!("Zenodo refused to {what}: {status}{why}");
    if !message.is_empty() {
        out.push_str(&format!(", {message}"));
    }
    if !errors.is_empty() {
        out.push_str(&format!(" ({})", errors.join("; ")));
    }
    out
}

/// Zips `package` (its files, under the package folder's name) into `out`, in a fixed order.
pub fn zip_package(package: &Package, out: &Path) -> Result<(), String> {
    let name = package
        .dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "package".into());
    let f = std::fs::File::create(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let mut w = zip::ZipWriter::new(f);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for file in &package.files {
        let bytes = std::fs::read(package.dir.join(&file.path)).map_err(|e| e.to_string())?;
        // The package was written through the guard; this is the second look, before it is sent.
        logos_nlogox::outbound::ensure_clean(&file.path, &bytes)?;
        w.start_file(format!("{name}/{}", file.path), options)
            .map_err(|e| e.to_string())?;
        w.write_all(&bytes).map_err(|e| e.to_string())?;
    }
    w.finish().map_err(|e| e.to_string())?;
    Ok(())
}

/// The fields Zenodo requires of a deposition that `metadata` (a package's `.zenodo.json`)
/// lacks.
pub fn missing(metadata: &Value) -> Vec<&'static str> {
    let mut out = Vec::new();
    for (key, what) in [
        ("title", "title"),
        ("description", "description"),
        ("license", "license"),
    ] {
        if metadata[key].as_str().is_none_or(|s| s.trim().is_empty()) {
            out.push(what);
        }
    }
    if metadata["creators"].as_array().is_none_or(Vec::is_empty) {
        out.push("authors");
    }
    out
}

/// Makes a draft on the Zenodo at `base` ([`ZENODO`], [`SANDBOX`], or a test server): the
/// deposition, the package zipped to `zip` and uploaded, then `metadata` (the package's
/// `.zenodo.json`, [`crate::meta::zenodo`]). Leaves it a draft.
pub fn draft(
    base: &str,
    token: &str,
    package: &Package,
    metadata: &Value,
    zip: &Path,
) -> Result<Draft, String> {
    let lacking = missing(metadata);
    if !lacking.is_empty() {
        return Err(format!(
            "Zenodo requires a {} for a deposition; describe the model in logos.toml \
             ([publication], [[authors]]) and package it again",
            lacking.join(", ")
        ));
    }
    let base = base.trim_end_matches('/').to_owned();
    let client = Client {
        base: base.clone(),
        token: token.to_owned(),
        agent: ureq::Agent::config_builder()
            .http_status_as_error(false)
            .max_redirects(0)
            .build()
            .into(),
    };
    zip_package(package, zip)?;
    let zip_name = zip
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "package.zip".into());

    let (status, created) = client.request(
        "POST",
        &format!("{base}/api/deposit/depositions"),
        "application/json",
        b"{}".to_vec(),
    )?;
    if status != 201 {
        return Err(explain("make a draft", status, &created));
    }
    let id = match &created["id"] {
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.clone(),
        _ => return Err("Zenodo's answer had no deposition id".into()),
    };
    let bucket = created["links"]["bucket"]
        .as_str()
        .ok_or("Zenodo's answer had no file bucket (links.bucket)")?
        .to_owned();
    let html = created["links"]["html"]
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| format!("{base}/deposit/{id}"));

    let bytes = std::fs::read(zip).map_err(|e| format!("{}: {e}", zip.display()))?;
    let (status, uploaded) = client.request(
        "PUT",
        &format!("{bucket}/{zip_name}"),
        "application/octet-stream",
        bytes,
    )?;
    if !(200..300).contains(&status) {
        return Err(format!(
            "{}. The draft {html} was made; upload {} there yourself, or delete the draft",
            explain("take the file", status, &uploaded),
            zip.display()
        ));
    }

    let metadata = json!({ "metadata": metadata });
    let (status, answer) = client.request(
        "PUT",
        &format!("{base}/api/deposit/depositions/{id}"),
        "application/json",
        serde_json::to_vec(&metadata).expect("JSON serializes"),
    )?;
    if status != 200 {
        return Err(format!(
            "{}. The draft {html} holds the file; fill in its fields on Zenodo",
            explain("take the description", status, &answer)
        ));
    }
    Ok(Draft {
        id,
        html,
        files: vec![zip_name],
        submitted: answer["submitted"].as_bool().unwrap_or(false),
    })
}

/// Where the zip for a package goes: beside it, named after it.
pub fn zip_path(package: &Package) -> PathBuf {
    let name = package
        .dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "package".into());
    package.dir.with_file_name(format!("{name}.zip"))
}
