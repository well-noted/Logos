//! Calls a running Logos server:
//! `call [--client NAME] [--channel api|mcp] [--project FOLDER] CONNECTION_DIR METHOD JSON ...`.
//! Connects to the first server in the folder (the app's first) and prints each result.

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut opt = |name: &str, default: Option<&str>| -> Option<String> {
        match args.iter().position(|a| a == name) {
            Some(i) if i + 1 < args.len() => {
                let v = args.remove(i + 1);
                args.remove(i);
                Some(v)
            }
            _ => default.map(String::from),
        }
    };
    let client = opt("--client", Some("call-example")).unwrap();
    let channel = opt("--channel", Some("api")).unwrap();
    let project = opt("--project", None);
    let Some((dir, calls)) = args.split_first() else {
        eprintln!(
            "usage: call [--client NAME] [--channel api|mcp] [--project FOLDER] CONNECTION_DIR METHOD JSON ..."
        );
        std::process::exit(2);
    };
    let mut c = logos_api::Client::connect_any(
        std::path::Path::new(dir),
        &client,
        &channel,
        project.as_deref(),
    )
    .unwrap_or_else(|e| {
        println!("connect -> error: {e}");
        std::process::exit(1)
    });
    println!("connect -> session {}", c.welcome.session);
    for pair in calls.chunks(2) {
        let params: serde_json::Value =
            serde_json::from_str(pair.get(1).map(String::as_str).unwrap_or("{}")).unwrap();
        match c.call(&pair[0], params) {
            Ok(v) => println!("{} -> {}", pair[0], v),
            Err(e) => println!("{} -> error: {e}", pair[0]),
        }
    }
    c.close();
}
