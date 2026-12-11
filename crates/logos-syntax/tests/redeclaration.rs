//! A source that declares `globals`, `extensions`, `__includes`, `turtles-own`, `patches-own`,
//! `links-own` or the same `<breed>-own` twice is an error at the second keyword, and a breed
//! whose name an earlier breed already has is an error at that name. The messages were recorded
//! from NetLogo 7.0.4 by opening one small model for each case (black-box; no internals were
//! read). An included file is a source of its own, so it may repeat what the main code declares.

use logos_syntax::parse;

/// The errors of a source, as (message, the text the error points at).
fn errors(src: &str) -> Vec<(String, String)> {
    parse(src)
        .errors
        .into_iter()
        .map(|e| (e.message.to_string(), src[e.span].to_owned()))
        .collect()
}

fn once(src: &str, message: &str, at: &str) {
    assert_eq!(
        errors(src),
        vec![(message.to_owned(), at.to_owned())],
        "{src}"
    );
}

#[test]
fn a_second_declaration_of_a_kind_is_a_redeclaration() {
    for (keyword, other) in [
        ("globals", "[ a ]\nglobals [ b ]"),
        ("extensions", "[ csv ]\nextensions [ table ]"),
        ("turtles-own", "[ a ]\nturtles-own [ b ]"),
        ("patches-own", "[ a ]\npatches-own [ b ]"),
        ("links-own", "[ a ]\nlinks-own [ b ]"),
        ("__includes", "[ \"a.nls\" ]\n__includes [ \"b.nls\" ]"),
    ] {
        once(
            &format!("{keyword} {other}\nto setup clear-all end\n"),
            &format!("Redeclaration of {}", keyword.to_uppercase()),
            keyword,
        );
    }
}

#[test]
fn the_keyword_in_any_case_and_a_third_time() {
    once(
        "globals [ a ]\nGlobals [ b ]\n",
        "Redeclaration of GLOBALS",
        "Globals",
    );
    let both = errors("globals [ a ]\nglobals [ b ]\nglobals [ c ]\n");
    assert_eq!(both.len(), 2, "{both:?}");
}

#[test]
fn a_breed_can_have_its_own_variables_once() {
    once(
        "breed [ wolves wolf ]\nwolves-own [ a ]\nwolves-own [ b ]\n",
        "Redeclaration of WOLVES-OWN",
        "wolves-own",
    );
    // Other breeds' variables, and the same breed's in another order, are fine.
    assert!(
        errors(
            "wolves-own [ a ]\nbreed [ wolves wolf ]\nbreed [ sheep sheep1 ]\nsheep-own [ a ]\n"
        )
        .is_empty()
    );
}

#[test]
fn a_breed_name_an_earlier_breed_has_is_taken() {
    once(
        "breed [ wolves wolf ]\nbreed [ wolves wolf ]\n",
        "There is already a breed called WOLVES",
        "wolves",
    );
    once(
        "breed [ wolves wolf ]\nbreed [ wolves cat ]\n",
        "There is already a breed called WOLVES",
        "wolves",
    );
    once(
        "breed [ wolves wolf ]\nbreed [ dogs wolf ]\n",
        "There is already a singular breed name called WOLF",
        "wolf",
    );
    // A singular name that is an earlier plural, and a link breed that takes a breed's name.
    once(
        "breed [ wolves wolf ]\nbreed [ sheep wolves ]\n",
        "There is already a breed called WOLVES",
        "wolves",
    );
    once(
        "breed [ wolves wolf ]\nundirected-link-breed [ wolves wolf ]\n",
        "There is already a breed called WOLVES",
        "wolves",
    );
    once(
        "breed [ wolves wolf ]\ndirected-link-breed [ wlinks wolf ]\n",
        "There is already a singular breed name called WOLF",
        "wolf",
    );
    once(
        "undirected-link-breed [ bonds bond ]\nundirected-link-breed [ bonds bond ]\n",
        "There is already a link breed called BONDS",
        "bonds",
    );
    once(
        "undirected-link-breed [ bonds bond ]\nundirected-link-breed [ rels bond ]\n",
        "There is already a singular link breed name called BOND",
        "bond",
    );
}

#[test]
fn different_breeds_and_one_of_each_kind_are_fine() {
    let src = "globals [ a ]\nextensions [ table ]\nturtles-own [ t ]\npatches-own [ p ]\n\
               links-own [ l ]\nbreed [ wolves wolf ]\nbreed [ sheep a-sheep ]\n\
               undirected-link-breed [ bonds bond ]\nwolves-own [ w ]\nsheep-own [ s ]\n\
               to setup clear-all end\n";
    assert!(errors(src).is_empty(), "{:?}", errors(src));
}
