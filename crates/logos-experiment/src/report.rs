//! The report of a classroom experiment: the model, the parameter and its values, the metrics,
//! the hypothesis and reasoning, the results with their per-value summary and chart, and the
//! answers, with the run seeds and the model's hash in an appendix so an instructor can check
//! the numbers came from the unmodified model. Markdown (charts as SVG files beside it) and a
//! self-contained HTML page, which a browser prints to PDF.

use serde::Serialize;

use crate::classroom::{
    Answer, AssignmentRecord, ChartStyle, FINAL_TICK, FormItem, Notes, Observation, Pick,
    PictureSpec, RunFinal, SEED, Snapshot, SnapshotSpec, Summary, chart_svg, decimals_for,
    fmt_fixed, fmt_number,
};

/// Everything a report says.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub experiment: String,
    /// The model file's name.
    pub model: String,
    /// When the report was made, and when the runs started.
    pub made: String,
    pub runs_started: String,
    pub parameter: String,
    pub values: Vec<String>,
    pub repetitions: u64,
    /// How each run ends, as a phrase: "at tick 1000", "when the model stops itself".
    pub stop: String,
    pub metrics: Vec<String>,
    /// Globals held at one value in every run, as (name, value); locked ones say so.
    pub held: Vec<(String, String, bool)>,
    /// The preset the experiment was made from, and its instructions.
    pub preset: Option<String>,
    pub instructions: String,
    pub notes: Notes,
    pub summary: Option<Summary>,
    pub runs: Vec<RunFinal>,
    /// Each run's random seed, as the run record gives it.
    pub seeds: Vec<(u64, Option<String>)>,
    /// The model's SHA-256 when the runs started, and now.
    pub model_hash: Option<String>,
    pub model_hash_now: Option<String>,
    pub logos_version: String,
    pub engine: String,
    /// For an experiment made from a preset: where the runs deviated from it, which the
    /// report puts first.
    pub assignment: Option<AssignmentRecord>,
    /// Monitors' labels by their reporter, so a metric reads as the monitor does.
    #[serde(default)]
    pub labels: Vec<(String, String)>,
    /// The instructions as the app renders their Markdown (raw HTML in them shown as text, the
    /// pictures inside), for the HTML report; the Markdown report keeps `instructions`.
    #[serde(default)]
    pub instructions_html: Option<String>,
}

impl Report {
    /// A metric's heading: the monitor's label with its reporter, or the reporter.
    fn heading(&self, metric: &str) -> String {
        // A monitor's reporter may wrap over lines where the experiment's metric doesn't.
        let flat = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
        match self
            .labels
            .iter()
            .find(|(r, l)| flat(r) == flat(metric) && l != metric)
        {
            Some((_, l)) => format!("{l} ({metric})"),
            None => metric.to_owned(),
        }
    }
}

fn md_cell(s: &str) -> String {
    s.replace('|', "\\|").replace(['\r', '\n'], " ")
}

fn html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn html_text(s: &str) -> String {
    let t = s.trim();
    if t.is_empty() {
        return "<p class=\"empty\">(not written)</p>".into();
    }
    t.split("\n\n")
        .map(|p| format!("<p>{}</p>", html(p.trim()).replace('\n', "<br>")))
        .collect::<Vec<_>>()
        .join("\n")
}

fn md_text(s: &str) -> String {
    let t = s.trim();
    if t.is_empty() {
        "_(not written)_".into()
    } else {
        t.to_owned()
    }
}

/// Every number metric `m` of `s` has, in the groups' order.
fn numbers(s: &Summary, m: usize) -> Vec<f64> {
    s.groups
        .iter()
        .flat_map(|g| g.points.get(m).into_iter().flatten().flatten().copied())
        .collect()
}

/// The decimals metric `m` of `s` reads well with, from the size of its numbers and their
/// averages (whole numbers can average 4.5).
fn decimals(s: &Summary, m: usize) -> usize {
    let mut all = numbers(s, m);
    all.extend(
        s.groups
            .iter()
            .filter_map(|g| g.stats.get(m).copied().flatten().map(|st| st.mean)),
    );
    decimals_for(&all)
}

/// The decimals of metric `m`'s standard deviations: as its numbers, or two for whole ones.
fn sd_decimals(s: &Summary, m: usize) -> usize {
    let mut all = numbers(s, m);
    all.extend(
        s.groups
            .iter()
            .filter_map(|g| g.stats.get(m).copied().flatten().and_then(|st| st.sd)),
    );
    decimals_for(&all)
}

/// Whether metric `m` of `s` is the same number in every run (or has none): a chart of it says
/// nothing.
fn flat(s: &Summary, m: usize) -> bool {
    let n = numbers(s, m);
    n.windows(2).all(|w| w[0] == w[1])
}

/// The metric of `s` that is `reporter`, its whitespace aside.
fn metric_index(s: &Summary, reporter: &str) -> Option<usize> {
    let flat = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ");
    let r = flat(reporter);
    s.metrics.iter().position(|m| flat(m) == r)
}

/// `x` rounded as metric `m` of `s` reads, or "–".
fn rounded(s: &Summary, m: usize, x: Option<f64>) -> String {
    x.map_or_else(|| "–".into(), |x| fmt_fixed(x, decimals(s, m)))
}

/// One run's value of metric `m`, rounded as the runs' own numbers read: a tick count stays
/// whole even where its averages aren't.
fn one_run(s: &Summary, m: usize, x: Option<f64>) -> String {
    x.map_or_else(
        || "–".into(),
        |x| fmt_fixed(x, decimals_for(&numbers(s, m))),
    )
}

/// The setting a run had for `name`.
fn setting<'a>(r: &'a RunFinal, name: &str) -> &'a str {
    r.settings
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map_or("", |(_, v)| v.as_str())
}

/// A table as rows of cells, with its header: (header, rows).
type Grid = (Vec<String>, Vec<Vec<String>>);

impl Report {
    fn setup_rows(&self) -> Vec<(String, String)> {
        let mut rows = vec![
            ("Model".to_owned(), self.model.clone()),
            ("Experiment".to_owned(), self.experiment.clone()),
        ];
        if let Some(p) = &self.preset {
            rows.push(("Preset".into(), p.clone()));
        }
        rows.push(("Parameter".into(), self.parameter.clone()));
        rows.push(("Values".into(), self.values.join(", ")));
        rows.push(("Runs per value".into(), self.repetitions.to_string()));
        rows.push(("Each run stops".into(), self.stop.clone()));
        rows.push(("Metrics".into(), self.metrics.join("; ")));
        if !self.held.is_empty() {
            rows.push((
                "Held constant".into(),
                self.held
                    .iter()
                    .map(|(n, v, locked)| {
                        format!("{n} = {v}{}", if *locked { " (locked)" } else { "" })
                    })
                    .collect::<Vec<_>>()
                    .join(", "),
            ));
        }
        rows.push(("Runs started".into(), self.runs_started.clone()));
        rows
    }

