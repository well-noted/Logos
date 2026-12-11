//! The metadata files at a package's root, each written from the one [`Description`]:
//! `codemeta.json` (CodeMeta 3.0, which CoMSES reads on its GitHub import), `CITATION.cff`
//! (1.2.0, which CoMSES and GitHub read), `.zenodo.json` (Zenodo's deposit metadata; Zenodo
//! reads it in place of `CITATION.cff` when both are in a GitHub release) and `LICENSE`.
//!
//! What each can carry differs: `CITATION.cff` has no place for a related publication or a
//! source model without naming their authors one by one, so those two are in `codemeta.json`
//! (`referencePublication`, `isBasedOn`) and `.zenodo.json` (`related_identifiers`) only.

use serde_json::{Value, json};

use crate::describe::{Description, doi_url, license_url};

pub const CODEMETA_FILE: &str = "codemeta.json";
pub const CITATION_FILE: &str = "CITATION.cff";
pub const ZENODO_FILE: &str = ".zenodo.json";
pub const LICENSE_FILE: &str = "LICENSE";

/// The four root files, in order, with their text.
pub fn root_files(d: &Description) -> Vec<(&'static str, String)> {
    vec![
        (CODEMETA_FILE, pretty(&codemeta(d))),
        (CITATION_FILE, citation_cff(d)),
        (ZENODO_FILE, pretty(&zenodo(d))),
        (LICENSE_FILE, license_text(d)),
    ]
}

pub fn pretty(v: &Value) -> String {
    serde_json::to_string_pretty(v).expect("JSON serializes") + "\n"
}

fn person_codemeta(p: &crate::describe::Person) -> Value {
    let (given, family) = p.split();
    let mut v = json!({"@type": "Person", "familyName": family});
    if let Some(g) = given {
        v["givenName"] = json!(g);
    }
    if let Some(u) = p.orcid_url() {
        v["@id"] = json!(u);
    }
    v
}

pub fn codemeta(d: &Description) -> Value {
    let mut v = json!({
        "@context": "https://w3id.org/codemeta/3.0",
        "@type": "SoftwareSourceCode",
        "name": d.title,
        "version": d.version,
        "datePublished": d.date,
        "author": d.authors.iter().map(person_codemeta).collect::<Vec<_>>(),
        "applicationCategory": "Computational Model",
        "programmingLanguage": {
            "@type": "ComputerLanguage",
            "name": d.tool,
            "version": d.tool_version,
        },
        "runtimePlatform": format!("{} {}", d.tool, d.tool_version),
        "softwareRequirements": d.requirements(),
    });
    if let Some(t) = &d.description {
        v["description"] = json!(t);
    }
    if let Some(l) = &d.license {
        v["license"] = json!(license_url(l));
    }
    if !d.keywords.is_empty() {
        v["keywords"] = json!(d.keywords);
    }
    if let Some(r) = &d.repository {
        v["codeRepository"] = json!(r);
    }
    if !d.related.is_empty() {
        v["referencePublication"] = d
            .related
            .iter()
            .map(|r| {
                let mut p = json!({"@type": "ScholarlyArticle", "name": r.citation});
                if let Some(doi) = &r.doi {
                    p["@id"] = json!(doi_url(doi));
                    p["identifier"] = json!(doi_url(doi));
                } else if let Some(u) = &r.url {
                    p["url"] = json!(u);
                }
                p
            })
            .collect();
    }
    if let Some(s) = &d.derived_from {
        let mut b = json!({"@type": "SoftwareSourceCode", "name": s.title});
        if let Some(u) = &s.url {
            b["url"] = json!(u);
        }
        if let Some(l) = &s.license {
            b["license"] = json!(license_url(l));
        }
        if let Some(c) = &s.citation {
            b["description"] = json!(c);
        }
        v["isBasedOn"] = b;
    }
    v
}

/// A YAML scalar: JSON's double-quoted string is one.
fn y(s: &str) -> String {
    serde_json::to_string(s).expect("JSON serializes")
}

pub fn citation_cff(d: &Description) -> String {
    let mut out = String::from(
        "cff-version: 1.2.0\nmessage: \"If you use this model, please cite it as below.\"\ntype: software\n",
    );
    out.push_str(&format!("title: {}\n", y(&d.title)));
    out.push_str(&format!("version: {}\n", y(&d.version)));
    out.push_str(&format!("date-released: {}\n", y(&d.date)));
    if let Some(l) = &d.license {
        if l.starts_with("http") {
            out.push_str(&format!("license-url: {}\n", y(l)));
        } else {
            out.push_str(&format!("license: {}\n", y(l)));
        }
    }
    if let Some(t) = &d.description {
        out.push_str(&format!("abstract: {}\n", y(t)));
    }
    if let Some(r) = &d.repository {
        out.push_str(&format!("repository-code: {}\n", y(r)));
    }
    if !d.keywords.is_empty() {
        out.push_str("keywords:\n");
        for k in &d.keywords {
            out.push_str(&format!("  - {}\n", y(k)));
        }
    }
    out.push_str("authors:\n");
    if d.authors.is_empty() {
        // CFF requires an author; the package's checklist asks for them.
        out.push_str("  - name: \"Unknown (no [[authors]] in logos.toml)\"\n");
    }
    for a in &d.authors {
        let (given, family) = a.split();
        out.push_str(&format!("  - family-names: {}\n", y(&family)));
        if let Some(g) = given {
            out.push_str(&format!("    given-names: {}\n", y(&g)));
        }
        if let Some(u) = a.orcid_url() {
            out.push_str(&format!("    orcid: {}\n", y(&u)));
        }
    }
    out
}

