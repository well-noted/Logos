//! The order in which NetLogo 7.0.4 reports errors of code with unbound or misbound anonymous
//! procedure arguments, brackets and parentheses that do not match, commands where reporters belong
//! and `runresult` words, with the words of each error: the two differences of the cluster fuzz
//! first, then programs from the fuzz generator. NetLogo's
//! answer to each was recorded by running it through its bridge on 2026-12-06, so no NetLogo is
//! needed here.
//!
//! The rule (NetLogo's `ExpressionParser`, read from its bytecode): the tokens are read as the parser
//! asks for them, but the head of a block `[ ... ]` (an anonymous procedure's arguments) and the
//! bracket that closes it are read when the parser reaches the `[`; the block's body is parsed
//! after the other inputs of the application, and each input's type is checked in turn, after
//! the body of its block.

mod common;

use common::blank;

const CODE: &str = "globals [ res ]
turtles-own [ val ]
patches-own [ pv ]
to setup [ n ]
  clear-all
  crt n [ setxy random-xcor random-ycor set val random 100 ]
  ask patches [ set pv random 50 ]
  set res 0
end";

const CASES: &[(&str, &str)] = &[
    (
        r####"random-seed 89 setup 2 set res (runresult (word "(" (item 0 (list (ifelse-value ("[1 2]" < "a b c") [ "lt" ] [ "ge" ]) true (list))) " + 1)"))"####,
        r####"Expected reporter."####,
    ),
    (
        r####"random-seed 142472899 setup 1 set res (sublist (map [ v2 -> v1 ] (n-values 2 [ 0 -> 123456.789 ])) v1 0)"####,
        r####"Expected a variable name here"####,
    ),
    (
        r####"random-seed 142472899 setup 1 set res (filter [ v1 -> (is-number? random-pycor) ] (sublist (map [ v2 -> (abs v1) ] (n-values 2 [ 0 -> 123456.789 ])) (ifelse-value ((round 19) < (random-normal v1 13)) [ 1 ] [ 0 ]) ((- 1) * (count turtles in-radius (min (list 30 (abs v1)))))))"####,
        r####"Expected a variable name here"####,
    ),
    (
        r####"set res (map [ [v1 0] -> pi ] q_)"####,
        r####"Expected a variable name here"####,
    ),
    (
        r####"set res (map [ [ [v1] ] -> 1 ] q_)"####,
        r####"Expected a variable name here"####,
    ),
    (
        r####"set res (map [ v1 v2 -> foo ] v1)"####,
        r####"An anonymous procedures of two or more arguments must enclose its argument list in brackets"####,
    ),
    (
        r####"set res (map [ "s" -> 1 ] v3)"####,
        r####"Expected a variable name here"####,
    ),
    (
        r####"set res (map [ true -> 1 ] v3)"####,
        r####"Expected a variable name here"####,
    ),
    (r####"set res fd"####, r####"SET expected 2 inputs."####),
    (
        r####"set res (list rt -1)"####,
        r####"LIST expected 2 inputs on the right or any number of inputs when surrounded by parentheses."####,
    ),
    (
        r####"set res (list ticks fd)"####,
        r####"LIST expected 2 inputs on the right or any number of inputs when surrounded by parentheses."####,
    ),
    (
        r####"set res (foreach v1 [ rt ])"####,
        r####"Expected reporter."####,
    ),
    (
        r####"set res (fd + random-xcor"####,
        r####"Expected reporter."####,
    ),
    (
        r####"set res (map [ [v1 v2 q_ ] 1)"####,
        r####"No closing bracket for this open bracket."####,
    ),
    (
        r####"set res (filter [ true -> (v3 = -1) ] (foreach 0 [ v2 ]))"####,
        r####"Expected a variable name here"####,
    ),
    (
        r####"set res (runresult (word "(" "" " )"))"####,
        r####"Expected reporter."####,
    ),
    (
        r####"set res list ticks 1)"####,
        r####"Expected command."####,
    ),
    (
        r####"set res (n-values (ifelse-value who [ -1 ] [ 2 ]) [ "s" -> 1 ])"####,
        r####"IFELSE-VALUE expected this input to be a TRUE/FALSE, but got a number instead"####,
    ),
    (
        r####"set res (ifelse-value 0 [ q_ ] [ 2 ])"####,
        r####"IFELSE-VALUE expected this input to be a TRUE/FALSE, but got a number instead"####,
    ),
    (
        r####"set res (map [ x -> q_ ] 5)"####,
        r####"Nothing named Q_ has been defined."####,
    ),
    (
        r####"set res (map [ v1 -> (filter [ 0 -> v3 ] foo) ] (list (list 1 2) v2))"####,
        r####"Nothing named V2 has been defined."####,
    ),
    (
        r####"set res (map [ [v1 v1] -> 0 ] v3)"####,
        r####"There is already a local variable here called V1"####,
    ),
    (
        r####"set res (map [ map -> 0 ] v3)"####,
        r####"There is already a primitive reporter called MAP"####,
    ),
    (
        r####"set res (runresult (word "[" "" " "))"####,
        r####"No closing bracket for this open bracket."####,
    ),
    (
        r####"set res (runresult (word "(" "0" " ")"####,
        r####"RUNRESULT expected at least 1 input, a string or anonymous reporter and any input."####,
    ),
    (
        r####"set res (runresult (word ")" "(list)" " - 1")"####,
        r####"RUNRESULT expected at least 1 input, a string or anonymous reporter and any input."####,
    ),
    (
        r####"set res (+ 1)"####,
        r####"Missing input on the left."####,
    ),
    (r####"show + 1"####, r####"SHOW expected 1 input."####),
    (
        r####"set res 1 +"####,
        r####"+ expected 1 input on the right, a number."####,
    ),
    (
        r####"set res (1 + )"####,
        r####"Unexpected closing parenthesis."####,
    ),
    (
        r####"set res (list (list v1 2) (ifelse-value 0 [ 1 ] [ 2 ]))"####,
        r####"Nothing named V1 has been defined."####,
    ),
    (
        r####"foo"####,
        r####"Nothing named FOO has been defined."####,
    ),
    (
        r####"set res (map [ x -> v1 ] (v1 = (list)))"####,
        r####"Nothing named V1 has been defined."####,
    ),
    (
        r####"set res (runresult (word "(" "(list)" " "))"####,
        r####"No closing parenthesis for this open parenthesis."####,
    ),
    (
        r####"set res v2"####,
        r####"Nothing named V2 has been defined."####,
    ),
    (
        r####"set res foo"####,
        r####"Nothing named FOO has been defined."####,
    ),
    (
        r####"((reduce [ [a b] -> (filter [ true -> (n-values v3 [ v1 who ]) ] (map [ [v1 v2] -> q_ ] v3)) ] (word (list v1 0) (sublist v2 v2 1))) = (word (map [ [q_ v3] -> (n-values true [ e -> 2.5 ]) ] (sublist "a" who v3) x) (word x (n-values v1 [ [v1 v1] -> foo ])))"####,
        r####"Expected command."####,
    ),
    (
        r####"set res (map [ [v1 v2] (filter [ v1 v2 -> v3 ] "") ] (sublist -1 v3 x))"####,
        r####"Nothing named V3 has been defined."####,
    ),
    (
        r####"set res (n-values (map [ q_ -> v1 ] "a") [ x -> (filter [ q_ ] pi) ])"####,
        r####"Nothing named V1 has been defined."####,
    ),
    (
        r####"set res (n-values (map [ [q_ v2] -> v1 ] pi x) [ true -> (filter [ map -> true ] x) ])"####,
        r####"Nothing named X has been defined."####,
    ),
    (
        r####"set res (filter [ true -> (filter [ [v1 0] -> (runresult (word "( " ""a"" " * 2)")) ] (map [ [v1 0] -> x ] "a")) ] (filter [ v2 -> ] who))"####,
        r####"Expected a variable name here"####,
    ),
    (
        r####"set res v1"####,
        r####"Nothing named V1 has been defined."####,
    ),
    (
        r####"set res (runresult (word "( " "pi" " - 1"))"####,
        r####"No closing parenthesis for this open parenthesis."####,
    ),
    (
        r####"set res (map [ [v2 v3] -> v3 ] (n-values (sublist foo count turtles 0) [ e -> true ] ((sublist v1 pi v2) * (list v1 v1)))"####,
        r####"Nothing named FOO has been defined."####,
    ),
    (
        r####"set res (reduce [ [a b] -> (runresult (word "[ " "true" " ]")) ] (foreach (filter [ [ [v1] ] -> ] (reduce [ [a b] -> 1 ] v2)) [ [] -> ((map  1 ] x) < (map [ [v2 v2] -> "" ] v1 rt)) ]))"####,
        r####"Expected reporter."####,
    ),
    (
        r####"set res q_"####,
        r####"Nothing named Q_ has been defined."####,
    ),
    (
        r####"set res (list (runresult (word "" ""a"" " ]")) (n-values (2.5 < v2) [ pi -> (word v1 0) ]))"####,
        r####"Nothing named A has been defined."####,
    ),
    (
        r####"ask turtles [ (item (word (list 1 2) foo) (filter [ true -> "" ] 0)) ]"####,
        r####"Expected command."####,
    ),
    (
        r####"set res (runresult (word "[" (item (filter [ map -> "" ] foo) (word random-pycor true)) " +"))"####,
        r####"There is already a primitive reporter called MAP"####,
    ),
    (
        r####"set res (runresult (word "[" n-values (n-values q_ [ v1 -> v1 ]) [ "s" -> (list foo foo) ]) " +"))"####,
        r####"Nothing named Q_ has been defined."####,
    ),
    (
        r####"set res v3"####,
        r####"Nothing named V3 has been defined."####,
    ),
    (
        r####"set res (x < q_)"####,
        r####"Nothing named X has been defined."####,
    ),
    (
        r####"set res (word v2 v3)"####,
        r####"Nothing named V2 has been defined."####,
    ),
    (
        r####"set res (map [ true q_ ] "")"####,
        r####"Expected closing bracket."####,
    ),
    (
        r####"ask turtles [ (map [ [v1 0] -> ] (reduce [ [a b] -> who ] v3)) ]"####,
        r####"Expected command."####,
    ),
    (
        r####"set res (runresult (word ")" (map [ 0 -> (n-values v2 [ v1 v2 -> 0 ]) ] (list 1 2)) " "))"####,
        r####"Expected a variable name here"####,
    ),
    (
        r####"ask turtles [ true ]"####,
        r####"Expected command."####,
    ),
    (
        r####"set res (filter [ e -> (map [ [q_ v3] -> v2 ] who v3) ] foo)"####,
        r####"Expected a variable name here"####,
    ),
    (
        r####"set res (reduce [ [a b] -> foo ] (filter [ map -> ] foo))"####,
        r####"There is already a primitive reporter called MAP"####,
    ),
    (
        r####"set res (map [ pi -> (sublist q_ (ifelse-value v1 [ (list 1 2) ] [ v3 ]) (reduce [ [a b] -> q_ ] pi)) ] (n-values 2.5 [ [v1 v2] -> (map [ v2 -> q_ ] x) ]))"####,
        r####"Expected a variable name here"####,
    ),
    (
        r####"set res (item (map [ [v1 v1] -> (filter [ x -> count turtles ] v3) ] (reduce [ [a b] -> v2 ] "a")) (map [ [ [v1] ] -> (reduce [ [a b] -> -1 ] "a") ] (2.5 < v2)))"####,
        r####"There is already a local variable here called V1"####,
    ),
    (
        r####"set res (filter [ [v1] -> (map [ [v1 0] -> (map [ [q_ v2] -> (item v3 2.5) ] (foreach pi [ 1 ]) (filter [ "s" -> v3 ] 2.5)) ] v1) ] (filter [ "s" -> (list (foo * random-xcor) (v3 < v1)) ] (foreach q_ [ [v1 0] -> (list ticks "") ])))"####,
        r####"Expected a variable name here"####,
    ),
    (
        r####"set res (map [ map -> (ifelse-value foo [ 2.5 ] [ q_ ]) ] (v2 * v2))"####,
        r####"There is already a primitive reporter called MAP"####,
    ),
    (
        r####"set res (list (map [ [v1 v2] -> v3 ] (filter [ [v1 v1] -> v1 ] (list 1 2)) q_) (ifelse-value (list -1 x) [ (map [ (list 1 2) ] "") ] [ (map [ [v1 v2] -> (list) ] 1) ]))"####,
        r####"There is already a local variable here called V1"####,
    ),
    (
        r####"set res (filter [ pi -> (reduce [ [a b] -> (sublist v1 1 pi) ] (map [ [v2 v3] -> v3 ] v3 count turtles)) ] (reduce [ [a b] -> (n-values -1 [ q_ -> true ]) ] (runresult (word "(" foo " + 1)"))))"####,
        r####"Expected a variable name here"####,
    ),
    (
        r####"set res list x (map [ [] -> "" ] ""))"####,
        r####"Nothing named X has been defined."####,
    ),
    (
        r####"set res (filter [ [] -> (list 1 (map [ [v1 v2] -> v1 ] foo "a")) ] "a")"####,
        r####"Nothing named FOO has been defined."####,
    ),
    (r####"random-pycor"####, r####"Expected command."####),
    (
        r####"set res (sublist (map [ 0 -> 2.5 ] v2) (list pi x) (n-values foo [ map -> "a" ]))"####,
        r####"Expected a variable name here"####,
    ),
    (
        r####"set res (map [ v1 -> (foreach (map [ "s" -> 2.5 ] v2) [ [v1] -> (map [ [v1] -> v3 ] q_) ]) ] (sublist (item pi v2) (map [ [v2 v3] -> who ] 1 "") (map [ "s" -> count turtles ] count turtles)))"####,
        r####"Nothing named V2 has been defined."####,
    ),
    (
        r####"set res (runresult (word "[" (map [ [v1 v2] -> (map [ x -> q_ ] foo) ] (foreach q_ [ map -> true ])) " - 1"))"####,
        r####"Expected reporter."####,
    ),
    (
        r####"set res (filter [ map -> (map [ pi -> (map [ true -> v2 ] (reduce [ [a b] -> v3 ] q_)) ] (filter [ q_ -> (ifelse-value x [ v3 ] [ count turtles ]) ] (sublist foo (list 1 2) pi))) ] (item (map [ [v1 v1] -> ] (map [ e -> ] q_)) (n-values (n-values 1 [ [] -> count turtles ]) [ q_ -> (item 0 1) ])))"####,
        r####"There is already a primitive reporter called MAP"####,
    ),
    (
        r####"set res (sublist (item v2 (ifelse-value foo [ q_ ] [ x ])) (list 1 2) (word (item (list 1 2) q_) (n-values v3 [ "s" -> 2.5 ])))"####,
        r####"Nothing named V2 has been defined."####,
    ),
    (
        r####"set res who"####,
        r####"You can't use WHO in an observer context, because WHO is turtle-only."####,
    ),
    (
        r####"set res (filter [ [v1 0] -> (2.5 * random-xcor) ] v2"####,
        r####"Expected a variable name here"####,
    ),
    (
        r####"set res (item (runresult (word "[" (map [ true -> v1 ] -1) " + 1)")) who)"####,
        r####"Expected a variable name here"####,
    ),
    (
        r####"set res (item 1 (filter [ [] -> count turtles  foo))"####,
        r####"No closing bracket for this open bracket."####,
    ),
    (
        r####"set res (list (reduce [ [a b] -> (word (n-values ticks [ [] -> v3 ]) (map [ foo ] v3)) ] (map [ v1 -> (filter [ pi -> (list) ] v1) ] (filter [ x -> foo ] v2))) (filter [ (sublist (word 0 "a") (die * q_) v3) ] (list q_ (n-values -1 [ v1 v2 -> q_ ]))))"####,
        r####"Nothing named V2 has been defined."####,
    ),
    (
        r####"(filter [ "s" -> (n-values (map [ "s" -> random-xcor ] ticks) [ pi -> (list (list) x) ]) ] (sublist (filter [ pi -> v3 ] rt) (map [ v1 -> x ] v2) (n-values -1 [ v2 -> v1 ])))"####,
        r####"Expected command."####,
    ),
    (
        r####"set res (runresult (word "( " (word "a" (word foo 1)) " "))"####,
        r####"Nothing named FOO has been defined."####,
    ),
    (
        r####"set res (runresult (word "[ " "1" " + 1)"))"####,
        r####"No closing bracket for this open bracket."####,
    ),
    (
        r####"set res ((map [ map -> ticks ] x) * (list q_ v2))"####,
        r####"There is already a primitive reporter called MAP"####,
    ),
    (
        r####"set res (foreach (map [ v1 v2 -> ticks ] (filter [ v1 v2 -> (map [ [v1 0] -> -1 ] random-xcor) ] (item q_ v1))) [ q_ -> (map [ v2 -> ] (runresult (word "" "x" " + 1)"))) ])"####,
        r####"Expected reporter."####,
    ),
    (
        r####"set res (runresult (word "" "q_" " + 1)"))"####,
        r####"Nothing named Q_ has been defined."####,
    ),
    (
        r####"set res (filter [ [v1 v2] -> (ifelse-value foo [ v2 ] [ foo ]) ] (list q_ true))"####,
        r####"Nothing named Q_ has been defined."####,
    ),
    (
        r####"set res ((filter [ pi -> (n-values v3 [ q_ -> (list) ]) ] (map [ [v1 v1] x ] "")) + ((map [ [v1 v3] -> true ] v1 x) + (n-values v1 [ true -> q_ ])))"####,
        r####"Expected a variable name here"####,
    ),
    (
        r####"set res (map [ [q_ v2] -> (list (list) true) ] (map [ v1 v2 -> "a" ] (list 1 2)) (n-values 0 [ x ]))"####,
        r####"An anonymous procedures of two or more arguments must enclose its argument list in brackets"####,
    ),
    (
        r####"set res (runresult (word "[" (n-values (runresult (word "( " "q_" " * 2)")) [ map -> ]) " "))"####,
        r####"There is already a primitive reporter called MAP"####,
    ),
    (
        r####"ask turtles [ (list (item v1 (list count turtles "a")) (sublist (map [ [ [v1] ] -> v2 ] foo) (map [ e -> 2.5 ] count turtles) (map [ map -> v2 ] true))) ]"####,
        r####"Expected command."####,
    ),
    (
        r####"set res (runresult (word "" (map [ v1 v2 -> 1 ] (n-values 0 [ q_ -> (list) ])) " "))"####,
        r####"An anonymous procedures of two or more arguments must enclose its argument list in brackets"####,
    ),
    (
        r####"set res (filter [ [] -> (map [ (list 1 2) ] foo) ] random-xcor)"####,
        r####"Nothing named FOO has been defined."####,
    ),
    (
        r####"set res (runresult (word "[ " "1" " +"))"####,
        r####"No closing bracket for this open bracket."####,
    ),
    (
        r####"set res (list random-pycor v2)"####,
        r####"Nothing named V2 has been defined."####,
    ),
    (
        r####"set res (foreach (map [ 1 ] v1) [ x -> random-pycor ])"####,
        r####"Expected reporter."####,
    ),
    (
        r####"set res (map [ v1 v2 -> (word (filter [ q_ -> (item 0 v1) ] (map [ 0 -> q_ ] "a")) (map [ (list v2 count turtles) ] (map [ e -> q_ ] x))) ] (map [ random-pycor -> ((filter [ [ [v1] ] -> v1 ] x) + -1) ] (filter [ "s" (list v3 (list)) ] (map [ [v1 v2] -> v2 ] v3 (list)))))"####,
        r####"An anonymous procedures of two or more arguments must enclose its argument list in brackets"####,
    ),
    (
        r####"(runresult (word "[ " v1 " "))"####,
        r####"Expected command."####,
    ),
    (
        r####"set res (runresult word ")" "(list)" " "))"####,
        r####"Expected command."####,
    ),
    (
        r####"set res (map [ "s" -> (item foo (list)) ] (word q_ v3))"####,
        r####"Expected a variable name here"####,
    ),
    (
        r####"set res (word (ifelse-value (map [ [ [v1] ] -> (item pi pi) ] (foreach true [ pi (list) ])) [ q_ ] [ (n-values (foreach who [ v1 v2 -> v3 ]) [ [] -> (list (list 1 2) foo) ]) ]) (list (list (map [ e -> v3 ] q_) (item foo "a")) ((word "" (list)) * (foreach v1 [ [v1] -> x ]))))"####,
        r####"Expected a variable name here"####,
    ),
    (
        r####"set res (n-values (n-values ((list) = foo) [ [ [v1] ] -> (filter [ [ [v1] ] -> 1 ] v2) ]) [ v1 -> (filter [ e -> (map [ 0 -> v1 ] x) ] (list foo foo)) ])"####,
        r####"Nothing named FOO has been defined."####,
    ),
    (
        r####"set res (ifelse-value 1 [ v1 ] [ "" ])"####,
        r####"IFELSE-VALUE expected this input to be a TRUE/FALSE, but got a number instead"####,
    ),
    (
        r####"set res (map [ v2 -> (map [ [v1 v1] -> "a" ] v1) ] (n-values pi [ [] -> foo ]))"####,
        r####"Nothing named FOO has been defined."####,
    ),
    (
        r####"set res (word (map [ [] -> foo ] (list 1 2)) (map  x -> v1 ] random-xcor))"####,
        r####"Nothing named FOO has been defined."####,
    ),
    (
        r####"set res (runresult (word ")" "2.5" " * 2)"))"####,
        r####"Expected reporter."####,
    ),
    (
        r####"set res (runresult (word "(" (map [ [q_ v3] -> (list 1 "a") ] (list 1 2) (sublist true v2 who)) " ]"))"####,
        r####"Nothing named V2 has been defined."####,
    ),
    (
        r####"(n-values v3 [ [v1 v2] -> ])"####,
        r####"Expected command."####,
    ),
    (
        r####"set res (filter [ v1 -> (ifelse-value "" [ x ] [ (list 1 2) ]) ] (list who q_))"####,
        r####"Nothing named Q_ has been defined."####,
    ),
    (
        r####"set res (foreach (map [ true -> v3 ] "") [ (item q_ x) ])"####,
        r####"Expected reporter."####,
    ),
    (
        r####"ask turtles [ (ifelse-value "" [ v3 ] [ 0 ]) ]"####,
        r####"Expected command."####,
    ),
    (
        r####"set res (list (foreach v3 [ e -> "" ]) (ifelse-value x [ v3 ] [ rt ]))"####,
        r####"Expected reporter."####,
    ),
    (
        r####"set res (map [ (sublist (v3 = v2) who (runresult (word "" "(list 1 2)" " "))) ] (filter [ [v1 v2] -> (list v2 (list)) ] (foreach q_ [ [v1 v1] -> x ])))"####,
        r####"Expected reporter."####,
    ),
    (
        r####"set res (runresult (word "( " (item count turtles (map [ map -> (list) ] (list 1 2))) " "))"####,
        r####"There is already a primitive reporter called MAP"####,
    ),
    (
        r####"set res (item (list true v1) (map [ pi -> 1 ] v1))"####,
        r####"Nothing named V1 has been defined."####,
    ),
    (
        r####"ask turtles [ (n-values "" [ [v1 v1] -> (list 1 2) ]) ]"####,
        r####"Expected command."####,
    ),
    (
        r####"ask turtles [ (n-values (map [ map -> (list (list v1 foo) (sublist v2 v2 (list))) ] (map [ e (map [ 0 -> v1 ] 0) ] (n-values ticks [ [v1] -> ]))) [ [v1 v1] -> (n-values ((filter [ "s" -> random-xcor ] q_) < (n-values v3 [ v3 ])) [ [v1 v2] -> (runresult (word "[" (map [ [v1] -> pi ] v3) " )")) ]) ]) ]"####,
        r####"Expected command."####,
    ),
    (
        r####"set res (word (n-values (list 2.5 v2) [ true -> (map [ [v1 v2] -> x ] "") ]) (map [ map -> (n-values x [ q_ -> foo ]) ] (map [ [] -> count turtles ] v1)))"####,
        r####"Nothing named V2 has been defined."####,
    ),
    (
        r####"set res (n-values (word v3 foo) [ [v1 v1] -> (reduce [ [a b] -> v2 ] v3) ])"####,
        r####"Nothing named V3 has been defined."####,
    ),
    (
        r####"set res (item (map [ [v1 v2] -> (word foo foo) ] (map [ "s" -> "a" ] random-pycor)) (map [ e -> (item v3 v3) ] (map [ [ [v1] ] -> v3 ] v1)))"####,
        r####"Expected a variable name here"####,
    ),
    (
        r####"set res (runresult (word "[ " (map [ [v1 v2] -> ] (filter [ [ [v1] ] -> v3 ] q_)) " * 2)"))"####,
        r####"Expected a variable name here"####,
    ),
    (
        r####"ask turtles [ (foreach x [ v1 -> (map [ v1 -> (map [ [v1 v3] -> -1 ] (list) ticks) ] (item 0 v1)) ]) ]"####,
        r####"Nothing named X has been defined."####,
    ),
    (
        r####"set res (list v1 q_)"####,
        r####"Nothing named V1 has been defined."####,
    ),
    (
        r####"set res (map [ true -> who ] -1)"####,
        r####"Expected a variable name here"####,
    ),
    (
        r####"set res (runresult (word "[" "q_" " "))"####,
        r####"No closing bracket for this open bracket."####,
    ),
    (
        r####"set res (runresult (word "[ " (runresult (word "( " "-1" " + 1)")) " +"))"####,
        r####"No closing bracket for this open bracket."####,
    ),
    (
        r####"set res (map [ v1 -> v2 ] v2)"####,
        r####"Nothing named V2 has been defined."####,
    ),
    (
        r####"ask turtles [ (foreach q_ [ x -> 0 ] ]"####,
        r####"Nothing named Q_ has been defined."####,
    ),
    (r####"(item v1 -1)"####, r####"Expected command."####),
    (
        r####"set res (map [ [v1 0] -> (reduce [ [a b] -> (item v1 count turtles) ] (filter [ [ [v1] ] -> count turtles ] 2.5)) ] (map [ q_ -> (sublist true 2.5 random-pycor) ] (map [ q_ -> (list) ] pi)))"####,
        r####"Expected a variable name here"####,
    ),
    (
        r####"ask turtles [ (map [ [v1 v3] -> (n-values (reduce [ [a b] -> 2.5 ] q_) [ [ [v1] ] -> (ticks = "") ]) ] (map [ [v1 v3] -> (word x v1) ] (map [ q_ ] q_) (filter [ random-pycor fd ] (list))) (map [ [v1 v1] (n-values q_ [ v1 v2 -> q_ ]) ] (filter [ x ] count turtles))) ]"####,
        r####"Expected command."####,
    ),
    (
        r####"set res (map [ map -> (list (filter [ [ [v1] ] -> (filter [ v2 -> 1 ] v3) ] (foo < v3)) (sublist (reduce [ [a b] -> x ] foo) (ifelse-value (list 1 2) [ v2 ] [ q_ ]) (word foo v2))) ] "")"####,
        r####"There is already a primitive reporter called MAP"####,
    ),
    (
        r####"set res (word v3 (list 1 2))"####,
        r####"Nothing named V3 has been defined."####,
    ),
    (
        r####"set res (item (map [ [v1 x] -> q_ ] v1 1) (map [ v1 -> v3 ] x))"####,
        r####"Nothing named V1 has been defined."####,
    ),
    (
        r####"set res (item (list "a" (list 1 2)) (list v2 fd))"####,
        r####"Nothing named V2 has been defined."####,
    ),
    (
        r####"set res (word (ifelse-value (ifelse-value v1 [ 2.5 ] [ v3 ]) [ (map [ [v1 v1] -> v3 ] x) ] [ v2 ]) (filter [ v2 -> (foreach who [ [v1 v2] -> count turtles ]) ] (filter [ v2 -> foo ] random-xcor)))"####,
        r####"Nothing named V1 has been defined."####,
    ),
    (
        r####"set res (filter [ [ [v1] ] -> (sublist (runresult (word "" v3 " + 1)")) (list v1 (list)) (word q_ x)) ] (map [ random-pycor -> ] (map [ "s" -> x ] x)))"####,
        r####"Expected a variable name here"####,
    ),
    (
        r####"set res (map [ [v1 v3] -> (map [ e -> v1 ] (ticks * v2)) ] (foreach (filter [ "s" -> v1 ] 1) [ [v1 0] -> (filter [ v2 -> true ] v3) ]) (map [ [v1] -> (reduce [ [a b] -> (list 1 2) ] foo) ] (list foo "a")))"####,
        r####"Expected reporter."####,
    ),
    (
        r####"set res (word (foreach who [ v1 -> v3 ]) 0)"####,
        r####"Expected reporter."####,
    ),
    (
        r####"set res (map [ [q_ v3] -> (list (filter [ 0 -> pi ] x) (filter [ v2 -> v2 ] (list 1 2))) ] (n-values (item v2 v3) [ e -> (word q_ q_) ]) (map [ [] -> (foreach q_ [ map -> pi ]) ] (list q_ v2)))"####,
        r####"Nothing named V2 has been defined."####,
    ),
    (
        r####"set res (word foo (n-values (map [ [v2 v3] -> (sublist (list) q_ v2) ] (list v1 (list 1 2)) (foreach (list) [ [v1 v1] -> v2 ])) [ x -> (filter [ q_ (map [ [q_ v3] -> v2 ] random-xcor q_) ] (n-values x [ e -> x ])) ]))"####,
        r####"Nothing named FOO has been defined."####,
    ),
    (
        r####"set res (runresult (word "" (list (filter [ v2 -> foo ] (list 1 2)) (ifelse-value true [ random-pycor ] [ q_ ])) " + 1)"))"####,
        r####"Nothing named FOO has been defined."####,
    ),
    (
        r####"set res (map [ v1 -> (list (n-values v3 [ q_ -> "" ]) (who < random-pycor)) ] (foreach (map [ true -> v1 ] v2) [ e -> true ]))"####,
        r####"Expected reporter."####,
    ),
    (
        r####"set res (list who x)"####,
        r####"Nothing named X has been defined."####,
    ),
    (
        r####"set res (map [ [q_ v3] -> v2 ] random-xcor random-xcor)"####,
        r####"Nothing named V2 has been defined."####,
    ),
    (
        r####"set res (item (map [ random-pycor -> v2 ] (sublist (runresult (word "( " "lt" " - 1")) (list v2 who) v1)) (word (count turtles = -1) q_))"####,
        r####"There is already a primitive reporter called RANDOM-PYCOR"####,
    ),
    (
        r####"set res (runresult (word "(" (n-values who [ [v1 v2] -> x ]) " ]"))"####,
        r####"Nothing named X has been defined."####,
    ),
    (
        r####"set res (runresult (word "[ " (map [ v2 -> (map [ v2 -> pi ] true) ] v3) " ]"))"####,
        r####"Nothing named V3 has been defined."####,
    ),
    (
        r####"set res (list (reduce [ [a b -> (list 1 2) ] x) (foreach (list) [ q_ -> true ]))"####,
        r####"No closing bracket for this open bracket."####,
    ),
    (
        r####"set res (reduce [ [a b] -> (n-values v2 [ pi -> foo ]) ] (list v3 2.5))"####,
        r####"Nothing named V3 has been defined."####,
    ),
    (
        r####"set res (sublist (n-values v2 [ v2 -> count turtles ]) (list q_ (list 1 2)) (sublist v2 count turtles x))"####,
        r####"Nothing named V2 has been defined."####,
    ),
    (
        r####"set res (word (map [ [v1 0] -> map [ map -> pi ] "a") ] (n-values v3 [ [v1 v1] -> 2.5 ])) (item (map [ "s" -> x ] q_) (list who v1)))"####,
        r####"Expected a variable name here"####,
    ),
    (
        r####"set res (item "" (word random-pycor -1))"####,
        r####"ITEM expected this input to be a number, but got a string instead"####,
    ),
    (
        r####"set res (map [ [ [v1] ] -> v1 ] (n-values (map [ [ [v1] ] -> (ifelse-value random-pycor [ (list) ] [ 0 ]) ] (map [ x -> v3 ] foo)) [ v1 -> (foreach (list q_ true) [ true -> (0 + "") ]) ]))"####,
        r####"Expected a variable name here"####,
    ),
    (
        r####"set res (list x (map [ e -> v1 ] q_))"####,
        r####"Nothing named X has been defined."####,
    ),
    (
        r####"set res (runresult (word "[ " (n-values (reduce [ [a b] -> v1 ] foo) [ (map [ pi -> v3 ] true) ]) " ]"))"####,
        r####"Nothing named FOO has been defined."####,
    ),
    (
        r####"ask turtles [ (n-values (filter [ true (word (reduce [ [a b] -> who ] v2) (list x (list))) ] (list (map [ [q_ x] -> v2 ] foo v3) (list 2.5 v1))) [ [v1] -> (foreach foo [ [v1] -> (reduce [ [a b] -> (item x who) ] (map [ [v2 v2] -> -1 ] who (list 1 2))) ]) ]) ]"####,
        r####"Expected command."####,
    ),
    (
        r####"set res (map [ [v2 v3] -> v2 ] q_ 2.5)"####,
        r####"Nothing named Q_ has been defined."####,
    ),
    (
        r####"set res (word ticks ((reduce [ [a b] -> 1 ] -1) = "a"))"####,
        r####"REDUCE expected this input to be a list, but got a number instead"####,
    ),
    (
        r####"set res (runresult (word "( " "rt" " ]"))"####,
        r####"Expected reporter."####,
    ),
    (
        r####"set res (runresult (word "(" (sublist (list v1 die) (n-values "" [ [ [v1] ] -> foo ]) count turtles) " * 2)"))"####,
        r####"Nothing named V1 has been defined."####,
    ),
    (
        r####"set res (runresult (word "[" "-1" " + 1)"))"####,
        r####"No closing bracket for this open bracket."####,
    ),
    (
        r####"set res (reduce [ [a b] -> (list) ] (foreach 0 [ v1 v2] -> ticks ]))"####,
        r####"Expected reporter."####,
    ),
    (
        r####"set res (filter [ map -> (map [ pi -> (sublist 1 random-xcor pi) ] (list 1 true)) ] (foreach (filter [ random-pycor -> foo ] q_) [ "s" -> (foreach "" [ [v1] -> random-pycor ]) ]))"####,
        r####"There is already a primitive reporter called MAP"####,
    ),
    (
        r####"set res (runresult (word "(" ((list v3 -1) + (list v3 v1)) " "))"####,
        r####"Nothing named V3 has been defined."####,
    ),
];

#[test]
fn errors_come_in_the_order_netlogo_reads_the_code() {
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
