//! Code typed to the observer that NetLogo 7.0.4 refuses when it compiles, with its words (types of
//! literals and of reporters that report one kind, blocks of a known kind, folded constants, turtle-only
//! variables used by the observer, the order of errors with undefined names). Recorded by running each
//! command through NetLogo's bridge (2026-12-03), so no NetLogo is needed here. Each command starts
//! with `random-seed 42 setup N`, which a refused command never runs.

mod common;

use common::blank;

const CODE: &str = r#"globals [ g1 g2 g3 g4 g5 ]
turtles-own [ a b m tgt ]
patches-own [ p q ]
links-own [ w ]
to setup [ n ]
  clear-all
  resize-world -4 4 -4 4
  reset-ticks
  set g1 9
  set g2 9
  set g3 (list 1 2 3)
  set g4 nobody
  set g5 turtles
  crt n [ set a random 10 set b random 5 set m (list) set tgt nobody setxy random-xcor random-ycor ]
end
"#;

const CASES: &[(&str, &str)] = &[
    (
        r####"random-seed 42 setup 5 set g1 up-to-n-of 1 5"####,
        r####"UP-TO-N-OF expected this input to be a list or agentset, but got a number instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 up-to-n-of 0 5"####,
        r####"UP-TO-N-OF expected this input to be a list or agentset, but got a number instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 up-to-n-of 1 "a""####,
        r####"UP-TO-N-OF expected this input to be a list or agentset, but got a string instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 up-to-n-of 1 turtle 0"####,
        r####"UP-TO-N-OF expected this input to be a list or agentset, but got a turtle instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 n-of 1 5"####,
        r####"N-OF expected this input to be a list or agentset, but got a number instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 bf 5"####,
        r####"BF expected this input to be a string or list, but got a number instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 bf """####,
        r####"bf got an empty string as input."####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 bf nobody"####,
        r####"BF expected input to be a string or list but got NOBODY instead."####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 bl 5"####,
        r####"BL expected this input to be a string or list, but got a number instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 bl nobody"####,
        r####"BL expected input to be a string or list but got NOBODY instead."####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 but-first 5"####,
        r####"BUT-FIRST expected this input to be a string or list, but got a number instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 count 0"####,
        r####"COUNT expected this input to be an agentset, but got a number instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 count (list 1)"####,
        r####"COUNT expected this input to be an agentset, but got a list instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 count "a""####,
        r####"COUNT expected this input to be an agentset, but got a string instead"####,
    ),
    (
        r####"random-seed 42 setup 5 ask 0 [ ]"####,
        r####"ASK expected this input to be an agent or agentset, but got a number instead"####,
    ),
    (
        r####"random-seed 42 setup 5 ask "a" [ ]"####,
        r####"ASK expected this input to be an agent or agentset, but got a string instead"####,
    ),
    (
        r####"random-seed 42 setup 5 file-write turtles"####,
        r####"FILE-WRITE expected this input to be a number or TRUE/FALSE or string or list or NOBODY, but got a turtle agentset instead"####,
    ),
    (
        r####"random-seed 42 setup 5 file-open 0"####,
        r####"FILE-OPEN expected this input to be a string, but got a number instead"####,
    ),
    (
        r####"random-seed 42 setup 5 file-open (list 1)"####,
        r####"FILE-OPEN expected this input to be a string, but got a list instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 1 / 0"####,
        r####"Division by zero."####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 (1 / 0)"####,
        r####"Division by zero."####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 5 mod 0"####,
        r####"Division by zero."####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 0 / 0"####,
        r####"Division by zero."####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 1.5 / 0.0"####,
        r####"Division by zero."####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 1 / (2 - 2)"####,
        r####"Division by zero."####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 5 mod 0"####,
        r####"Division by zero."####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 remainder 5 0"####,
        r####"Division by zero."####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 sqrt -1"####,
        r####"The square root of -1 is an imaginary number."####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 ln 0"####,
        r####"Can't take logarithm of 0."####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 log 0 10"####,
        r####"Can't take logarithm of 0."####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 0 ^ -1"####,
        r####"math operation produced a number too large for NetLogo"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 asin 2"####,
        r####"math operation produced a non-number"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 "a" < 1"####,
        r####"The < operator can only be used on two numbers, two strings, or two agents of the same type, but not on a string and a number."####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 "a" + 1"####,
        r####"+ expected this input to be a number, but got a string instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 not 0"####,
        r####"NOT expected this input to be a TRUE/FALSE, but got a number instead"####,
    ),
    (
        r####"random-seed 42 setup 5 if 0 [ ]"####,
        r####"IF expected this input to be a TRUE/FALSE, but got a number instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 true and 0"####,
        r####"AND expected this input to be a TRUE/FALSE, but got a number instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 item 0 5"####,
        r####"ITEM expected this input to be a string or list, but got a number instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 first 5"####,
        r####"FIRST expected this input to be a string or list, but got a number instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 length 5"####,
        r####"LENGTH expected this input to be a string or list, but got a number instead"####,
    ),
    (
        r####"random-seed 42 setup 8 set g1 (list (item (10 / 4) (list "" (is-number? 3))) 0 0)"####,
        r####"Can't find element 2 of the list [ true], which is only of length 2."####,
    ),
    (
        r####"random-seed 42 setup 8 ask turtles with [ who = 0 ] [ set g1 (item ((- 1) * 2) (list (list) (is-string? (word 3.14159)) true "")) ]"####,
        r####"-2 isn't greater than or equal to zero."####,
    ),
    (
        r####"random-seed 42 setup 8 set g1 item -2 (list 1 2 3 4)"####,
        r####"-2 isn't greater than or equal to zero."####,
    ),
    (
        r####"random-seed 42 setup 8 set g1 item -1.5 (list 1 2 3 4)"####,
        r####"-1 isn't greater than or equal to zero."####,
    ),
    (
        r####"random-seed 42 setup 8 ask turtles [ set a 0 ] set g1 [who] of turtles with-max [ false ]"####,
        r####"WITH-MAX expected this input to be a number block, but got a TRUE/FALSE block instead"####,
    ),
    (
        r####"random-seed 42 setup 8 ask turtles [ hatch random 3 [ set g1 position ([who] of one-of turtles with-max [ a > 3 ]) (list) ] ]"####,
        r####"WITH-MAX expected this input to be a number block, but got a TRUE/FALSE block instead"####,
    ),
    (
        r####"random-seed 42 setup 8 set g1 [who] of turtles with-min [ a > 3 ]"####,
        r####"WITH-MIN expected this input to be a number block, but got a TRUE/FALSE block instead"####,
    ),
    (
        r####"random-seed 42 setup 8 set g1 [who] of turtles with-max [ "a" ]"####,
        r####"WITH-MAX expected this input to be a number block, but got a different kind of block instead"####,
    ),
    (
        r####"random-seed 42 setup 8 set g1 max-one-of turtles [ a > 3 ]"####,
        r####"MAX-ONE-OF expected this input to be a number block, but got a TRUE/FALSE block instead"####,
    ),
    (
        r####"random-seed 42 setup 8 set g1 max-n-of 2 turtles [ a > 3 ]"####,
        r####"MAX-N-OF expected this input to be a number block, but got a TRUE/FALSE block instead"####,
    ),
    (
        r####"random-seed 42 setup 8 set g1 12345678901234567890123456789012345678901234567890123456789012345"####,
        r####"12345678901234567890123456789012345678901234567890123456789012345 is too large to be represented exactly as an integer in NetLogo"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 item 9 (list (is-string? 3))"####,
        r####"Can't find element 9 of the list [false], which is only of length 1."####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 item 9 (list (is-number? 3))"####,
        r####"Can't find element 9 of the list [true], which is only of length 1."####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 item 9 (list (is-list? 3))"####,
        r####"Can't find element 9 of the list [false], which is only of length 1."####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 item 9 (list (is-boolean? 3))"####,
        r####"Can't find element 9 of the list [false], which is only of length 1."####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 item 9 (list (is-agent? 3))"####,
        r####"Can't find element 9 of the list [false], which is only of length 1."####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 item 9 (list (is-agentset? 3))"####,
        r####"Can't find element 9 of the list [false], which is only of length 1."####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 item 9 (list (is-turtle? nobody))"####,
        r####"Can't find element 9 of the list [false], which is only of length 1."####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 item 9 (list (is-patch? nobody))"####,
        r####"Can't find element 9 of the list [false], which is only of length 1."####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 item 9 (list (is-link? nobody))"####,
        r####"Can't find element 9 of the list [false], which is only of length 1."####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 item 9 (list (is-turtle-set? 3))"####,
        r####"Can't find element 9 of the list [false], which is only of length 1."####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 item 9 (list (is-patch-set? 3))"####,
        r####"Can't find element 9 of the list [false], which is only of length 1."####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 item 9 (list (is-link-set? 3))"####,
        r####"Can't find element 9 of the list [false], which is only of length 1."####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 item 9 (list (is-directed-link? nobody))"####,
        r####"Can't find element 9 of the list [false], which is only of length 1."####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 item 9 (list (is-undirected-link? nobody))"####,
        r####"Can't find element 9 of the list [false], which is only of length 1."####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 item 9 (list (is-anonymous-reporter? 5))"####,
        r####"Can't find element 9 of the list [false], which is only of length 1."####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 item 9 (list (is-anonymous-command? 5))"####,
        r####"Can't find element 9 of the list [false], which is only of length 1."####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 item 9 (list nobody)"####,
        r####"Can't find element 9 of the list [nobody], which is only of length 1."####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 item 9 (list pi)"####,
        r####"Can't find element 9 of the list [3.141592653589793], which is only of length 1."####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 item 9 (list e)"####,
        r####"Can't find element 9 of the list [2.718281828459045], which is only of length 1."####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 item 9 (list red)"####,
        r####"Can't find element 9 of the list [15], which is only of length 1."####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 item 9 (list true)"####,
        r####"Can't find element 9 of the list [true], which is only of length 1."####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 item 9 (list (not true))"####,
        r####"Can't find element 9 of the list [false], which is only of length 1."####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 item 9 (list (word 1 2))"####,
        r####"Can't find element 9 of the list [12], which is only of length 1."####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 item 9 (list (is-a? 3))"####,
        r####"Nothing named IS-A? has been defined."####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 item 9 (list (min list 1 2))"####,
        r####"Can't find element 9 of the list [1], which is only of length 1."####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 item 9 (list white)"####,
        r####"Can't find element 9 of the list [9.9], which is only of length 1."####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 item 9 (list black)"####,
        r####"Can't find element 9 of the list [0], which is only of length 1."####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 item 9 (list gray)"####,
        r####"Can't find element 9 of the list [5], which is only of length 1."####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 item 9 (list (color-of 5))"####,
        r####"Nothing named COLOR-OF has been defined."####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 item 9 (list (shade-of? red red))"####,
        r####"Can't find element 9 of the list [true], which is only of length 1."####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 item 9 (list (approximate-rgb 1 2 3))"####,
        r####"Can't find element 9 of the list [100], which is only of length 1."####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 item 9 (list (of-1))"####,
        r####"Nothing named OF-1 has been defined."####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 item 9 (list (list))"####,
        r####"Can't find element 9 of the list [[]], which is only of length 1."####,
    ),
    (
        r####"random-seed 42 setup 2 set g1 (map [ [v2 v3] -> 0 ] ([who] of sort-on [a] turtles) (list v1 0.1 v1 1.0E20 v1))"####,
        r####"OF expected this input to be an agent or agentset, but got a list instead"####,
    ),
    (
        r####"random-seed 42 setup 2 set g1 (map [ [v2 v3] -> 0 ] ([who] of sort-on [a] turtles) (list v1))"####,
        r####"OF expected this input to be an agent or agentset, but got a list instead"####,
    ),
    (
        r####"random-seed 42 setup 2 set g1 (map [ [v2 v3] -> 0 ] ([who] of sort-on [a] turtles) (list 0))"####,
        r####"OF expected this input to be an agent or agentset, but got a list instead"####,
    ),
    (
        r####"random-seed 42 setup 2 set g1 (map [ x -> 0 ] ([who] of sort-on [a] turtles))"####,
        r####"OF expected this input to be an agent or agentset, but got a list instead"####,
    ),
    (
        r####"random-seed 42 setup 2 set g1 (map [ x -> 0 ] ([who] of sort-on [a] turtles) (list v1))"####,
        r####"OF expected this input to be an agent or agentset, but got a list instead"####,
    ),
    (
        r####"random-seed 42 setup 2 set g1 (map [ [x y] -> 0 ] ([who] of sort-on [a] turtles) v1)"####,
        r####"OF expected this input to be an agent or agentset, but got a list instead"####,
    ),
    (
        r####"random-seed 42 setup 2 set g1 (map [ [x y] -> 0 ] ([who] of sort-on [a] turtles) 0)"####,
        r####"OF expected this input to be an agent or agentset, but got a list instead"####,
    ),
    (
        r####"random-seed 42 setup 2 set g1 map [ x -> 0 ] ([who] of sort-on [a] turtles)"####,
        r####"OF expected this input to be an agent or agentset, but got a list instead"####,
    ),
    (
        r####"random-seed 42 setup 2 set g1 (list ([who] of sort-on [a] turtles) v1)"####,
        r####"OF expected this input to be an agent or agentset, but got a list instead"####,
    ),
    (
        r####"random-seed 42 setup 2 set g1 (list ([who] of (list 1)) v1)"####,
        r####"OF expected this input to be an agent or agentset, but got a list instead"####,
    ),
    (
        r####"random-seed 42 setup 2 set g1 (sentence ([who] of (list 1)) v1)"####,
        r####"OF expected this input to be an agent or agentset, but got a list instead"####,
    ),
    (
        r####"random-seed 42 setup 2 set g1 (map [ q_ -> q_ * (item 0 (map [ q_ -> q_ * 0.5 ] (list v1))) ] (list))"####,
        r####"There is already a local variable here called Q_"####,
    ),
    (
        r####"random-seed 42 setup 2 set g1 (map [ q -> q * (item 0 (map [ q -> q * 0.5 ] (list 1))) ] (list))"####,
        r####"There is already a patch variable called Q"####,
    ),
    (
        r####"random-seed 42 setup 2 set g1 (list ("" <= (remove-duplicates "")) (list (1 / 3) 9007199254740992 v1 v1))"####,
        r####"REMOVE-DUPLICATES expected this input to be a list, but got a string instead"####,
    ),
    (
        r####"random-seed 42 setup 2 set g1 (list ("" <= (remove-duplicates "")) v1)"####,
        r####"REMOVE-DUPLICATES expected this input to be a list, but got a string instead"####,
    ),
    (
        r####"random-seed 42 setup 2 set g1 (list (remove-duplicates "") v1)"####,
        r####"REMOVE-DUPLICATES expected this input to be a list, but got a string instead"####,
    ),
    (
        r####"random-seed 42 setup 2 set g1 (list (remove-duplicates "") (list 1 v1))"####,
        r####"REMOVE-DUPLICATES expected this input to be a list, but got a string instead"####,
    ),
    (
        r####"random-seed 42 setup 2 set g1 (list (remove-duplicates "") (list (1 / 3) 9007199254740992 v1 v1))"####,
        r####"REMOVE-DUPLICATES expected this input to be a list, but got a string instead"####,
    ),
    (
        r####"random-seed 42 setup 2 set g1 (list (remove-duplicates "") (list (1 / 3) v1))"####,
        r####"REMOVE-DUPLICATES expected this input to be a list, but got a string instead"####,
    ),
    (
        r####"random-seed 42 setup 2 set g1 (list (remove-duplicates "") (list 9007199254740992 v1))"####,
        r####"REMOVE-DUPLICATES expected this input to be a list, but got a string instead"####,
    ),
    (
        r####"random-seed 42 setup 2 set g1 (map [ [v2 v3] -> 0 ] (map [ q_ -> q_ * v1 ] (list 1)) (list v1))"####,
        r####"Nothing named V1 has been defined."####,
    ),
    (
        r####"random-seed 42 setup 2 set g1 (map [ q_ -> q_ * v1 ] (n-values 12 [ 0 -> v1 ]))"####,
        r####"Expected a variable name here"####,
    ),
    (
        r####"random-seed 42 setup 2 set g1 (n-values 12 [ 0 -> v1 ])"####,
        r####"Expected a variable name here"####,
    ),
    (
        r####"random-seed 42 setup 2 set g1 (n-values 12 [ 0 -> 1 ])"####,
        r####"Expected a variable name here"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 count turtles with-max [ false ]"####,
        r####"WITH-MAX expected this input to be a number block, but got a TRUE/FALSE block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 count turtles with-max [ true ]"####,
        r####"WITH-MAX expected this input to be a number block, but got a TRUE/FALSE block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 count turtles with-max [ "x" ]"####,
        r####"WITH-MAX expected this input to be a number block, but got a different kind of block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 count turtles with-max [ (list 1) ]"####,
        r####"WITH-MAX expected this input to be a number block, but got a different kind of block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 count turtles with-max [ (a > 3) ]"####,
        r####"WITH-MAX expected this input to be a number block, but got a TRUE/FALSE block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 count turtles with-max [ turtle 0 ]"####,
        r####"WITH-MAX expected this input to be a number block, but got a different kind of block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 count turtles with-max [ turtles ]"####,
        r####"WITH-MAX expected this input to be a number block, but got a different kind of block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 count turtles with-max [ (word a) ]"####,
        r####"WITH-MAX expected this input to be a number block, but got a different kind of block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 count turtles with-max [ (list a) ]"####,
        r####"WITH-MAX expected this input to be a number block, but got a different kind of block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 count turtles with-max [ (sentence 1 2) ]"####,
        r####"WITH-MAX expected this input to be a number block, but got a different kind of block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 count turtles with-max [ (is-number? a) ]"####,
        r####"WITH-MAX expected this input to be a number block, but got a TRUE/FALSE block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 count turtles with-max [ (not true) ]"####,
        r####"WITH-MAX expected this input to be a number block, but got a TRUE/FALSE block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 count turtles with-max [ (true and false) ]"####,
        r####"WITH-MAX expected this input to be a number block, but got a TRUE/FALSE block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 count turtles with-max [ patch 0 0 ]"####,
        r####"WITH-MAX expected this input to be a number block, but got a different kind of block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 [who] of max-one-of turtles [ false ]"####,
        r####"MAX-ONE-OF expected this input to be a number block, but got a TRUE/FALSE block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 [who] of max-one-of turtles [ true ]"####,
        r####"MAX-ONE-OF expected this input to be a number block, but got a TRUE/FALSE block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 [who] of max-one-of turtles [ "x" ]"####,
        r####"MAX-ONE-OF expected this input to be a number block, but got a different kind of block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 [who] of max-one-of turtles [ (list 1) ]"####,
        r####"MAX-ONE-OF expected this input to be a number block, but got a different kind of block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 [who] of max-one-of turtles [ (a > 3) ]"####,
        r####"MAX-ONE-OF expected this input to be a number block, but got a TRUE/FALSE block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 [who] of max-one-of turtles [ turtle 0 ]"####,
        r####"MAX-ONE-OF expected this input to be a number block, but got a different kind of block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 [who] of max-one-of turtles [ turtles ]"####,
        r####"MAX-ONE-OF expected this input to be a number block, but got a different kind of block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 [who] of max-one-of turtles [ (word a) ]"####,
        r####"MAX-ONE-OF expected this input to be a number block, but got a different kind of block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 [who] of max-one-of turtles [ (list a) ]"####,
        r####"MAX-ONE-OF expected this input to be a number block, but got a different kind of block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 [who] of max-one-of turtles [ (sentence 1 2) ]"####,
        r####"MAX-ONE-OF expected this input to be a number block, but got a different kind of block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 [who] of max-one-of turtles [ (is-number? a) ]"####,
        r####"MAX-ONE-OF expected this input to be a number block, but got a TRUE/FALSE block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 [who] of max-one-of turtles [ (not true) ]"####,
        r####"MAX-ONE-OF expected this input to be a number block, but got a TRUE/FALSE block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 [who] of max-one-of turtles [ (true and false) ]"####,
        r####"MAX-ONE-OF expected this input to be a number block, but got a TRUE/FALSE block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 [who] of max-one-of turtles [ patch 0 0 ]"####,
        r####"MAX-ONE-OF expected this input to be a number block, but got a different kind of block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 count turtles with [ "x" ]"####,
        r####"WITH expected this input to be a TRUE/FALSE block, but got a different kind of block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 count turtles with [ (list 1) ]"####,
        r####"WITH expected this input to be a TRUE/FALSE block, but got a different kind of block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 count turtles with [ 5 ]"####,
        r####"WITH expected this input to be a TRUE/FALSE block, but got a number block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 count turtles with [ (a + 1) ]"####,
        r####"WITH expected this input to be a TRUE/FALSE block, but got a number block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 count turtles with [ turtle 0 ]"####,
        r####"WITH expected this input to be a TRUE/FALSE block, but got a different kind of block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 count turtles with [ turtles ]"####,
        r####"WITH expected this input to be a TRUE/FALSE block, but got a different kind of block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 count turtles with [ (word a) ]"####,
        r####"WITH expected this input to be a TRUE/FALSE block, but got a different kind of block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 count turtles with [ (list a) ]"####,
        r####"WITH expected this input to be a TRUE/FALSE block, but got a different kind of block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 count turtles with [ (sentence 1 2) ]"####,
        r####"WITH expected this input to be a TRUE/FALSE block, but got a different kind of block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 count turtles with [ patch 0 0 ]"####,
        r####"WITH expected this input to be a TRUE/FALSE block, but got a different kind of block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 count turtles with [ white ]"####,
        r####"WITH expected this input to be a TRUE/FALSE block, but got a number block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 count turtles with [ pi ]"####,
        r####"WITH expected this input to be a TRUE/FALSE block, but got a number block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 count turtles with [ (count turtles) ]"####,
        r####"WITH expected this input to be a TRUE/FALSE block, but got a number block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 count turtles with [ (random 5) ]"####,
        r####"WITH expected this input to be a TRUE/FALSE block, but got a number block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 count turtles with [ (min list 1 2) ]"####,
        r####"WITH expected this input to be a TRUE/FALSE block, but got a number block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 all? turtles [ "x" ]"####,
        r####"ALL? expected this input to be a TRUE/FALSE block, but got a different kind of block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 all? turtles [ (list 1) ]"####,
        r####"ALL? expected this input to be a TRUE/FALSE block, but got a different kind of block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 all? turtles [ 5 ]"####,
        r####"ALL? expected this input to be a TRUE/FALSE block, but got a number block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 all? turtles [ (a + 1) ]"####,
        r####"ALL? expected this input to be a TRUE/FALSE block, but got a number block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 all? turtles [ turtle 0 ]"####,
        r####"ALL? expected this input to be a TRUE/FALSE block, but got a different kind of block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 all? turtles [ turtles ]"####,
        r####"ALL? expected this input to be a TRUE/FALSE block, but got a different kind of block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 all? turtles [ (word a) ]"####,
        r####"ALL? expected this input to be a TRUE/FALSE block, but got a different kind of block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 all? turtles [ (list a) ]"####,
        r####"ALL? expected this input to be a TRUE/FALSE block, but got a different kind of block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 all? turtles [ (sentence 1 2) ]"####,
        r####"ALL? expected this input to be a TRUE/FALSE block, but got a different kind of block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 all? turtles [ patch 0 0 ]"####,
        r####"ALL? expected this input to be a TRUE/FALSE block, but got a different kind of block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 all? turtles [ white ]"####,
        r####"ALL? expected this input to be a TRUE/FALSE block, but got a number block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 all? turtles [ pi ]"####,
        r####"ALL? expected this input to be a TRUE/FALSE block, but got a number block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 all? turtles [ (count turtles) ]"####,
        r####"ALL? expected this input to be a TRUE/FALSE block, but got a number block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 all? turtles [ (random 5) ]"####,
        r####"ALL? expected this input to be a TRUE/FALSE block, but got a number block instead"####,
    ),
    (
        r####"random-seed 42 setup 5 set g1 all? turtles [ (min list 1 2) ]"####,
        r####"ALL? expected this input to be a TRUE/FALSE block, but got a number block instead"####,
    ),
];

#[test]
fn typed_code_is_refused_as_netlogo_refuses_it() {
    let mut failures = Vec::new();
    for (command, want) in CASES {
        let mut m = blank(CODE);
        let got = m.run(command).err().map(|e| e.to_string());
        // The error says where it is (" (at 12..15)") after the words.
        let words = got.as_deref().map(|g| g.split(" (at ").next().unwrap_or(g));
        if words != Some(*want) {
            failures.push(format!(
                "{command}\n   NetLogo: {want}\n   native:  {got:?}"
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} differ:\n{}",
        failures.len(),
        CASES.len(),
        failures.join("\n")
    );
}