    /// The runs' table: run, the parameter, each metric's final value.
    fn runs_grid(&self) -> Grid {
        let s = self.summary.as_ref();
        let names: Vec<String> = s.map(|s| s.metrics.clone()).unwrap_or_default();
        let mut header = vec!["Run".to_owned(), self.parameter.clone()];
        header.extend(names.iter().cloned());
        let rows = self
            .runs
            .iter()
            .map(|r| {
                let mut row = vec![r.run.to_string(), setting(r, &self.parameter).to_owned()];
                for (m, _) in names.iter().enumerate() {
                    row.push(if m + 1 == names.len() {
                        r.steps.to_string()
                    } else {
                        let x = r.values.get(m).copied().flatten();
                        match s {
                            Some(s) => one_run(s, m, x),
                            None => x.map_or_else(|| "–".into(), fmt_number),
                        }
                    });
                }
                row
            })
            .collect();
        (header, rows)
    }

    /// The summary of metric `m`: a row per value with n, mean, standard deviation, min, max.
    fn summary_grid(&self, m: usize) -> Option<Grid> {
        let s = self.summary.as_ref()?;
        let header = [&s.parameter, "Runs", "Mean", "SD", "Min", "Max"]
            .map(str::to_owned)
            .to_vec();
        let rows = s
            .groups
            .iter()
            .map(|g| {
                let st = g.stats.get(m).copied().flatten();
                // A value with one run has no spread: its SD stays blank.
                let sd = st
                    .and_then(|x| x.sd)
                    .map_or(String::new(), |x| fmt_fixed(x, sd_decimals(s, m)));
                vec![
                    g.value.clone(),
                    st.map_or("0".into(), |st| st.n.to_string()),
                    rounded(s, m, st.map(|s| s.mean)),
                    sd,
                    rounded(s, m, st.map(|s| s.min)),
                    rounded(s, m, st.map(|s| s.max)),
                ]
            })
            .collect();
        Some((header, rows))
    }

    fn appendix_lines(&self) -> Vec<String> {
        let mut out = Vec::new();
        match (&self.model_hash, &self.model_hash_now) {
            (Some(then), Some(now)) if then == now => out.push(format!(
                "The model file's SHA-256 when the runs started was {then}; the file has the same \
                 hash now."
            )),
            (Some(then), Some(now)) => out.push(format!(
                "The model file's SHA-256 when the runs started was {then}; the file has changed \
                 since (now {now})."
            )),
            (Some(then), None) => out.push(format!(
                "The model file's SHA-256 when the runs started was {then}."
            )),
            (None, Some(now)) => out.push(format!(
                "The runs recorded no hash of the model; the file's SHA-256 now is {now}."
            )),
            (None, None) => out.push("The runs recorded no hash of the model.".into()),
        }
        out.push(format!(
            "Made with Logos {} on {}.",
            self.logos_version, self.engine
        ));
        if self.seeds.iter().any(|(_, s)| s.is_some()) {
            out.push(
                "Each run's seed is below: the same model run with the same seed on the same \
                 engine gives the same numbers, so any run can be checked by running it again."
                    .into(),
            );
        }
        out
    }

    fn seeds_grid(&self) -> Grid {
        let header = vec![
            "Run".to_owned(),
            self.parameter.clone(),
            "Random seed".into(),
        ];
        let rows = self
            .seeds
            .iter()
            .map(|(run, seed)| {
                let value = self
                    .runs
                    .iter()
                    .find(|r| r.run == *run)
                    .map_or("", |r| setting(r, &self.parameter));
                vec![
                    run.to_string(),
                    value.to_owned(),
                    seed.clone().unwrap_or_else(|| "not recorded".into()),
                ]
            })
            .collect();
        (header, rows)
    }

    /// The questions with their answers, the free-form answers last.
    fn answers(&self) -> Vec<(String, String)> {
        self.notes
            .answers
            .iter()
            .map(|a| (a.question.trim().to_owned(), a.answer.clone()))
            .collect()
    }

    /// The report as Markdown; `charts[m]` is the file name of metric `m`'s chart, beside it.
    pub fn markdown(&self, charts: &[Option<String>]) -> String {
        let grid = |(header, rows): Grid| {
            let mut t = format!(
                "| {} |\n|{}|\n",
                header
                    .iter()
                    .map(|h| md_cell(h))
                    .collect::<Vec<_>>()
                    .join(" | "),
                header.iter().map(|_| "---").collect::<Vec<_>>().join("|")
            );
            for r in rows {
                t.push_str(&format!(
                    "| {} |\n",
                    r.iter().map(|c| md_cell(c)).collect::<Vec<_>>().join(" | ")
                ));
            }
            t
        };
        let mut out = format!("# {}\n\n", self.experiment);
        if let Some(a) = &self.assignment {
            let lines = a.lines();
            out.push_str(&format!("**{}**\n\n", lines[0]));
            for l in &lines[1..] {
                out.push_str(&format!("- {l}\n"));
            }
            if lines.len() > 1 {
                out.push('\n');
            }
        }
        out.push_str(&format!("Report made {}.\n\n", self.made));
        if !self.instructions.trim().is_empty() {
            out.push_str(&format!(
                "## Instructions\n\n{}\n\n",
                self.instructions.trim()
            ));
        }
        out.push_str("## The experiment\n\n| | |\n|---|---|\n");
        for (k, v) in self.setup_rows() {
            out.push_str(&format!("| {} | {} |\n", md_cell(&k), md_cell(&v)));
        }
        out.push_str(&format!(
            "\n## Hypothesis\n\n{}\n\n## Reasoning\n\n{}\n\n## Results\n\n",
            md_text(&self.notes.hypothesis),
            md_text(&self.notes.reasoning)
        ));
        if let Some(s) = &self.summary {
            if !s.also_varied.is_empty() {
                out.push_str(&format!(
                    "Other variables also differ between the runs ({}); each value's runs mix \
                     their settings.\n\n",
                    s.also_varied.join(", ")
                ));
            }
            for (m, name) in s.metrics.iter().enumerate() {
                out.push_str(&format!("### {}\n\n", self.heading(name)));
                if let Some(g) = self.summary_grid(m) {
                    out.push_str(&grid(g));
                }
                if let Some(Some(file)) = charts.get(m) {
                    out.push_str(&format!(
                        "\n![{} against {}]({})\n",
                        md_cell(name),
                        md_cell(&s.parameter),
                        file.replace(' ', "%20")
                    ));
                }
                out.push('\n');
            }
        } else {
            out.push_str("_No runs yet._\n\n");
        }
        out.push_str("### Every run\n\n");
        out.push_str(&grid(self.runs_grid()));
        out.push_str("\n## Answers\n\n");
        let answers = self.answers();
        if answers.is_empty() {
            out.push_str("_(none written)_\n\n");
        }
        for (i, (q, a)) in answers.iter().enumerate() {
            let q = if q.is_empty() {
                format!("Answer {}", i + 1)
            } else {
                q.clone()
            };
            out.push_str(&format!("**{}**\n\n{}\n\n", q, md_text(a)));
        }
        out.push_str("## Appendix: checking the numbers\n\n");
        for l in self.appendix_lines() {
            out.push_str(&format!("{l}\n\n"));
        }
        out.push_str(&grid(self.seeds_grid()));
        out
    }

