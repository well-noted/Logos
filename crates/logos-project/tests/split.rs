//! Split model code: round trips.

use logos_project::split::{
    self, Section, add_includes, check, from_includes, is_split, join, propose, sections,
    strip_markers, to_includes,
};
use logos_project::{CodeSplit, Project, SplitMode};
use logos_syntax::Structure;

const MODEL: &str = r#"; Wolf sheep predation, shortened.
globals [ max-sheep ]  ; don't let sheep grow past this
breed [ sheep a-sheep ]
breed [ wolves wolf ]
turtles-own [ energy ]
patches-own [ countdown ]

to setup
  clear-all
  setup-patches
  create-sheep 10 [ set energy 4 ]
  create-wolves 5 [ set energy 20 ]
  reset-ticks
end

to setup-patches
  ask patches [ set pcolor green ]
end

; The main loop.
to go
  if not any? turtles [ stop ]
  ask sheep [ move eat-grass ]
  ask wolves [ move wolf-eat ]
  tick
end

to move  ; turtle procedure
  rt random 50 lt random 50 fd 1
end

to eat-grass
  set energy energy + 4
end

to wolf-eat
  let prey one-of sheep-here
  if prey != nobody [ ask prey [ die ] ]
end

to-report sheep-count
  report count sheep
end
"#;

fn structure(sources: &[&str]) -> Structure {
    let mut s = Structure::default();
    for src in sources {
        let p = logos_syntax::parse(src);
        assert!(p.errors.is_empty(), "{:?} in\n{src}", p.errors);
        s.add(&p.source_file());
    }
    s.procedures.sort();
    s
}

#[test]
fn sections_and_join_are_exact_inverses() {
    let cases = [
        "",
        "to go\nend",
        MODEL,
        "globals [ a ]\r\n; --- @logos:section setup ---\r\nto setup\r\nend\r\n",
        "; --- @logos:section a ---\nto a\nend\n;--- @logos:section   b---\nto b\nend",
        "to go end\n; --- @logos:section last ---",
        ";; @logos:section odd\nto x\nend\n",
    ];
    for code in cases {
        assert_eq!(join(&sections(code)), code, "{code:?}");
    }
    let s = sections("x\n; --- @logos:section b ---\ny\n");
    assert_eq!(s.len(), 2);
    assert_eq!((s[0].name.as_str(), s[0].marker.is_none()), ("", true));
    assert_eq!((s[1].name.as_str(), s[1].text.as_str()), ("b", "y\n"));
    assert!(!is_split(MODEL));
    // A comment that mentions the tag in passing is not a marker.
    assert!(!is_split("; see @logos:sections in the docs\n"));
}

#[test]
fn s1_proposed_split_keeps_every_item_and_rejoins() {
    let proposed = propose(MODEL);
    let names: Vec<&str> = proposed.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["declarations", "setup", "main", "sheep", "wolves"]);
    let by = |n: &str| proposed.iter().find(|s| s.name == n).unwrap().text.clone();
    assert!(by("declarations").starts_with("; Wolf sheep predation"));
    assert!(by("declarations").contains("don't let sheep grow past this"));
    assert!(by("setup").contains("to setup-patches"));
    assert!(by("main").contains("; The main loop.\nto go"));
    assert!(by("main").contains("to move  ; turtle procedure"));
    assert!(by("sheep").contains("to-report sheep-count"));
    assert!(by("wolves").contains("to wolf-eat"));
    assert!(check(&proposed).is_empty());

    let code = join(&proposed);
    assert!(is_split(&code));
    assert_eq!(sections(&code), proposed);
    assert_eq!(structure(&[&code]), structure(&[MODEL]));
    // Every line of the model is still there, once.
    let mut a: Vec<&str> = MODEL.lines().filter(|l| !l.trim().is_empty()).collect();
    let stripped = strip_markers(&code);
    let mut b: Vec<&str> = stripped.lines().filter(|l| !l.trim().is_empty()).collect();
    a.sort();
    b.sort();
    assert_eq!(a, b);
    // Proposing again from split code gives the same split.
    assert_eq!(propose(&code), proposed);
}

#[test]
fn s1_includes_round_trip() {
    let proposed = propose(MODEL);
    let inc = to_includes(&proposed, "code").unwrap();
    let paths: Vec<&str> = inc.files.iter().map(|(p, _)| p.as_str()).collect();
    assert_eq!(
        paths,
        [
            "code/setup.nls",
            "code/main.nls",
            "code/sheep.nls",
            "code/wolves.nls"
        ]
    );
    assert!(inc.main.starts_with(
        "__includes [ \"code/setup.nls\" \"code/main.nls\" \"code/sheep.nls\" \"code/wolves.nls\" ]\n"
    ));
    assert!(!inc.main.contains("to setup"));
    let mut sources: Vec<&str> = vec![&inc.main];
    sources.extend(inc.files.iter().map(|(_, t)| t.as_str()));
    let mut together = structure(&sources);
    together.includes.clear();
    assert_eq!(together, structure(&[MODEL]));

    let back = from_includes(&inc.main, &inc.files);
    assert!(!back.contains("__includes"));
    assert_eq!(
        sections(&back)[0].text,
        strip_markers(&join(&proposed[..1]))
    );
    let names: Vec<String> = sections(&back).into_iter().map(|s| s.name).collect();
    assert_eq!(names, ["", "setup", "main", "sheep", "wolves"]);
    assert_eq!(structure(&[&back]), structure(&[MODEL]));
}

