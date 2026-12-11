//! The notebook analysis that checks language model agents' decisions against a baseline: a
//! satisficing rule replayed on the recorded agent states and a human-coded
//! file of corrections, reported apart, with agreement and Cohen's kappa. It reads the
//! recorded calls only, so it costs nothing; its summary goes to `llm/agreement.json`
//! ([`logos_llm::agreement`]). The Python is `llm_agreement.py`.

use crate::notebook::{AnalysisItem, AnalysisSlotDescriptor, AnalysisTemplateDescriptor};

pub const KIND: &str = "llm_agreement";

const PY: &str = include_str!("llm_agreement.py");

pub fn template() -> AnalysisTemplateDescriptor {
    let opt = |name: &str, label: &str, kind: &str, default: &str| AnalysisSlotDescriptor {
        name: name.into(),
        label: label.into(),
        kind: kind.into(),
        required: false,
        default_value: (!default.is_empty()).then(|| default.into()),
    };
    AnalysisTemplateDescriptor {
        discipline: "Language Model Agents".into(),
        kind: KIND.into(),
        title: "Agents' decisions against a baseline".into(),
        purpose: "How often the language model agents' decisions agree with a rule and with human coding, from the experiment's recorded calls (no provider is called): satisficing replayed on the states in each prompt, and a file of corrections that overrides single decisions. Agreement and Cohen's kappa for each, kept with the results for the run record and Methods.".into(),
        slots: vec![
            opt("agent_type", "Agent type (empty: all that answer with a choice or a number)", "text", ""),
            opt("payoff", "Prompt value that is the payoff, for satisficing (a [reporter] in logos-llm.toml's prompt)", "text", "payoff"),
            opt("init_aspiration", "Starting aspiration (empty: each agent's first payoff)", "number", ""),
            opt("adaptation_rate", "Aspiration adaptation rate", "number", "0.2"),
            opt("utilities", "Each option's utility in the prompt, to pick the best (for example expand=utility-expand, hold=utility-hold)", "text", ""),
            opt("corrections", "Human coding: corrections file, columns run, agent, step, decision", "text", "llm-corrections.csv"),
            opt("seed", "Seed for the rule's random choices", "number", "1"),
            opt("tolerance", "Numbers agree within", "number", "0"),
        ],
        accepts_metrics_list: false,
    }
}

/// A number slot as a Python literal, or `None` when it is empty or not a number.
fn number(item: &AnalysisItem, slot: &str, default: Option<f64>) -> String {
    item.slot(slot, "")
        .parse::<f64>()
        .ok()
        .filter(|x| x.is_finite())
        .or(default)
        .map_or("None".into(), |x| format!("{x:?}"))
}

/// `expand=utility-expand, hold=utility-hold` as a Python dict.
fn utilities(text: &str) -> String {
    let pairs: Vec<String> = text
        .split([',', ';'])
        .filter_map(|p| p.split_once('='))
        .map(|(o, v)| format!("{:?}: {:?}", o.trim(), v.trim()))
        .collect();
    format!("{{{}}}", pairs.join(", "))
}