    /// The report as one HTML page, its charts inline.
    pub fn html(&self) -> String {
        let grid = |(header, rows): Grid, class: &str| {
            let mut t = format!(
                "<table class=\"{class}\"><thead><tr>{}</tr></thead><tbody>\n",
                header
                    .iter()
                    .map(|h| format!("<th>{}</th>", html(h)))
                    .collect::<String>()
            );
            for r in rows {
                t.push_str(&format!(
                    "<tr>{}</tr>\n",
                    r.iter()
                        .map(|c| format!("<td>{}</td>", html(c)))
                        .collect::<String>()
                ));
            }
            t.push_str("</tbody></table>\n");
            t
        };
        let mut out = format!(
            "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
             <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
             <title>{}</title>\n<style>{STYLE}</style>\n</head>\n<body>\n<main>\n<h1>{}</h1>\n\
             <p class=\"made\">Report made {}.</p>\n",
            html(&self.experiment),
            html(&self.experiment),
            html(&self.made)
        );
        if let Some(a) = &self.assignment {
            let lines = a.lines();
            let class = if a.deviations.is_empty() {
                "deviations none"
            } else {
                "deviations"
            };
            out.push_str(&format!(
                "<section class=\"{class}\"><p><strong>{}</strong></p>",
                html(&lines[0])
            ));
            if lines.len() > 1 {
                out.push_str("<ul>");
                for l in &lines[1..] {
                    out.push_str(&format!("<li>{}</li>", html(l)));
                }
                out.push_str("</ul>");
            }
            out.push_str("</section>\n");
        }
        if let Some(rendered) = self
            .instructions_html
            .as_deref()
            .filter(|h| !h.trim().is_empty())
        {
            out.push_str(&format!(
                "<h2>Instructions</h2>\n<div class=\"instructions\">{rendered}</div>\n"
            ));
        } else if !self.instructions.trim().is_empty() {
            out.push_str(&format!(
                "<h2>Instructions</h2>\n{}\n",
                html_text(&self.instructions)
            ));
        }
        out.push_str("<h2>The experiment</h2>\n<table class=\"setup\"><tbody>\n");
        for (k, v) in self.setup_rows() {
            out.push_str(&format!(
                "<tr><th>{}</th><td>{}</td></tr>\n",
                html(&k),
                html(&v)
            ));
        }
        out.push_str("</tbody></table>\n");
        out.push_str(&format!(
            "<h2>Hypothesis</h2>\n{}\n<h2>Reasoning</h2>\n{}\n<h2>Results</h2>\n",
            html_text(&self.notes.hypothesis),
            html_text(&self.notes.reasoning)
        ));
        if let Some(s) = &self.summary {
            if !s.also_varied.is_empty() {
                out.push_str(&format!(
                    "<p>Other variables also differ between the runs ({}); each value's runs mix \
                     their settings.</p>\n",
                    html(&s.also_varied.join(", "))
                ));
            }
            for (m, name) in s.metrics.iter().enumerate() {
                out.push_str(&format!(
                    "<section class=\"metric\">\n<h3>{}</h3>\n",
                    html(&self.heading(name))
                ));
                if let Some(g) = self.summary_grid(m) {
                    out.push_str(&grid(g, "summary"));
                }
                if let Some(svg) = chart_svg(s, m, ChartStyle::PRINT) {
                    out.push_str(&format!("<figure>{svg}</figure>\n"));
                }
                out.push_str("</section>\n");
            }
        } else {
            out.push_str("<p class=\"empty\">No runs yet.</p>\n");
        }
        out.push_str("<h3>Every run</h3>\n");
        out.push_str(&grid(self.runs_grid(), "runs"));
        out.push_str("<h2>Answers</h2>\n");
        let answers = self.answers();
        if answers.is_empty() {
            out.push_str("<p class=\"empty\">(none written)</p>\n");
        }
        for (i, (q, a)) in answers.iter().enumerate() {
            let q = if q.is_empty() {
                format!("Answer {}", i + 1)
            } else {
                q.clone()
            };
            out.push_str(&format!(
                "<h3 class=\"question\">{}</h3>\n{}\n",
                html(&q),
                html_text(a)
            ));
        }
        out.push_str("<h2>Appendix: checking the numbers</h2>\n");
        for l in self.appendix_lines() {
            out.push_str(&format!("<p>{}</p>\n", html(&l)));
        }
        out.push_str(&grid(self.seeds_grid(), "seeds"));
        out.push_str("</main>\n</body>\n</html>\n");
        out
    }
}

/// The whole assignment with the student's work, read like the instructor's document
/// filled in: the title and instructions, then each part with its instructions and the work.
/// A part whose document had a form to fill in has it filled in where the document put
/// it: the choices, the notes, the runs' values and the answers; Logos's charts and the other
/// measures follow the parts as an appendix. A part without one lays out the choice, the notes,
/// the results and each answer under its question.
#[derive(Debug, Clone, Default)]
pub struct WorkedAssignment {
    pub title: String,
    pub student: String,
    /// When the document was made, and how: "Exported", "Submitted".
    pub made: String,
    pub made_how: String,
    /// The instructions as the app renders their Markdown.
    pub instructions_html: String,
    /// Who made the assignment, and the model's credit: a line each at the end.
    pub author: String,
    pub credit: String,
    pub parts: Vec<WorkedPart>,
}

/// One part of a [`WorkedAssignment`].
#[derive(Debug, Clone, Default)]
pub struct WorkedPart {
    pub name: String,
    pub instructions_html: String,
    /// The questions the part asks.
    pub questions: Vec<String>,
    pub work: Work,
    /// The document's form for the part, in its order; empty for the plain layout.
    pub form: Vec<FormItem>,
    /// The part's picks: the variable to record, the hypothesis to support.
    pub picks: Vec<Pick>,
    /// In an experiment part, the pictures of the view it asks for, and those taken of its
    /// newest runs, each with its picture as a `data:` address.
    pub pictures: Vec<PictureSpec>,
    pub taken: Vec<(Snapshot, String)>,
    /// The pictures none of the runs can give: "run 1 ended at tick 45, before tick 100".
    pub missed: Vec<String>,
    /// The part keeps the hypothesis once the runs start: one changed since shows, with both.
    pub keep_hypothesis: bool,
}