#[test]
fn includes_are_added_to_an_existing_list_and_removed_cleanly() {
    let code = "extensions [ py ]\n__includes [ \"a.nls\" ]\nto go\nend\n";
    let added = add_includes(code, &["b.nls".into(), "a.nls".into()]);
    assert_eq!(
        added,
        "extensions [ py ]\n__includes [ \"a.nls\" \"b.nls\" ]\nto go\nend\n"
    );
    let removed = split::remove_includes(&added, &["b.nls".into()]);
    assert_eq!(removed, code);
    let gone = split::remove_includes(code, &["a.nls".into()]);
    assert_eq!(gone, "extensions [ py ]\nto go\nend\n");
}

#[test]
fn sections_with_declarations_stay_in_the_model() {
    let s = vec![
        Section::new("declarations", "globals [ g ]\n"),
        Section::new("extra", "breed [ cats cat ]\nto meow\nend\n"),
        Section::new("procs", "to go\nend\n"),
    ];
    let inc = to_includes(&s, "").unwrap();
    assert_eq!(
        inc.files,
        vec![("procs.nls".to_owned(), "to go\nend\n".to_owned())]
    );
    assert!(inc.main.contains("breed [ cats cat ]"));
}

#[test]
fn bad_section_names_are_reported() {
    let s = vec![
        Section::new("setup", ""),
        Section::new("Setup", ""),
        Section::new("my file", ""),
        Section::new("", ""),
    ];
    let problems: Vec<(String, String)> = check(&s)
        .into_iter()
        .map(|p| (p.section, p.message))
        .collect();
    assert_eq!(problems.len(), 3, "{problems:?}");
    assert!(problems[0].1.contains("Two sections"));
    assert!(problems[1].1.contains("file name"));
    assert!(problems[2].1.contains("needs a name"));
    assert!(to_includes(&s, "").is_err());
}

#[test]
fn code_split_setting_round_trips_through_logos_toml() {
    let dir = std::env::temp_dir().join(format!("logos-split-{}", std::process::id()));
    let mut p = Project::parse(&dir, "[project]\nmodel = \"m.nlogox\"\n").unwrap();
    assert_eq!(p.code_split().unwrap(), None);
    let s = CodeSplit {
        mode: SplitMode::Includes,
        folder: "code".into(),
    };
    p.set_code_split(Some(&s));
    let text = p.to_toml();
    assert!(
        text.contains("[code.split]\nmode = \"includes\"\nfolder = \"code\"\n"),
        "{text}"
    );
    let q = Project::parse(&dir, &text).unwrap();
    assert_eq!(q.code_split().unwrap(), Some(s));
    p.set_code_split(None);
    assert!(!p.to_toml().contains("code"), "{}", p.to_toml());
    let bad = Project::parse(
        &dir,
        "[project]\nmodel = \"m.nlogox\"\n[code.split]\nmode = \"files\"\n",
    )
    .unwrap();
    assert!(bad.code_split().is_err());
}

#[test]
fn s1_corpus_model_splits_and_rejoins() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../corpus/own/aa4-combined/AA4-Combined.nlogox"
    );
    let text = std::fs::read_to_string(path).unwrap();
    let code = logos_nlogox::Nlogox::parse(text).unwrap().code().unwrap();
    let proposed = propose(&code);
    assert!(
        proposed.len() >= 3,
        "{:?}",
        proposed.iter().map(|s| &s.name).collect::<Vec<_>>()
    );
    let joined = join(&proposed);
    let before = logos_syntax::parse(&code).errors.len();
    assert_eq!(logos_syntax::parse(&joined).errors.len(), before);
    let mut a = Structure::default();
    a.add(&logos_syntax::parse(&code).source_file());
    let mut b = Structure::default();
    b.add(&logos_syntax::parse(&joined).source_file());
    a.procedures.sort();
    b.procedures.sort();
    assert_eq!(a, b);
}

#[test]
fn a_procedure_moves_with_its_comments() {
    let code = join(&propose(MODEL));
    let moved = split::move_procedure(&code, "wolf-eat", "main").unwrap();
    let s = sections(&moved);
    let by = |n: &str| s.iter().find(|x| x.name == n).unwrap().text.clone();
    assert!(by("main").ends_with("\nto wolf-eat\n  let prey one-of sheep-here\n  if prey != nobody [ ask prey [ die ] ]\nend\n"));
    assert!(!by("wolves").contains("wolf-eat"));
    assert_eq!(structure(&[&moved]), structure(&[MODEL]));
    // The comment before `go` goes with it, to a new section.
    let moved = split::move_procedure(&code, "GO", "loop").unwrap();
    let last = sections(&moved).pop().unwrap();
    assert_eq!(last.name, "loop");
    assert!(
        last.text.starts_with("; The main loop.\nto go\n"),
        "{:?}",
        last.text
    );
    assert_eq!(structure(&[&moved]), structure(&[MODEL]));
    assert_eq!(split::move_procedure(&code, "nothing", "main"), None);
    assert_eq!(split::procedures(&by("sheep")), ["sheep-count"]);
}
