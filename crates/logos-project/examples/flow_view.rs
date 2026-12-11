//! Prints a model's diagram as the Flowchart tab reads it (`flow_read`'s view), for looking at
//! the layout in the Flowchart harness (`app/dev/flow-harness`) without the app:
//! `cargo run -p logos-project --example flow_view -- <model.nlogox> [--laid-out] [--right] > view.json`.
//! `--laid-out` shows the diagram as Lay out again leaves it, `--right` as it would be laid out
//! running left to right, `--draft` with its concept chart drafted from the code again
//! (`flow::draft`); `--draft-edits` prints the edits that draft makes. The diagram file isn't
//! changed.

use logos_nlogox::Nlogox;
use logos_project::flow::{self, FlowFile};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let path = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .expect("usage: flow_view <model.nlogox> [--laid-out]");
    let path = std::path::PathBuf::from(path);
    let text = std::fs::read_to_string(&path).expect("read the model");
    let model = Nlogox::parse(text).expect("parse the model");
    let file = flow::file_for(&path);
    let mut saved = std::fs::read_to_string(&file)
        .ok()
        .map(|t| FlowFile::parse(&t).expect("read the diagram file"));
    if let Some(f) = saved.as_mut() {
        // `--right`: the chart as it would be laid out running left to right.
        if args.iter().any(|a| a == "--right") {
            let mut chart = f.chart.clone().unwrap_or_default();
            chart.direction = flow::Direction::Right;
            f.chart = Some(chart);
        }
        if args.iter().any(|a| a == "--laid-out" || a == "--right") {
            f.lay_out_again();
        }
    }
    // The included files and the behavior settings, as the app reads them.
    let dir = path.parent().unwrap_or(std::path::Path::new("."));
    let code = model.code().unwrap_or_default();
    let includes: Vec<(String, String)> = logos_syntax::structure_of([code.as_str()])
        .includes
        .iter()
        .filter_map(|inc| Some((inc.clone(), std::fs::read_to_string(dir.join(inc)).ok()?)))
        .collect();
    let mut d = flow::diagram_with(&model, &includes, saved.as_ref(), &[]);
    // `--draft-edits`: the edits Draft from the code makes, instead of the view.
    if args.iter().any(|a| a == "--draft-edits") {
        let f = saved.clone().unwrap_or_default();
        let edits = flow::draft::draft(&f, &d, &code, true);
        println!(
            "{}",
            serde_json::to_string_pretty(&edits).expect("edits serialize")
        );
        return;
    }
    if args.iter().any(|a| a == "--draft") {
        let mut f = saved.clone().unwrap_or_default();
        let edits = flow::draft::draft(&f, &d, &code, true);
        f.edit_concepts(&edits).expect("the draft applies");
        d = flow::diagram_with(&model, &includes, Some(&f), &[]);
        saved = Some(f);
    }
    if let Ok(s) = std::fs::read_to_string(dir.join(flow::behavior::SETTINGS_FILE)) {
        flow::behavior::name(&mut d, &s);
    }
    let view = serde_json::json!({
        "diagram": d,
        "file": file.to_string_lossy(),
        "fileExists": saved.is_some(),
        "unreadIncludes": [],
        "model": {
            "name": path.file_name().map(|n| n.to_string_lossy().into_owned()),
            "code": model.code().unwrap_or_default(),
        },
    });
    println!(
        "{}",
        serde_json::to_string_pretty(&view).expect("serializes")
    );
}