/// What the student has done in a part.
#[derive(Debug, Clone, Default)]
pub enum Work {
    #[default]
    NotStarted,
    /// An experiment set up from the part, with its newest results if it ran; `chosen` is the
    /// setting the student chose to vary.
    Experiment {
        report: Box<Report>,
        chosen: Option<String>,
    },
    /// An observation part: the moments it names, the snapshots taken, and their pictures as
    /// `data:` addresses by file name.
    Observe {
        moments: Vec<SnapshotSpec>,
        observation: Observation,
        pictures: std::collections::BTreeMap<String, String>,
    },
}

/// The questions with the answers given to them (an answer is a question's when its question is
/// the same text), then the answers to questions of the student's own.
fn answered(questions: &[String], answers: &[Answer]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = questions
        .iter()
        .map(|q| {
            let a = answers.iter().find(|a| &a.question == q);
            (q.clone(), a.map(|a| a.answer.clone()).unwrap_or_default())
        })
        .collect();
    out.extend(
        answers
            .iter()
            .filter(|a| !questions.contains(&a.question))
            .filter(|a| !a.question.trim().is_empty() || !a.answer.trim().is_empty())
            .map(|a| (a.question.clone(), a.answer.clone())),
    );
    out
}

/// Each question as a heading with its answer under it; an empty answer says so.
fn questions_html(qa: &[(String, String)]) -> String {
    let mut out = String::new();
    for (i, (q, a)) in qa.iter().enumerate() {
        let q = q.trim();
        let q = if q.is_empty() {
            format!("Answer {}", i + 1)
        } else {
            q.to_owned()
        };
        let a = if a.trim().is_empty() {
            "<p class=\"missing\">Not answered.</p>".to_owned()
        } else {
            html_text(a)
        };
        out.push_str(&format!(
            "<div class=\"qa\"><p class=\"question\">{}</p>\n<div class=\"answer\">{a}</div></div>\n",
            html(&q)
        ));
    }
    out
}

/// The hypothesis or reasoning: its label, and the text or that it isn't written.
fn note_html(label: &str, text: &str) -> String {
    let body = if text.trim().is_empty() {
        "<p class=\"missing\">Not written.</p>".to_owned()
    } else {
        html_text(text)
    };
    format!(
        "<div class=\"qa\"><p class=\"question\">{}</p>\n<div class=\"answer\">{body}</div></div>\n",
        html(label)
    )
}

/// A short field of the form on one line: "Parameter Chosen (): food-value".
fn field_html(label: &str, value: &str) -> String {
    let v = if value.trim().is_empty() {
        "<span class=\"missing\">Not given.</span>".to_owned()
    } else {
        html(value.trim())
    };
    format!(
        "<p class=\"field\"><strong>{}:</strong> {v}</p>\n",
        html(label.trim().trim_end_matches(':'))
    )
}

/// A CSS string holding `s`.
fn css_string(s: &str) -> String {
    format!(
        "\"{}\"",
        s.replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace(['\n', '\r'], " ")
    )
}

/// Where the runs' changes from the assignment are listed, first in a part; nothing when none.
fn deviations_html(r: &Report) -> String {
    let Some(a) = r.assignment.as_ref().filter(|a| !a.deviations.is_empty()) else {
        return String::new();
    };
    let lines = a.lines();
    let mut out = format!(
        "<section class=\"deviations\"><p><strong>{}</strong></p><ul>",
        html(&lines[0])
    );
    for l in &lines[1..] {
        out.push_str(&format!("<li>{}</li>", html(l)));
    }
    out.push_str("</ul></section>\n");
    out
}

/// `label` with its first number made `n`: "Variable value for Result 1" for the second run
/// reads "... Result 2"; without a number, `n` is added.
fn renumber(label: &str, n: usize) -> String {
    match label.find(|c: char| c.is_ascii_digit()) {
        Some(at) => {
            let end = label[at..]
                .find(|c: char| !c.is_ascii_digit())
                .map_or(label.len(), |e| at + e);
            format!("{}{n}{}", &label[..at], &label[end..])
        }
        None => format!("{} {n}", label.trim_end()),
    }
}

impl WorkedAssignment {
    /// The document as one HTML page, its charts and pictures inside, to save or print. Printed,
    /// each page carries the student and the title at the top and its number at the bottom.
    pub fn html(&self) -> String {
        let who = self.student.trim();
        let running = if who.is_empty() {
            self.title.clone()
        } else {
            format!("{who} · {}", self.title)
        };
        let page = format!(
            "@page{{margin:18mm;@top-left{{content:{};font:9pt system-ui,sans-serif;color:#59636e}}\
             @bottom-right{{content:\"Page \" counter(page) \" of \" counter(pages);\
             font:9pt system-ui,sans-serif;color:#59636e}}}}",
            css_string(&running)
        );
        let mut out = format!(
            "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
             <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
             <title>{}</title>\n<style>{STYLE}{WORKED_STYLE}{page}</style>\n</head>\n<body>\n<main>\n\
             <h1>{}</h1>\n",
            html(&self.title),
            html(&self.title),
        );
        let by = if who.is_empty() {
            String::new()
        } else {
            format!("{} · ", html(who))
        };
        let how = if self.made_how.trim().is_empty() {
            String::new()
        } else {
            format!("{} ", html(self.made_how.trim()))
        };
        out.push_str(&format!(
            "<p class=\"made\">{by}{how}{}</p>\n",
            html(&self.made)
        ));
        if !self.instructions_html.trim().is_empty() {
            out.push_str(&format!(
                "<div class=\"instructions\">{}</div>\n",
                self.instructions_html
            ));
        }
        // The date alone, for the form's "Name, Date".
        let date = self.made.split_whitespace().next().unwrap_or_default();
        for (i, p) in self.parts.iter().enumerate() {
            out.push_str(&p.html(i + 1, who, date));
        }
        let appendix: String = self
            .parts
            .iter()
            .filter_map(WorkedPart::appendix_html)
            .collect();
        if !appendix.is_empty() {
            out.push_str(
                "<section class=\"appendix\">\n<h2>Appendix: the results in Logos</h2>\n\
                 <p class=\"note\">Every measure Logos recorded that changed between the runs, each \
                 run's value and a chart of it against the setting varied: each dot is a run, the \
                 bar and the dashed line its value's average.</p>\n",
            );
            out.push_str(&appendix);
            out.push_str("</section>\n");
        }
        if !self.author.trim().is_empty() || !self.credit.trim().is_empty() {
            out.push_str("<footer class=\"credit\">");
            if !self.author.trim().is_empty() {
                out.push_str(&format!(
                    "<p>Assignment by {}</p>",
                    html(self.author.trim())
                ));
            }
            if !self.credit.trim().is_empty() {
                out.push_str(&format!("<p>{}</p>", html(self.credit.trim())));
            }
            out.push_str("</footer>\n");
        }
        out.push_str("</main>\n</body>\n</html>\n");
        out
    }
}