pub fn cells(item: &AnalysisItem) -> Vec<(String, String)> {
    let code = PY
        .replace("__AGENT__", &format!("{:?}", item.slot("agent_type", "")))
        .replace(
            "__PAYOFF__",
            &format!("{:?}", item.slot("payoff", "payoff")),
        )
        .replace("__INIT__", &number(item, "init_aspiration", None))
        .replace("__RATE__", &number(item, "adaptation_rate", Some(0.2)))
        .replace("__UTILITIES__", &utilities(item.slot("utilities", "")))
        .replace(
            "__CORRECTIONS__",
            &format!("{:?}", item.slot("corrections", "llm-corrections.csv")),
        )
        .replace(
            "__SEED__",
            &format!(
                "{}",
                item.slot("seed", "1").parse::<f64>().unwrap_or(1.0) as i64
            ),
        )
        .replace("__TOLERANCE__", &number(item, "tolerance", Some(0.0)));
    vec![("code".into(), code)]
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::process::Command;

    use super::*;

    fn item(bindings: &[(&str, &str)]) -> AnalysisItem {
        AnalysisItem {
            kind: KIND.into(),
            bindings: bindings
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect::<BTreeMap<_, _>>(),
            ..AnalysisItem::default()
        }
    }

    #[test]
    fn the_settings_become_python_literals() {
        let code = &cells(&item(&[
            ("agent_type", "homesteads"),
            ("payoff", "last-income"),
            ("utilities", "expand = utility-expand; hold=utility-hold"),
            ("seed", "7"),
        ]))[0]
            .1;
        assert!(code.contains("agent_kind = \"homesteads\""), "{code}");
        assert!(code.contains("payoff_name = \"last-income\""));
        assert!(code.contains("init_aspiration = None"));
        assert!(code.contains("adaptation_rate = 0.2"));
        assert!(code.contains(
            "utility_names = {\"expand\": \"utility-expand\", \"hold\": \"utility-hold\"}"
        ));
        assert!(code.contains("corrections_file = \"llm-corrections.csv\""));
        assert!(code.contains("seed = 7\n"));
        assert!(code.contains("tolerance = 0.0"));
        assert!(!code.contains("__"), "a placeholder is left: {code}");
    }

    /// A recorded call as the proxy stores it, from the LLM bridge's `turn` with a choice.
    fn call(run: u64, seq: u64, agent: &str, step: u32, income: f64, reply: &str) -> String {
        let prompt = format!(
            "Your income last year was {income}. Your debt is 3.\n\nAnswer with exactly one of: expand, hold, retire."
        );
        serde_json::json!({
            "run": run, "seq": seq, "provider": "anthropic", "started": "2026-10-30T09:00:00-07:00",
            "elapsedMs": 10.0, "method": "POST", "path": "/v1/messages", "upstream": "https://api.anthropic.com",
            "request": {"model": "m", "max_tokens": 50, "messages": [{"role": "user", "content": prompt}]},
            "status": 200, "response": "{}", "text": reply, "agent": agent, "step": step.to_string(),
            "replayed": true,
        })
        .to_string()
    }

    fn python() -> Option<String> {
        let py = std::env::var("LOGOS_TEST_PYTHON").unwrap_or_else(|_| "python".into());
        Command::new(&py)
            .args(["-c", "import matplotlib"])
            .output()
            .is_ok_and(|o| o.status.success())
            .then_some(py)
    }

    /// From recorded calls only: satisficing replayed on the incomes in the prompts, and the
    /// human corrections, each with its agreement and kappa, written to `llm/agreement.json`.
    #[test]
    fn decisions_are_compared_with_satisficing_and_human_coding() {
        let Some(py) = python() else {
            eprintln!("skipped: no Python with matplotlib");
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("logos-llm.toml"),
            "[agents.homesteads]\nprompt = \"Your income last year was [last-income]. Your debt is [debt].\"\nresponse = \"choice\"\noptions = [\"expand\", \"hold\", \"retire\"]\n",
        )
        .unwrap();
        let results = dir.path().join("results").join("exp");
        std::fs::create_dir_all(results.join("llm")).unwrap();
        // Homestead 1: incomes 10, 12, 4, 11; homestead 2: 5, 5, 9. With the aspiration starting
        // at the first payoff and rate 0.5: h1 keeps (12 >= 11), is unsatisfied at 4 (< 7.5),
        // keeps at 11 (>= 9.25); h2 keeps at 5 (>= 5) and 9 (>= 7).
        let lines = [
            call(1, 1, "homesteads 1", 1, 10.0, "expand"),
            call(1, 2, "homesteads 1", 2, 12.0, "expand"),
            // An unreadable reply and its retry: the retry is the decision.
            call(1, 3, "homesteads 1", 3, 4.0, "I am not sure"),
            call(1, 4, "homesteads 1", 3, 4.0, "Retire."),
            call(1, 5, "homesteads 1", 4, 11.0, "hold"),
            call(1, 6, "homesteads 2", 1, 5.0, "hold"),
            call(1, 7, "homesteads 2", 2, 5.0, "hold"),
            call(1, 8, "homesteads 2", 3, 9.0, "expand"),
        ];
        std::fs::write(
            results.join("llm").join("run-000001.jsonl"),
            lines.join("\n") + "\n",
        )
        .unwrap();
        // The coder disagrees with one decision.
        std::fs::write(
            dir.path().join("llm-corrections.csv"),
            "run,agent,step,decision,note\n1,homesteads 2,3,hold,income rose but nothing says expand\n",
        )
        .unwrap();
        let code = &cells(&item(&[
            ("agent_type", "homesteads"),
            ("payoff", "last-income"),
            ("adaptation_rate", "0.5"),
        ]))[0]
            .1;
        let script = format!("results_dir = {:?}\n{code}", results.to_string_lossy());
        let path = dir.path().join("check.py");
        std::fs::write(&path, script).unwrap();
        let out = Command::new(&py)
            .arg(&path)
            .env("MPLBACKEND", "Agg")
            .output()
            .unwrap();
        let printed = String::from_utf8_lossy(&out.stdout).into_owned();
        assert!(
            out.status.success(),
            "{printed}{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let a: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(results.join("llm").join("agreement.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(a["decisions"], 7, "{a:#}");
        let rule = &a["baselines"][0];
        assert_eq!(rule["baseline"], "satisficing");
        // Five decisions after each agent's first. The rule keeps expand at step 2 (agrees),
        // picks at random at step 3 (unsatisfied, no utilities), keeps retire at step 4 where
        // the agent held (disagrees); h2 keeps hold at 2 (agrees) and at 3, where the agent
        // expanded (disagrees).
        assert_eq!(rule["n"], 5, "{a:#}");
        let agree = rule["agree"].as_u64().unwrap();
        assert!((2..=3).contains(&agree), "{a:#}");
        let human = &a["baselines"][1];
        assert_eq!(human["baseline"], "human coding");
        assert_eq!(human["corrections"], 1);
        assert_eq!(human["n"], 7);
        assert_eq!(human["agree"], 6);
        // Made: expand x3, retire, hold x3; coded: expand x2, retire, hold x4.
        // po = 6/7; pe = (3/7)(2/7) + (1/7)(1/7) + (3/7)(4/7) = 19/49; kappa = (42-19)/(49-19).
        let k = human["kappa"].as_f64().unwrap();
        assert!((k - 23.0 / 30.0).abs() < 1e-3, "{k}");
        assert_eq!(human["byRun"]["1"]["n"], 7);
        assert!(
            printed.contains("human coding: 6 of 7 decisions agree (86%)"),
            "{printed}"
        );
    }

    /// Results without recorded calls (most experiments) get a sentence saying what to do.
    #[test]
    fn without_recorded_calls_it_says_so() {
        let Some(py) = python() else {
            eprintln!("skipped: no Python with matplotlib");
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let code = &cells(&item(&[]))[0].1;
        let path = dir.path().join("check.py");
        std::fs::write(
            &path,
            format!("results_dir = {:?}\n{code}", dir.path().to_string_lossy()),
        )
        .unwrap();
        let out = Command::new(&py)
            .arg(&path)
            .env("MPLBACKEND", "Agg")
            .output()
            .unwrap();
        assert!(out.status.success());
        assert!(String::from_utf8_lossy(&out.stdout).contains("No recorded decisions"));
    }
}
