//! The guided upload to CoMSES: a checklist of which folder goes to which of CoMSES's
//! file categories and which fields to fill, beside the package; the person uploads.
//!
//! CoMSES's library takes a file's category from the first folder of its path (`code`,
//! `data`, `docs`, `results`, among others), accepts only Markdown, PDF, plain text, RTF and
//! ODT in `docs`, and writes its own `codemeta.json`, `CITATION.cff` and `LICENSE` for a
//! release, so the package's root files are not uploaded there. An archive uploaded into a
//! category is unpacked, with a single top folder dropped.

use crate::describe::{Description, Missing};
use crate::package::{Package, manifest_path};

/// The page where a new model is started on CoMSES (it asks the person to sign in first).
pub const COMSES_ADD_URL: &str = "https://www.comses.net/codebases/add/";

/// The checklist, as Markdown.
pub fn checklist(d: &Description, package: &Package, missing: &Missing) -> String {
    let dir = package.dir.display();
    let count = |prefix: &str| {
        package
            .files
            .iter()
            .filter(|f| f.path.starts_with(prefix))
            .count()
    };
    let mut out = format!(
        "# Uploading {} {} to CoMSES\n\nThe package is `{dir}`. Logos uploads nothing: you sign \
         in at {COMSES_ADD_URL}, fill in the fields and upload the folders below. Publishing \
         a release on CoMSES is permanent and locks its files; it stays private until you \
         publish it.\n\n",
        d.title, d.version
    );
    if !missing.required.is_empty() {
        out.push_str(&format!(
            "**Still to choose before publishing:** {}. CoMSES won't publish a release \
             without a license and a contributor; set them in the project's logos.toml \
             (`[publication]`, `[[authors]]`) and package again, or fill them in on CoMSES.\n\n",
            missing.required.join(", ")
        ));
    }
    out.push_str("## 1. The model's fields\n\n");
    out.push_str(&format!("- [ ] **Title:** {}\n", d.title));
    out.push_str(&format!(
        "- [ ] **Description:** {}\n",
        d.description
            .as_deref()
            .unwrap_or("(none yet: say what the model is for)")
    ));
    if !d.keywords.is_empty() {
        out.push_str(&format!("- [ ] **Keywords:** {}\n", d.keywords.join(", ")));
    }
    if let Some(r) = &d.repository {
        out.push_str(&format!("- [ ] **Repository URL:** {r}\n"));
    }
    if !d.related.is_empty() {
        out.push_str("- [ ] **References / associated publications:**\n");
        for r in &d.related {
            let id = r
                .doi
                .as_deref()
                .map(crate::describe::doi_url)
                .or_else(|| r.url.clone())
                .unwrap_or_default();
            out.push_str(&format!("  - {} {id}\n", r.citation));
        }
    }
    if let Some(s) = &d.derived_from {
        out.push_str(&format!(
            "- [ ] **Replication of / based on:** {}{}{}\n",
            s.title,
            s.url
                .as_deref()
                .map(|u| format!(", {u}"))
                .unwrap_or_default(),
            s.citation
                .as_deref()
                .map(|c| format!(". Keep its attribution: {c}"))
                .unwrap_or_default()
        ));
    }
    out.push_str("\n## 2. The release's fields\n\n");
    out.push_str(&format!("- [ ] **Version:** {}\n", d.version));
    out.push_str(&format!(
        "- [ ] **License:** {}\n",
        d.license
            .as_deref()
            .unwrap_or("(none chosen yet: choose the model's license)")
    ));
    if let Some(s) = d.derived_from.as_ref().and_then(|s| s.license.as_ref()) {
        out.push_str(&format!(
            "  - The model this one is based on is licensed {s}; check that the license \
             chosen allows what that one asks (a share-alike license asks the same license).\n"
        ));
    }
    out.push_str(&format!(
        "- [ ] **Programming language:** {} (version {})\n",
        d.tool, d.tool_version
    ));
    out.push_str(&format!(
        "- [ ] **Platform:** {} {}\n- [ ] **Operating system:** Platform independent (NetLogo \
         runs on Windows, macOS and Linux)\n",
        d.tool, d.tool_version
    ));
    out.push_str(&format!(
        "- [ ] **Contributors:** {}\n",
        if d.authors.is_empty() {
            "(none named yet)".to_owned()
        } else {
            d.authors
                .iter()
                .map(|a| match &a.orcid {
                    Some(o) => format!("{} (ORCID {o})", a.name),
                    None => a.name.clone(),
                })
                .collect::<Vec<_>>()
                .join("; ")
        }
    ));
    if !d.extensions.is_empty() {
        out.push_str(&format!(
            "- [ ] **Dependencies:** the NetLogo extensions {}\n",
            d.extensions.join(", ")
        ));
    }
    out.push_str(
        "- [ ] **Release notes:** how to run it; `docs/README.md` says so in full (CoMSES \
         limits notes to 2048 characters).\n",
    );
    out.push_str("\n## 3. The files, folder by folder\n\n| Folder | CoMSES category | Files |\n|---|---|---|\n");
    for (folder, category) in [
        ("code/", "Code"),
        ("data/", "Data"),
        ("docs/", "Documentation"),
        ("results/", "Results"),
    ] {
        let n = count(folder);
        if n > 0 {
            out.push_str(&format!("| `{folder}` | {category} | {n} |\n"));
        }
    }
    out.push_str(&format!(
        "\nUpload each folder's files into its category (or a zip of the folder: CoMSES \
         unpacks it). Leave out the files at the top of the package (`codemeta.json`, \
         `CITATION.cff`, `.zenodo.json`, `LICENSE`): CoMSES makes its own from the fields \
         above. `results/` keeps the evidence: `{}` lists every file's SHA-256 and \
         `results/ro-crate-metadata.json` describes each run.\n",
        manifest_path(package.layout)
    ));
    out.push_str(
        "\n## 4. Then\n\n- [ ] Look over the release on CoMSES while it is private; a private \
         link can go to a journal's reviewers.\n- [ ] Request a peer review if you want CoMSES's \
         badge and a DOI (DOIs go to reviewed releases).\n- [ ] Publish it yourself when it is \
         ready. Logos never publishes.\n",
    );
    out
}