impl WorkedPart {
    fn html(&self, number: usize, who: &str, date: &str) -> String {
        let done = match &self.work {
            Work::NotStarted => false,
            Work::Experiment { report, .. } => !report.runs.is_empty(),
            Work::Observe { observation, .. } => !observation.snapshots.is_empty(),
        };
        let mut out = format!(
            "<section class=\"part\">\n<h2>{number}. {}{}</h2>\n",
            html(&self.name),
            if done {
                ""
            } else {
                " <span class=\"status\">Not done</span>"
            }
        );
        if !self.instructions_html.trim().is_empty() {
            out.push_str(&format!(
                "<div class=\"instructions\">{}</div>\n",
                self.instructions_html
            ));
        }
        match &self.work {
            Work::NotStarted if !self.form.is_empty() => {
                out.push_str("<p class=\"missing\">Not started.</p>\n");
                out.push_str(&self.form_html(None, None, who, date));
            }
            Work::NotStarted => {
                out.push_str("<p class=\"missing\">Not started.</p>\n");
                out.push_str(&self.pictures_html(None, ""));
                out.push_str(&questions_html(&answered(&self.questions, &[])));
            }
            Work::Experiment { report, chosen } if !self.form.is_empty() => {
                out.push_str(&self.kept_html(report));
                out.push_str(&self.form_html(Some(report), chosen.as_deref(), who, date))
            }
            Work::Experiment { report, chosen } => {
                out.push_str(&self.kept_html(report));
                out.push_str(&report.worked_html(
                    chosen.as_deref(),
                    &self.questions,
                    &self.pictures_html(Some(report), ""),
                ));
            }
            Work::Observe {
                moments,
                observation,
                pictures,
            } => out.push_str(&observed_html(
                moments,
                observation,
                pictures,
                &self.questions,
            )),
        }
        out.push_str("</section>\n");
        out
    }

    /// In a part that keeps the hypothesis once the runs start, a note when it was changed
    /// afterwards, with the hypothesis and reasoning as they were at Run; else nothing.
    fn kept_html(&self, r: &Report) -> String {
        let Some(a) = r
            .assignment
            .as_ref()
            .filter(|a| self.keep_hypothesis && a.notes_changed(&r.notes))
        else {
            return String::new();
        };
        format!(
            "<section class=\"deviations\"><p><strong>The hypothesis or reasoning was changed after the runs \
             started.</strong> When they started, the hypothesis was “{}” and the reasoning “{}”.</p></section>\n",
            html(a.hypothesis.as_deref().unwrap_or("").trim()),
            html(a.reasoning.as_deref().unwrap_or("").trim())
        )
    }

    /// The pictures of the view the part asks for, under `label` (the document's words)
    /// or "Pictures of the view": each taken with its run's setting and seed, its tick and the
    /// monitors; those not taken yet say so. Nothing when the part asks for none.
    fn pictures_html(&self, r: Option<&Report>, label: &str) -> String {
        if self.pictures.is_empty() && self.taken.is_empty() {
            return String::new();
        }
        let label = label.trim();
        let mut out = format!(
            "<section class=\"pictures\">\n<h3>{}</h3>\n",
            html(if label.is_empty() {
                "Pictures of the view"
            } else {
                label
            })
        );
        if self.taken.is_empty() && self.missed.is_empty() {
            let asked: Vec<String> = self.pictures.iter().map(PictureSpec::text).collect();
            let why = if r.is_some_and(|r| !r.runs.is_empty()) {
                "Not taken yet"
            } else {
                "Not run yet"
            };
            out.push_str(&format!(
                "<p class=\"missing\">{why}: {}.</p>\n",
                html(&asked.join("; "))
            ));
        }
        for (s, src) in &self.taken {
            let mut about: Vec<String> = s
                .settings
                .iter()
                .filter(|l| r.is_none_or(|r| r.parameter.is_empty() || l.name == r.parameter))
                .map(|l| format!("{} {}", l.name, l.value))
                .collect();
            if let Some(seed) = s.seed {
                about.push(format!("{SEED} {seed}"));
            }
            out.push_str(&format!(
                "<section class=\"snapshot\">\n<h4>{} <span class=\"tick\">{}</span></h4>\n",
                html(&s.name),
                html(&about.join(", "))
            ));
            if !src.is_empty() {
                out.push_str(&format!(
                    "<figure><img alt=\"The view at tick {}\" src=\"{src}\"></figure>\n",
                    fmt_number(s.tick)
                ));
            }
            if !s.monitors.is_empty() {
                out.push_str("<table class=\"setup\"><tbody>");
                for m in &s.monitors {
                    out.push_str(&format!(
                        "<tr><th>{}</th><td>{}</td></tr>",
                        html(&m.label),
                        html(&m.text)
                    ));
                }
                out.push_str("</tbody></table>\n");
            }
            out.push_str("</section>\n");
        }
        if !self.missed.is_empty() {
            out.push_str(&format!(
                "<p class=\"note\">No picture where {}.</p>\n",
                html(&self.missed.join("; "))
            ));
        }
        out.push_str("</section>\n");
        out
    }

    /// The picks and form as a preset, for its lookups.
    fn preset(&self) -> crate::classroom::Preset {
        crate::classroom::Preset {
            picks: self.picks.clone(),
            form: self.form.clone(),
            ..Default::default()
        }
    }

    /// The metric of `s` the student chose to record, and whether they chose it: without a
    /// choice, the first metric that changes stands in.
    fn measure(&self, s: &Summary, answers: &[Answer]) -> Option<(usize, bool)> {
        if let Some(m) = self
            .preset()
            .measure_chosen(answers)
            .and_then(|r| metric_index(s, &r))
        {
            return Some((m, true));
        }
        let ticks = s.metrics.len().saturating_sub(1);
        (0..ticks)
            .find(|m| !flat(s, *m))
            .or((ticks > 0).then_some(0))
            .map(|m| (m, false))
    }

    /// A metric's name in the document's words, with its reporter; else as the report heads it.
    fn metric_name(&self, r: &Report, metric: &str) -> String {
        match self.preset().wording(metric) {
            Some(w) if w != metric => format!("{w} ({metric})"),
            Some(w) => w,
            None => r.heading(metric),
        }
    }

