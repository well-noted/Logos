//! Prints Logos's ODD draft of a model: `cargo run -p logos-project --example odd_probe <model>`.
fn main() {
    let path = std::path::PathBuf::from(std::env::args().nth(1).expect("a model path"));
    let text = std::fs::read_to_string(&path).unwrap();
    let model = logos_nlogox::Nlogox::parse(text).unwrap();
    let g = logos_project::odd_draft::gather(&path, &model);
    for d in logos_project::odd_draft::draft(&model, &g, &[]) {
        println!("#### {}\n\n{}\n", d.title, d.text);
    }
}
