//! Runs the stand-in provider until standard input closes, for a dry run of a model's
//! recording with no provider and no compute: `cargo run -p logos-llm --features stand-in
//! --example stand-in [SEED]`, then point the model at the printed addresses.

use std::io::Read;

use logos_llm::standin::StandIn;

fn main() {
    let seed = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(1);
    let s = StandIn::start(seed).expect("start the stand-in provider");
    let u = s.url();
    eprintln!("The stand-in provider answers at {u} (seed {seed}):");
    eprintln!("  Anthropic:          {u}  (ANTHROPIC_BASE_URL, or the bridge's address)");
    eprintln!("  OpenAI-compatible:  {u}/v1  (OPENAI_BASE_URL; vLLM's shape)");
    eprintln!("  Ollama:             {u}  (/api/chat, /api/generate)");
    eprintln!("  Gemini:             {u}  (GOOGLE_GEMINI_BASE_URL)");
    eprintln!("Close standard input (Ctrl-Z, Enter on Windows; Ctrl-D elsewhere) to stop.");
    let _ = std::io::stdin().read_to_end(&mut Vec::new());
    eprintln!("Answered {} call(s).", s.calls());
}