    /// The document's form filled in: each field, table and question where it put them. The
    /// notes and answers the form has no place for follow it.
    fn form_html(&self, r: Option<&Report>, chosen: Option<&str>, who: &str, date: &str) -> String {
        let mut out = r.map(deviations_html).unwrap_or_default();
        let no_notes = Notes::default();
        let notes = r.map_or(&no_notes, |r| &r.notes);
        let answer = |q: &str| {
            notes
                .answers
                .iter()
                .find(|a| a.question == q)
                .map(|a| a.answer.clone())
                .unwrap_or_default()
        };
        let s = r
            .and_then(|r| r.summary.as_ref().filter(|_| !r.runs.is_empty()))
            .filter(|s| !s.groups.is_empty());
        let picked = |q: &str| self.picks.iter().any(|k| k.question == q);
        let (mut hypothesis, mut reasoning) = (false, false);
        let mut placed: Vec<&str> = Vec::new();
        // The pictures go where the document asks for them, else after its tables of results,
        // else after the form.
        let pictures_after = if self
            .form
            .iter()
            .any(|f| matches!(f, FormItem::Pictures { .. }))
        {
            None
        } else {
            self.form
                .iter()
                .rposition(|f| matches!(f, FormItem::Runs { .. } | FormItem::Grid { .. }))
                .or(Some(self.form.len().saturating_sub(1)))
        };
        for (i, item) in self.form.iter().enumerate() {
            match item {
                FormItem::Field {
                    label,
                    fills,
                    question,
                } => match fills.as_str() {
                    "name" => {
                        let v = if who.is_empty() {
                            String::new()
                        } else {
                            format!("{who}, {date}")
                        };
                        out.push_str(&field_html(label, &v));
                    }
                    "parameter" => {
                        let v = match r {
                            Some(r) if !r.parameter.is_empty() => {
                                let name = chosen.unwrap_or(&r.parameter);
                                if r.values.is_empty() {
                                    name.to_owned()
                                } else {
                                    format!("{name} (values {})", r.values.join(", "))
                                }
                            }
                            _ => String::new(),
                        };
                        out.push_str(&field_html(label, &v));
                    }
                    "hypothesis" => {
                        hypothesis = true;
                        out.push_str(&note_html(label, &notes.hypothesis));
                    }
                    "reasoning" => {
                        reasoning = true;
                        out.push_str(&note_html(label, &notes.reasoning));
                    }
                    _ => {
                        let q = if question.is_empty() { label } else { question };
                        placed.push(q.as_str());
                        let a = answer(q);
                        // A choice or a short answer reads on its line; a longer one under it.
                        if picked(q) || !a.contains('\n') && a.chars().count() <= 80 {
                            out.push_str(&field_html(label, &a));
                        } else {
                            out.push_str(&questions_html(&[(label.clone(), a)]));
                        }
                    }
                },
                FormItem::Runs { columns, rows } => match (r, s) {
                    (Some(r), Some(s)) => out.push_str(&self.runs_table(r, s, columns, rows)),
                    _ => out.push_str(
                        "<p class=\"missing\">Not run yet: this table fills in from the runs.</p>\n",
                    ),
                },
                FormItem::Grid {
                    corner,
                    columns,
                    rows,
                    reporters,
                } => match s {
                    Some(s) => out.push_str(&grid_table(s, corner, columns, rows, reporters)),
                    None => out.push_str(
                        "<p class=\"missing\">Not run yet: this table fills in from the runs.</p>\n",
                    ),
                },
                FormItem::Question { question } => {
                    placed.push(question.as_str());
                    out.push_str(&questions_html(&[(question.clone(), answer(question))]));
                }
                FormItem::Pictures { label } => out.push_str(&self.pictures_html(r, label)),
            }
            if pictures_after == Some(i) {
                out.push_str(&self.pictures_html(r, ""));
            }
        }
        // What the student wrote that the form has no place for.
        if !hypothesis && !notes.hypothesis.trim().is_empty() {
            out.push_str(&note_html("Hypothesis", &notes.hypothesis));
        }
        if !reasoning && !notes.reasoning.trim().is_empty() {
            out.push_str(&note_html("Reasoning", &notes.reasoning));
        }
        let rest: Vec<String> = self
            .questions
            .iter()
            .filter(|q| !placed.contains(&q.as_str()))
            .cloned()
            .collect();
        let extra: Vec<Answer> = notes
            .answers
            .iter()
            .filter(|a| !placed.contains(&a.question.as_str()))
            .cloned()
            .collect();
        out.push_str(&questions_html(&answered(&rest, &extra)));
        out
    }

    /// The table of each run's value of the chosen variable, a column per value of the
    /// parameter with the document's labels, and their average.
    fn runs_table(&self, r: &Report, s: &Summary, columns: &[String], rows: &[String]) -> String {
        let Some((m, chose)) = self.measure(s, &r.notes.answers) else {
            return "<p class=\"missing\">No measure was recorded.</p>\n".into();
        };
        let average = |t: &str| {
            let t = t.to_lowercase();
            t.contains("average") || t.contains("mean")
        };
        let results: Vec<&String> = rows.iter().filter(|x| !average(x)).collect();
        let avg = rows
            .iter()
            .find(|x| average(x))
            .cloned()
            .unwrap_or_else(|| "Average".into());
        let reps = s
            .groups
            .iter()
            .map(|g| g.points.get(m).map_or(0, Vec::len))
            .max()
            .unwrap_or(0);
        let d = decimals(s, m);
        let name = self.metric_name(r, &s.metrics[m]);
        let mut out = format!(
            "<table class=\"form-table\"><caption>{}{}</caption><thead><tr><th></th>",
            html(&name),
            if chose {
                ""
            } else {
                " <span class=\"missing\">(no variable chosen: the first that changes)</span>"
            }
        );
        for (k, g) in s.groups.iter().enumerate() {
            let head = match columns.get(k) {
                Some(c) if !c.trim().is_empty() => format!("{} {}", c.trim(), g.value),
                _ => format!("{} = {}", s.parameter, g.value),
            };
            out.push_str(&format!("<th>{}</th>", html(&head)));
        }
        out.push_str("</tr></thead><tbody>\n");
        for i in 0..reps {
            let label = match results.get(i) {
                Some(l) => (*l).clone(),
                None => renumber(results.first().map_or("Result 1", |l| l.as_str()), i + 1),
            };
            out.push_str(&format!("<tr><th>{}</th>", html(&label)));
            for g in &s.groups {
                let x = g.points.get(m).and_then(|p| p.get(i)).copied().flatten();
                out.push_str(&format!(
                    "<td>{}</td>",
                    x.map_or(String::new(), |x| fmt_fixed(x, d))
                ));
            }
            out.push_str("</tr>\n");
        }
        out.push_str(&format!("<tr class=\"average\"><th>{}</th>", html(&avg)));
        for g in &s.groups {
            let mean = g.stats.get(m).copied().flatten().map(|st| st.mean);
            out.push_str(&format!(
                "<td>{}</td>",
                mean.map_or(String::new(), |x| fmt_fixed(x, d))
            ));
        }
        out.push_str("</tr>\n</tbody></table>\n");
        out
    }

