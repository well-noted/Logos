//! Runs the recording proxy until standard input closes, then prints the calls it recorded as
//! JSON lines. Upstreams come from the base-URL variables, as in a run. For trying clients
//! against it: `cargo run -p logos-llm --example proxy`, then set the printed variables.

use std::io::Read;

use logos_llm::{Mode, Options, Proxy, Secrets, Upstreams};

fn main() {
    let p = Proxy::start(Options {
        mode: Mode::Record,
        upstreams: Upstreams::from_env(&[]),
        secrets: Secrets::default(),
        hooks: None,
        keys: None,
    })
    .expect("start the proxy");
    p.begin_run(1, None);
    for (k, v) in p.env() {
        eprintln!("{k}={v}");
    }
    let _ = std::io::stdin().read_to_end(&mut Vec::new());
    for c in p.end_run().calls {
        println!("{}", serde_json::to_string(&c).unwrap());
    }
}
