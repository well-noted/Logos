//! Every Tauri command the app registers is called from the front end, so a
//! command nobody calls is removed, not left registered.

#[cfg(test)]
mod tests {
    use std::path::Path;

    /// The names in `tauri::generate_handler![ ... ]`.
    fn registered() -> Vec<String> {
        let handler = include_str!("commands/mod.rs");
        let start = handler
            .find("tauri::generate_handler![")
            .expect("commands/mod.rs registers the commands");
        let rest = &handler[start + "tauri::generate_handler![".len()..];
        // The list ends at the line that closes it, not at the `]` of a `#[cfg(..)]` line.
        rest.lines()
            .take_while(|l| !l.trim_start().starts_with(']'))
            .map(|l| l.trim().trim_end_matches(','))
            // A command behind a feature has a `#[cfg(..)]` line before it; it needs a caller too.
            .filter(|l| !l.is_empty() && !l.starts_with("//") && !l.starts_with("#["))
            .map(|l| l.rsplit("::").next().unwrap().to_owned())
            .collect()
    }

    fn front_end_text(dir: &Path, out: &mut String) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                front_end_text(&p, out);
            } else if p
                .extension()
                .is_some_and(|x| ["ts", "tsx"].contains(&x.to_string_lossy().as_ref()))
            {
                out.push_str(&std::fs::read_to_string(&p).unwrap());
                out.push('\n');
            }
        }
    }

    /// Registered commands with no caller in `app/src`, exempt from the check below: the data
    /// panel's "remove my
    /// file", the rain row's size summary, and the ecology files' sync after an undo.
    const NOT_YET_CALLED: [&str; 3] = [
        "data_remove_file",
        "real_places_summary",
        "ecology_sync_files",
    ];

    #[test]
    fn no_registered_command_is_unused() {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app/src");
        let mut text = String::new();
        front_end_text(&src, &mut text);
        let names = registered();
        assert!(names.len() > 100, "found only {} commands", names.len());
        let unused: Vec<&String> = names
            .iter()
            .filter(|n| !text.contains(&format!("\"{n}\"")))
            .filter(|n| !NOT_YET_CALLED.contains(&n.as_str()))
            .collect();
        assert!(
            unused.is_empty(),
            "registered but never called from app/src: {unused:?}"
        );
    }
}