    /// The part's results in full, for the appendix: each run's value of every measure that
    /// changed, and a chart of each, the chosen one first. Only for a part with a form, run.
    fn appendix_html(&self) -> Option<String> {
        let Work::Experiment { report: r, .. } = &self.work else {
            return None;
        };
        if self.form.is_empty() || r.runs.is_empty() {
            return None;
        }
        let s = r.summary.as_ref()?;
        let has_ticks = s.metrics.iter().any(|m| m.trim() == "ticks");
        let mut shown: Vec<usize> = (0..s.metrics.len())
            .filter(|&m| !flat(s, m) && !(has_ticks && s.metrics[m] == FINAL_TICK))
            .collect();
        if let Some((first, true)) = self.measure(s, &r.notes.answers)
            && let Some(at) = shown.iter().position(|&m| m == first)
        {
            shown.remove(at);
            shown.insert(0, first);
        }
        let same: Vec<String> = (0..s.metrics.len())
            .filter(|&m| flat(s, m) && !(has_ticks && s.metrics[m] == FINAL_TICK))
            .map(|m| {
                let value = numbers(s, m)
                    .first()
                    .map_or("no number".into(), |x| fmt_fixed(*x, decimals(s, m)));
                format!("{} ({value})", self.metric_name(r, &s.metrics[m]))
            })
            .collect();
        let mut out = format!(
            "<section class=\"appendix-part\">\n<h3>{}: {} against each measure</h3>\n",
            html(&self.name),
            html(&s.parameter)
        );
        out.push_str("<table class=\"runs\"><thead><tr><th>Run</th>");
        out.push_str(&format!("<th>{}</th>", html(&s.parameter)));
        for &m in &shown {
            out.push_str(&format!(
                "<th>{}</th>",
                html(&self.metric_name(r, &s.metrics[m]))
            ));
        }
        out.push_str("</tr></thead><tbody>\n");
        for g in &s.groups {
            for (i, run) in g.runs.iter().enumerate() {
                out.push_str(&format!("<tr><td>{run}</td><td>{}</td>", html(&g.value)));
                for &m in &shown {
                    let x = g.points.get(m).and_then(|p| p.get(i)).copied().flatten();
                    out.push_str(&format!("<td>{}</td>", one_run(s, m, x)));
                }
                out.push_str("</tr>\n");
            }
        }
        out.push_str("</tbody></table>\n");
        if !same.is_empty() {
            out.push_str(&format!(
                "<p class=\"note\">The same in every run, so not charted: {}.</p>\n",
                html(&same.join("; "))
            ));
        }
        for &m in &shown {
            if let Some(svg) = chart_svg(s, m, ChartStyle::PRINT) {
                out.push_str(&format!(
                    "<figure><figcaption>{}</figcaption>{svg}</figure>\n",
                    html(&self.metric_name(r, &s.metrics[m]))
                ));
            }
        }
        out.push_str("</section>\n");
        Some(out)
    }
}

/// A grid of measures (rows) by the parameter's values (columns), each cell the runs' average at
/// that value, as the document's grid has the student fill it in.
fn grid_table(
    s: &Summary,
    corner: &str,
    columns: &[String],
    rows: &[String],
    reporters: &[String],
) -> String {
    // The document's column labels when they name the values run ("1 forager" for 1).
    let number_in = |label: &str, value: &str| {
        let v = value.trim().parse::<f64>().ok();
        v.is_some()
            && label
                .split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))
                .any(|w| w.parse::<f64>().ok() == v)
    };
    let own = columns.len() == s.groups.len()
        && s.groups
            .iter()
            .zip(columns)
            .all(|(g, c)| number_in(c, &g.value));
    let mut out = format!(
        "<table class=\"form-table grid\"><thead><tr><th>{}</th>",
        html(corner)
    );
    for (k, g) in s.groups.iter().enumerate() {
        let head = if own {
            columns[k].clone()
        } else {
            format!("{} = {}", s.parameter, g.value)
        };
        out.push_str(&format!("<th>{}</th>", html(&head)));
    }
    out.push_str("</tr></thead><tbody>\n");
    for (i, label) in rows.iter().enumerate() {
        out.push_str(&format!("<tr><th>{}</th>", html(label)));
        let m = reporters.get(i).and_then(|r| metric_index(s, r));
        for g in &s.groups {
            let cell = m.map_or_else(
                || "–".to_owned(),
                |m| rounded(s, m, g.stats.get(m).copied().flatten().map(|st| st.mean)),
            );
            out.push_str(&format!("<td>{cell}</td>"));
        }
        out.push_str("</tr>\n");
    }
    out.push_str("</tbody></table>\n");
    out
}

impl Report {
    /// A part's work in the whole assignment: the choice, the hypothesis and reasoning, the
    /// results (each metric's summary and chart), the pictures of the view the part asks for, and
    /// the answers under their questions. Seeds
    /// and hashes stay in the part's own report; deviations, if any, show first. A measure the
    /// same in every run is named, not charted.
    fn worked_html(&self, chosen: Option<&str>, questions: &[String], pictures: &str) -> String {
        let mut out = deviations_html(self);
        if !self.parameter.is_empty() {
            let what = match chosen {
                Some(c) => format!("You chose to vary <code>{}</code>", html(c)),
                None => format!("Varied <code>{}</code>", html(&self.parameter)),
            };
            let values = if self.values.is_empty() {
                String::new()
            } else {
                format!(": {}", html(&self.values.join(", ")))
            };
            out.push_str(&format!(
                "<p class=\"choice\">{what}{values}; {} run{} per value, each stopping {}.</p>\n",
                self.repetitions,
                if self.repetitions == 1 { "" } else { "s" },
                html(&self.stop)
            ));
        }
        out.push_str(&note_html("Hypothesis", &self.notes.hypothesis));
        out.push_str(&note_html("Reasoning", &self.notes.reasoning));
        out.push_str("<h3>Results</h3>\n");
        match &self.summary {
            Some(s) if !self.runs.is_empty() => {
                let has_ticks = s.metrics.iter().any(|m| m.trim() == "ticks");
                let mut same = Vec::new();
                for (m, name) in s.metrics.iter().enumerate() {
                    if has_ticks && name == FINAL_TICK {
                        continue;
                    }
                    if flat(s, m) {
                        let value = numbers(s, m)
                            .first()
                            .map_or("no number".into(), |x| fmt_fixed(*x, decimals(s, m)));
                        same.push(format!("{} ({value})", self.heading(name)));
                        continue;
                    }
                    out.push_str(&format!(
                        "<section class=\"metric\">\n<h4>{}</h4>\n",
                        html(&self.heading(name))
                    ));
                    if let Some((header, rows)) = self.summary_grid(m) {
                        out.push_str(&format!(
                            "<table class=\"summary\"><thead><tr>{}</tr></thead><tbody>\n",
                            header
                                .iter()
                                .map(|h| format!("<th>{}</th>", html(h)))
                                .collect::<String>()
                        ));
                        for r in rows {
                            out.push_str(&format!(
                                "<tr>{}</tr>\n",
                                r.iter()
                                    .map(|c| format!("<td>{}</td>", html(c)))
                                    .collect::<String>()
                            ));
                        }
                        out.push_str("</tbody></table>\n");
                    }
                    if let Some(svg) = chart_svg(s, m, ChartStyle::PRINT) {
                        out.push_str(&format!("<figure>{svg}</figure>\n"));
                    }
                    out.push_str("</section>\n");
                }
                if !same.is_empty() {
                    out.push_str(&format!(
                        "<p class=\"note\">The same in every run, so not charted: {}.</p>\n",
                        html(&same.join("; "))
                    ));
                }
            }
            _ => out.push_str("<p class=\"missing\">Not run yet.</p>\n"),
        }
        // The pictures the part asks for, under the results.
        out.push_str(pictures);
        out.push_str(&questions_html(&answered(questions, &self.notes.answers)));
        out
    }
}