pub fn zenodo(d: &Description) -> Value {
    let mut v = json!({
        "upload_type": "software",
        "title": d.title,
        "version": d.version,
        "publication_date": d.date,
        "access_right": "open",
        "creators": d.authors.iter().map(|a| {
            let mut c = json!({"name": a.family_first()});
            if let Some(o) = &a.orcid {
                c["orcid"] = json!(o);
            }
            c
        }).collect::<Vec<_>>(),
    });
    if let Some(t) = &d.description {
        v["description"] = json!(t);
    }
    if let Some(l) = &d.license {
        // Zenodo names licenses by their SPDX id in lowercase (`mit`, `cc-by-4.0`).
        v["license"] = json!(l.to_lowercase());
    }
    if !d.keywords.is_empty() {
        v["keywords"] = json!(d.keywords);
    }
    let mut related = Vec::new();
    for r in &d.related {
        let id = r.doi.as_deref().map(doi_url).or_else(|| r.url.clone());
        if let Some(id) = id {
            related.push(json!({
                "identifier": id,
                "relation": "isSupplementTo",
                "resource_type": "publication-article",
            }));
        }
    }
    if let Some(s) = d.derived_from.as_ref().and_then(|s| s.url.as_ref()) {
        related.push(json!({
            "identifier": s,
            "relation": "isDerivedFrom",
            "resource_type": "software",
        }));
    }
    if let Some(r) = &d.repository {
        related.push(json!({
            "identifier": r,
            "relation": "isSupplementTo",
            "resource_type": "software",
        }));
    }
    if !related.is_empty() {
        v["related_identifiers"] = json!(related);
    }
    v["notes"] = json!(licenses_sentence(d));
    v
}

/// The licenses in two sentences: the model's, and the results' (which are separate).
pub fn licenses_sentence(d: &Description) -> String {
    let model = match &d.license {
        Some(l) => format!("The model is licensed under {l} ({}).", license_url(l)),
        None => "No license was chosen for the model yet.".to_owned(),
    };
    let results = match &d.results_license {
        Some(l) => format!(
            " The results and recorded replies in results/ are licensed under {l} ({}).",
            license_url(l)
        ),
        None => " The results and recorded replies in results/ are not licensed: ask the authors \
                  before reusing them."
            .to_owned(),
    };
    let source = match &d.derived_from {
        Some(s) => format!(
            " It is based on {}{}{}.",
            s.title,
            s.url
                .as_deref()
                .map(|u| format!(" ({u})"))
                .unwrap_or_default(),
            s.license
                .as_deref()
                .map(|l| format!(", licensed under {l}"))
                .unwrap_or_default()
        ),
        None => String::new(),
    };
    format!("{model}{results}{source}")
}

pub fn license_text(d: &Description) -> String {
    let mut out = format!("{}, version {}\n\n", d.title, d.version);
    match &d.license {
        Some(l) => out.push_str(&format!(
            "The model and its code are licensed under {l}. The license's text is at\n{}.\n",
            license_url(l)
        )),
        None => out.push_str("No license has been chosen for the model yet.\n"),
    }
    match &d.results_license {
        Some(l) => out.push_str(&format!(
            "\nThe results and recorded language model replies in results/ are licensed under\n\
             {l}, separately from the model: {}.\n",
            license_url(l)
        )),
        None => out.push_str(
            "\nThe results and recorded language model replies in results/ are not licensed.\n\
             Ask the authors before reusing them.\n",
        ),
    }
    if let Some(s) = &d.derived_from {
        out.push_str(&format!("\nThis model is based on {}", s.title));
        if let Some(u) = &s.url {
            out.push_str(&format!(" ({u})"));
        }
        match &s.license {
            Some(l) => out.push_str(&format!(", licensed under {l} ({}).", license_url(l))),
            None => out.push('.'),
        }
        out.push('\n');
        if let Some(c) = &s.citation {
            out.push_str(&format!(
                "Its attribution, kept as its license asks:\n{c}\n"
            ));
        }
    }
    out
}