/// An observation part's work: each snapshot with its picture, tick, monitors, note and answers,
/// the moments the part names that have no snapshot yet, then the part's questions.
fn observed_html(
    moments: &[SnapshotSpec],
    o: &Observation,
    pictures: &std::collections::BTreeMap<String, String>,
    questions: &[String],
) -> String {
    let mut out = String::new();
    if o.snapshots.is_empty() {
        out.push_str("<p class=\"missing\">No snapshots taken yet.</p>\n");
    }
    for s in &o.snapshots {
        out.push_str(&format!(
            "<section class=\"snapshot\">\n<h3>{} <span class=\"tick\">tick {}</span></h3>\n",
            html(&s.name),
            fmt_number(s.tick)
        ));
        if let Some(src) = pictures.get(&s.picture) {
            out.push_str(&format!(
                "<figure><img alt=\"The view at tick {}\" src=\"{src}\"></figure>\n",
                fmt_number(s.tick)
            ));
        }
        if !s.monitors.is_empty() {
            out.push_str("<table class=\"setup\"><tbody>");
            for m in &s.monitors {
                out.push_str(&format!(
                    "<tr><th>{}</th><td>{}</td></tr>",
                    html(&m.label),
                    html(&m.text)
                ));
            }
            out.push_str("</tbody></table>\n");
        }
        if !s.note.trim().is_empty() {
            out.push_str(&note_html("Note", &s.note));
        }
        let asked: Vec<String> = moments
            .iter()
            .find(|m| m.name == s.name)
            .map(|m| m.questions.clone())
            .unwrap_or_default();
        out.push_str(&questions_html(&answered(&asked, &s.answers)));
        out.push_str("</section>\n");
    }
    for m in moments
        .iter()
        .filter(|m| !o.snapshots.iter().any(|s| s.name == m.name))
    {
        out.push_str(&format!(
            "<section class=\"snapshot\">\n<h3>{} <span class=\"status\">No snapshot</span></h3>\n",
            html(&m.name)
        ));
        out.push_str(&questions_html(&answered(&m.questions, &[])));
        out.push_str("</section>\n");
    }
    out.push_str(&questions_html(&answered(questions, &o.answers)));
    out
}

const WORKED_STYLE: &str = "section.part{margin-top:8px}h2 .status,h3 .status{font-size:.7em;\
font-weight:600;color:#bc4c00;border:1px solid #bc4c00;border-radius:4px;padding:0 6px;\
vertical-align:middle;margin-left:6px}h3 .tick{font-weight:400;color:#59636e;font-size:.9em}\
h4{font-size:1em;margin:12px 0 4px}.missing{color:#bc4c00;font-style:italic}.qa{margin:10px 0}\
.qa .question{font-weight:600;margin:0}.qa .answer{border-left:3px solid #d1d9e0;padding-left:10px}\
.qa .answer p{margin:4px 0}.choice{margin:8px 0}.field{margin:8px 0}.note{color:#59636e;font-size:.92em}\
img{max-width:100%}figure img{border:1px solid #d1d9e0}section.pictures figure img{max-width:300px}section.part figure svg,section.appendix figure svg{width:100%;max-width:480px}\
table.form-table{margin:10px 0 14px}table.form-table caption{text-align:left;font-weight:600;padding:0 0 4px}\
table.form-table th{background:#f6f8fa;font-weight:600}table.form-table td{text-align:right;min-width:72px}\
table.form-table tr.average th,table.form-table tr.average td{border-top:2px solid #59636e;font-weight:600}\
table.runs td{text-align:right}figcaption{font-weight:600;margin:10px 0 2px}\
code{font-family:Consolas,monospace;font-size:.95em}.credit{margin-top:28px;padding-top:8px;\
border-top:1px solid #d1d9e0;color:#59636e;font-size:.9em}\
@media print{section.part{break-inside:auto}h2,h3,h4,.qa .question,.field,caption{break-after:avoid}\
.qa,table.form-table,figure,section.pictures section.snapshot{break-inside:avoid}.appendix{break-before:page}.appendix>h2{margin-top:0}\
.appendix>.note,.appendix-part>h3{break-after:avoid}}";

const STYLE: &str = "body{font-family:system-ui,-apple-system,'Segoe UI',sans-serif;color:#1f2328;\
background:#fff;margin:0;line-height:1.5}main{max-width:820px;margin:0 auto;padding:24px 16px}\
h1{font-size:1.6em;margin:0 0 4px}h2{font-size:1.25em;margin:28px 0 8px;border-bottom:1px solid \
#d1d9e0;padding-bottom:4px}h3{font-size:1.05em;margin:18px 0 6px}.made{color:#59636e;margin:0}\
.empty{color:#59636e;font-style:italic}table{border-collapse:collapse;margin:6px 0 10px;\
font-variant-numeric:tabular-nums}th,td{border:1px solid #d1d9e0;padding:3px 8px;text-align:left}\
thead th{background:#f6f8fa}.setup th{background:#f6f8fa;width:160px}td{overflow-wrap:anywhere}\
figure{margin:6px 0;overflow-x:auto}svg{max-width:100%;height:auto}.deviations{border:2px solid #bc4c00;border-radius:6px;padding:4px 12px;margin:10px 0}.deviations.none{border-color:#1a7f37}\
.instructions ol,.instructions ul{padding-left:1.6em}.instructions ol ol{list-style-type:lower-alpha;\
padding-left:2.2em}.instructions ol ol>li::marker{content:'(' counter(list-item,lower-alpha) ') '}\
@media print{main{max-width:none;padding:0}section.metric,figure,table{break-inside:avoid}}";

#[cfg(test)]
mod tests;
