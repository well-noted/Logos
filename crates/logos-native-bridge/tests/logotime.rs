//! The `time` extension's LogoTimes on the native engine (`prims/time_ext.rs`), against NetLogo
//! 7.0.4: each case is commands and reporters observed afterwards; NetLogo's answers are in
//! `tests/data/logotime.json` and the native engine's must be the same. LogoTimes are compared
//! as `word` writes them.
//!
//! To record again (needs NetLogo 7.0.4 and the bridge jar; `LOGOS_BRIDGE_JAR` names one):
//! `cargo test -p logos-native-bridge --test logotime -- --ignored record`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use logos_bridge_client::{Bridge, BridgeConfig};
use serde_json::{Value as Json, json};

/// A case: its name, the commands, and the reporters (the model's code is [`CODE`]).
type Case = (&'static str, &'static str, &'static [&'static str]);

const CODE: &str = "extensions [ time ]
globals [ dt d dday g1 g2 g3 trail ]
to make
  clear-all
  set trail []
  set dt time:create \"2000-01-02 03:04:05.678\"
  set d time:create \"2000-01-02\"
  set dday time:create \"01-02\"
end
to-report w [ t ]
  report (word t)
end
to note [ x ]
  set trail lput (list x ticks) trail
end";

pub const CASES: &[Case] = &[
    (
        "create",
        "make",
        &[
            "w dt",
            "w d",
            "w dday",
            "w time:create \"2000-01-02T3:04:05.678\"",
            "w time:create \"2000-01-02 03:04:05\"",
            "w time:create \"2000-01-02 3:04\"",
            "w time:create \"2000-01-02 03\"",
            "w time:create \"2000/01/02 03:04:05.678\"",
            "w time:create \"2000-1-2 03:04:05.678\"",
            "w time:create \"2000-01-2\"",
            "w time:create \"2000/1/02\"",
            "w time:create \"1-02\"",
            "w time:create \"1/2\"",
            "w time:create \"2000-01-02 03:04:05.6\"",
            "w time:create \"2000-01-02 03:04:05.67891\"",
            "w time:create \"2000-02-29\"",
            "w time:create \"2000-02-30\"",
            "w time:create \"2000-13-01\"",
            "w time:create \"2000-01-01 25:00\"",
            "w time:create \"hello\"",
        ],
    ),
    (
        "create-with-format",
        "make",
        &[
            "w time:create-with-format \"01-02-2000 03:04:05.678\" \"MM-dd-yyyy HH:mm:ss.SSS\"",
            "w time:create-with-format \"01/02/2000\" \"MM/dd/yyyy\"",
            "w time:create-with-format \"01-02\" \"MM-dd\"",
            "w time:create-with-format \"2020/5/1 08:00:00\" \"yyyy/M/d HH:mm:ss\"",
            "w time:plus time:create-with-format \"2020/5/1 08:00:00\" \"yyyy/M/d HH:mm:ss\" 1 \"day\"",
            "w time:create-with-format \"2020/13/1 08:00:00\" \"yyyy/M/d HH:mm:ss\"",
        ],
    ),
    (
        "show",
        "make",
        &[
            "time:show dt \"EEEE, MMMM d, yyyy\"",
            "time:show dt \"yyyy-MM-dd HH:mm\"",
            "time:show dt \"H:mm\"",
            "time:show dt \"M/d/yyyy H:mm:ss\"",
            "time:show dt \"MMMM\"",
            "time:show dt \"MMM EEE\"",
            "time:show dt \"hh:mm a\"",
            "time:show dt \"h a\"",
            "time:show dt \"D yy\"",
            "time:show dt \"ss.SSS S SS\"",
            "time:show dt \"'at' HH 'o''clock'\"",
            "time:show d \"yyyy-MM-dd HH:mm:ss.SSS\"",
            "time:show dday \"MM/dd yyyy HH\"",
            "time:show (time:create \"2000-01-02 15:04:05\") \"h:mm a\"",
            "time:show (time:create \"2000-01-02 00:04:05\") \"h:mm a K k\"",
        ],
    ),
    (
        "get",
        "make",
        &[
            "map [ p -> time:get p dt ] [ \"year\" \"month\" \"day\" \"dayofyear\" \"dayofweek\" \"week\" \"hour\" \"minute\" \"second\" \"milli\" ]",
            "map [ p -> time:get p d ] [ \"year\" \"month\" \"day\" \"dayofyear\" \"dayofweek\" \"week\" \"hour\" \"minute\" \"second\" \"milli\" ]",
            "map [ p -> time:get p dday ] [ \"year\" \"month\" \"day\" \"dayofyear\" \"dayofweek\" \"week\" \"hour\" \"minute\" \"second\" \"milli\" ]",
            "map [ p -> time:get p dt ] [ \"Years\" \"dom\" \"doy\" \"julianday\" \"wday\" \"weeks\" ]",
        ],
    ),
    (
        "plus",
        "make",
        &[
            "map [ a -> w time:plus dt (item 0 a) (item 1 a) ] [ [ 10 \"milli\" ] [ 1.0 \"seconds\" ] [ 1.0 \"minutes\" ] [ 1440 \"minutes\" ] [ 1 \"week\" ] [ 1.5 \"weeks\" ] [ 1.0 \"months\" ] [ 1.5 \"months\" ] [ 2.5 \"months\" ] [ -2.5 \"months\" ] [ 1.0 \"years\" ] [ 2.3 \"day\" ] [ -2.3 \"day\" ] [ 0.0001 \"second\" ] [ -0.0004 \"second\" ] [ 1.7 \"hours\" ] [ 400 \"dayofyear\" ] ]",
            "map [ a -> w time:plus d (item 0 a) (item 1 a) ] [ [ 2.3 \"day\" ] [ -1 \"hour\" ] [ 23 \"hours\" ] [ 24 \"hours\" ] [ 1 \"month\" ] [ 13 \"months\" ] [ 1 \"year\" ] ]",
            "map [ a -> w time:plus dday (item 0 a) (item 1 a) ] [ [ 57 \"day\" ] [ 1 \"month\" ] [ -1 \"day\" ] [ 25 \"hours\" ] ]",
            "w time:plus (time:create \"2000-01-31\") 1 \"month\"",
            "w time:plus (time:create \"2000-02-29\") 1 \"year\"",
            "w time:plus (time:create \"02-28\") 1 \"day\"",
            "w time:plus dt 1 \"dayofweek\"",
        ],
    ),
    (
        "difference",
        "make",
        &[
            "time:difference-between (time:create \"2000-01-02 00:00\") (time:create \"2000-02-02 00:00\") \"days\"",
            "time:difference-between (time:create \"2000-01-02\") (time:create \"2001-02-02\") \"days\"",
            "time:difference-between (time:create \"01-02\") (time:create \"01-01\") \"hours\"",
            "time:difference-between (time:create \"2000-01-02\") (time:create \"2000-02-15\") \"months\"",
            "time:difference-between (time:create \"2000-01-02\") (time:create \"2000-02-01\") \"months\"",
            "time:difference-between (time:create \"2000-01-02\") (time:create \"1999-12-01\") \"months\"",
            "time:difference-between (time:create \"2000-01-02\") (time:create \"2001-02-03\") \"months\"",
            "time:difference-between (time:create \"2000-01-02\") (time:create \"2005-01-02\") \"years\"",
            "time:difference-between (time:create \"2000-01-02\") (time:create \"2001-01-01\") \"year\"",
            "time:difference-between dt (time:create \"2000-01-02 04:34:05.678\") \"minutes\"",
            "time:difference-between dt (time:create \"2000-01-02 04:34:05.679\") \"hours\"",
            "time:difference-between dt (time:create \"2000-01-12 03:04:05.678\") \"weeks\"",
            "time:difference-between dt (time:create \"2000-01-02 03:04:06\") \"milli\"",
            "time:difference-between dt (time:create \"2000-01-02 03:04:06\") \"second\"",
            "time:difference-between (time:create \"2000-01-02 23:00\") (time:create \"2000-03-02 01:00\") \"months\"",
            "time:difference-between (time:create \"01-02\") (time:create \"03-05\") \"months\"",
            "time:difference-between (time:create \"01-02\") (time:create \"03-05\") \"year\"",
            "time:difference-between d dt \"days\"",
        ],
    ),
    (
        "compare",
        "make",
        &[
            "time:is-before? (time:create \"2000-01-02\") (time:create \"2000-01-03\")",
            "time:is-before? (time:create \"2000-01-03\") (time:create \"2000-01-02\")",
            "time:is-after? (time:create \"2000-01-03\") (time:create \"2000-01-02\")",
            "time:is-equal? (time:create \"2000-01-02\") (time:create \"2000-01-02\")",
            "time:is-equal? dt (time:create \"2000-01-02 03:04:05.678\")",
            "time:is-between? (time:create \"2000-03-08\") (time:create \"1999-12-02\") (time:create \"2000-05-03\")",
            "time:is-between? (time:create \"2000-03-08\") (time:create \"2000-05-03\") (time:create \"1999-12-02\")",
            "time:is-between? d d (time:create \"2000-05-03\")",
            "time:is-before? dday (time:create \"12-31\")",
            "time:is-before? d dt",
            "time:is-after? dday d",
        ],
    ),
    (
        "anchor",
        "make \
         set g1 time:anchor-to-ticks dt 1 \"hour\" \
         set g2 time:anchor-to-ticks d 2 \"days\" \
         set g3 time:anchor-to-ticks dday 3 \"months\" \
         reset-ticks tick \
         set trail (list (w g1) (w g2) (w g3)) \
         set d time:copy g2 \
         tick tick-advance 0.5",
        &[
            "trail",
            "(list (w g1) (w g2) (w g3) (w d))",
            "time:get \"hour\" g1",
            "time:difference-between dt g1 \"hours\"",
            "time:is-after? g1 dt",
            "w time:plus g1 1 \"day\"",
        ],
    ),
    (
        "anchor-before-ticks",
        "make set g1 time:anchor-to-ticks dt 1 \"hour\" set trail (w g1)",
        &["trail"],
    ),
    (
        "schedule-at-times",
        "make reset-ticks \
         time:anchor-schedule dt 1 \"hour\" \
         time:schedule-event \"observer\" [ -> note \"b\" ] time:create \"2000-01-02 05:04:05.678\" \
         time:schedule-event \"observer\" [ -> note \"a\" ] time:create \"2000-01-02 04:34:05.678\" \
         time:schedule-event \"observer\" [ -> note \"c\" ] 3 \
         time:go-until time:create \"2000-01-02 05:34:05.678\"",
        &["trail", "ticks", "time:size-of-schedule"],
    ),
    (
        "schedule-date",
        "make reset-ticks \
         time:anchor-schedule d 1 \"day\" \
         time:schedule-event \"observer\" [ -> note \"a\" ] time:create \"2000-01-05\" \
         time:schedule-repeating-event-with-period \"observer\" [ -> note \"r\" ] 1 1 \"week\" \
         time:go-until 20",
        &["trail", "ticks"],
    ),
    (
        "schedule-month-period",
        "make reset-ticks \
         time:anchor-schedule dt 1 \"day\" \
         time:schedule-repeating-event-with-period \"observer\" [ -> note \"m\" ] 0 1 \"month\" \
         time:go-until 70",
        &["trail", "ticks"],
    ),
    (
        "schedule-not-anchored",
        "make reset-ticks time:schedule-event \"observer\" [ -> note \"a\" ] dt",
        &[],
    ),
    (
        "schedule-wrong-kind",
        "make reset-ticks time:anchor-schedule dt 1 \"hour\" time:schedule-event \"observer\" [ -> note \"a\" ] d",
        &[],
    ),
    (
        "go-until-not-anchored",
        "make reset-ticks time:go-until dt",
        &[],
    ),
    (
        "repeat-period-not-anchored",
        "make reset-ticks \
         time:schedule-repeating-event-with-period \"observer\" [ -> note \"a\" ] 1 1 \"day\"",
        &[],
    ),
    (
        "text-for-times",
        "make reset-ticks tick set g1 time:anchor-to-ticks \"2020/1/1 12:00:00\" 1 \"day\"",
        &[
            "w g1",
            "time:get \"year\" \"2000-01-02\"",
            "w time:plus \"2000-01-02\" 1 \"day\"",
            "time:difference-between \"2000-01-02\" \"2000-01-05\" \"days\"",
            "time:is-before? \"2000-01-02\" d",
            "time:show \"2000-01-02 03:04\" \"HH:mm\"",
            "w time:copy \"01-02\"",
            "time:get \"year\" 5",
            "time:get \"year\" \"soon\"",
        ],
    ),
    (
        "unit-error",
        "make",
        &[
            "time:difference-between dt dt \"dayofweek\"",
            "w time:anchor-to-ticks dt 1 \"dow\"",
        ],
    ),
    // Week letters, quarters and the like in patterns (FISHCODE): weeks start on Sunday and
    // week 1 holds January 1 (en-US); NetLogo's answers are in tests/data/logotime.json.
    (
        "weeks-show-2015-12-31",
        "make",
        &[
            "map [ p -> time:show time:create \"2015-12-31\" p ] [ \"w\" \"ww\" \"W\" \"Y\" \"YY\" \"YYYY\" \"YYYYY\" \"e\" \"ee\" \"eee\" \"eeee\" \"eeeee\" \"c\" \"ccc\" \"cccc\" \"F\" \"G\" \"GGGG\" \"Q\" \"QQ\" \"QQQ\" \"QQQQ\" \"q\" \"YYYY-ww\" \"ww/YYYY\" \"YYYY 'W'ww-e\" \"yyyy-ww\" \"YYYY-MM-dd\" \"w e\" ]",
        ],
    ),
    (
        "weeks-show-2016-01-01",
        "make",
        &[
            "map [ p -> time:show time:create \"2016-01-01\" p ] [ \"w\" \"ww\" \"W\" \"Y\" \"YY\" \"YYYY\" \"YYYYY\" \"e\" \"ee\" \"eee\" \"eeee\" \"eeeee\" \"c\" \"ccc\" \"cccc\" \"F\" \"G\" \"GGGG\" \"Q\" \"QQ\" \"QQQ\" \"QQQQ\" \"q\" \"YYYY-ww\" \"ww/YYYY\" \"YYYY 'W'ww-e\" \"yyyy-ww\" \"YYYY-MM-dd\" \"w e\" ]",
        ],
    ),
    (
        "weeks-show-2014-12-29",
        "make",
        &[
            "map [ p -> time:show time:create \"2014-12-29\" p ] [ \"w\" \"ww\" \"W\" \"Y\" \"YY\" \"YYYY\" \"YYYYY\" \"e\" \"ee\" \"eee\" \"eeee\" \"eeeee\" \"c\" \"ccc\" \"cccc\" \"F\" \"G\" \"GGGG\" \"Q\" \"QQ\" \"QQQ\" \"QQQQ\" \"q\" \"YYYY-ww\" \"ww/YYYY\" \"YYYY 'W'ww-e\" \"yyyy-ww\" \"YYYY-MM-dd\" \"w e\" ]",
        ],
    ),
    (
        "weeks-show-2000-01-01",
        "make",
        &[
            "map [ p -> time:show time:create \"2000-01-01\" p ] [ \"w\" \"ww\" \"W\" \"Y\" \"YY\" \"YYYY\" \"YYYYY\" \"e\" \"ee\" \"eee\" \"eeee\" \"eeeee\" \"c\" \"ccc\" \"cccc\" \"F\" \"G\" \"GGGG\" \"Q\" \"QQ\" \"QQQ\" \"QQQQ\" \"q\" \"YYYY-ww\" \"ww/YYYY\" \"YYYY 'W'ww-e\" \"yyyy-ww\" \"YYYY-MM-dd\" \"w e\" ]",
        ],
    ),
    (
        "weeks-show-2012-12-30",
        "make",
        &[
            "map [ p -> time:show time:create \"2012-12-30\" p ] [ \"w\" \"ww\" \"W\" \"Y\" \"YY\" \"YYYY\" \"YYYYY\" \"e\" \"ee\" \"eee\" \"eeee\" \"eeeee\" \"c\" \"ccc\" \"cccc\" \"F\" \"G\" \"GGGG\" \"Q\" \"QQ\" \"QQQ\" \"QQQQ\" \"q\" \"YYYY-ww\" \"ww/YYYY\" \"YYYY 'W'ww-e\" \"yyyy-ww\" \"YYYY-MM-dd\" \"w e\" ]",
        ],
    ),
    (
        "weeks-show-2017-01-01",
        "make",
        &[
            "map [ p -> time:show time:create \"2017-01-01\" p ] [ \"w\" \"ww\" \"W\" \"Y\" \"YY\" \"YYYY\" \"YYYYY\" \"e\" \"ee\" \"eee\" \"eeee\" \"eeeee\" \"c\" \"ccc\" \"cccc\" \"F\" \"G\" \"GGGG\" \"Q\" \"QQ\" \"QQQ\" \"QQQQ\" \"q\" \"YYYY-ww\" \"ww/YYYY\" \"YYYY 'W'ww-e\" \"yyyy-ww\" \"YYYY-MM-dd\" \"w e\" ]",
        ],
    ),
    (
        "weeks-show-2016-12-31",
        "make",
        &[
            "map [ p -> time:show time:create \"2016-12-31\" p ] [ \"w\" \"ww\" \"W\" \"Y\" \"YY\" \"YYYY\" \"YYYYY\" \"e\" \"ee\" \"eee\" \"eeee\" \"eeeee\" \"c\" \"ccc\" \"cccc\" \"F\" \"G\" \"GGGG\" \"Q\" \"QQ\" \"QQQ\" \"QQQQ\" \"q\" \"YYYY-ww\" \"ww/YYYY\" \"YYYY 'W'ww-e\" \"yyyy-ww\" \"YYYY-MM-dd\" \"w e\" ]",
        ],
    ),
    (
        "weeks-show-2018-12-31",
        "make",
        &[
            "map [ p -> time:show time:create \"2018-12-31\" p ] [ \"w\" \"ww\" \"W\" \"Y\" \"YY\" \"YYYY\" \"YYYYY\" \"e\" \"ee\" \"eee\" \"eeee\" \"eeeee\" \"c\" \"ccc\" \"cccc\" \"F\" \"G\" \"GGGG\" \"Q\" \"QQ\" \"QQQ\" \"QQQQ\" \"q\" \"YYYY-ww\" \"ww/YYYY\" \"YYYY 'W'ww-e\" \"yyyy-ww\" \"YYYY-MM-dd\" \"w e\" ]",
        ],
    ),
    (
        "weeks-show-2021-01-03",
        "make",
        &[
            "map [ p -> time:show time:create \"2021-01-03\" p ] [ \"w\" \"ww\" \"W\" \"Y\" \"YY\" \"YYYY\" \"YYYYY\" \"e\" \"ee\" \"eee\" \"eeee\" \"eeeee\" \"c\" \"ccc\" \"cccc\" \"F\" \"G\" \"GGGG\" \"Q\" \"QQ\" \"QQQ\" \"QQQQ\" \"q\" \"YYYY-ww\" \"ww/YYYY\" \"YYYY 'W'ww-e\" \"yyyy-ww\" \"YYYY-MM-dd\" \"w e\" ]",
        ],
    ),
    (
        "weeks-show-2022-12-31",
        "make",
        &[
            "map [ p -> time:show time:create \"2022-12-31\" p ] [ \"w\" \"ww\" \"W\" \"Y\" \"YY\" \"YYYY\" \"YYYYY\" \"e\" \"ee\" \"eee\" \"eeee\" \"eeeee\" \"c\" \"ccc\" \"cccc\" \"F\" \"G\" \"GGGG\" \"Q\" \"QQ\" \"QQQ\" \"QQQQ\" \"q\" \"YYYY-ww\" \"ww/YYYY\" \"YYYY 'W'ww-e\" \"yyyy-ww\" \"YYYY-MM-dd\" \"w e\" ]",
        ],
    ),
    (
        "weeks-show-2025-12-28",
        "make",
        &[
            "map [ p -> time:show time:create \"2025-12-28\" p ] [ \"w\" \"ww\" \"W\" \"Y\" \"YY\" \"YYYY\" \"YYYYY\" \"e\" \"ee\" \"eee\" \"eeee\" \"eeeee\" \"c\" \"ccc\" \"cccc\" \"F\" \"G\" \"GGGG\" \"Q\" \"QQ\" \"QQQ\" \"QQQQ\" \"q\" \"YYYY-ww\" \"ww/YYYY\" \"YYYY 'W'ww-e\" \"yyyy-ww\" \"YYYY-MM-dd\" \"w e\" ]",
        ],
    ),
    (
        "weeks-show-2004-12-26",
        "make",
        &[
            "map [ p -> time:show time:create \"2004-12-26\" p ] [ \"w\" \"ww\" \"W\" \"Y\" \"YY\" \"YYYY\" \"YYYYY\" \"e\" \"ee\" \"eee\" \"eeee\" \"eeeee\" \"c\" \"ccc\" \"cccc\" \"F\" \"G\" \"GGGG\" \"Q\" \"QQ\" \"QQQ\" \"QQQQ\" \"q\" \"YYYY-ww\" \"ww/YYYY\" \"YYYY 'W'ww-e\" \"yyyy-ww\" \"YYYY-MM-dd\" \"w e\" ]",
        ],
    ),
    (
        "weeks-show-kinds",
        "make",
        &[
            "map [ p -> time:show time:create \"2015-12-31 13:45:06.789\" p ] [ \"YYYY-ww e\" \"w\" \"W F\" \"A n N g\" ]",
            "map [ p -> time:show time:create \"12-31\" p ] [ \"w\" \"YYYY\" \"e\" \"YYYY-ww\" ]",
            "map [ p -> time:show time:create \"01-01\" p ] [ \"w\" \"YYYY\" \"e\" \"YYYY-ww\" ]",
            "map [ p -> time:show time:create \"2015-12-31 13:45:06.789\" p ] [ \"B\" \"BBBB\" \"BBBBB\" ]",
            "time:show time:create \"2015-12-31 00:00:00\" \"B BBBBB\"",
            "time:show time:create \"2015-12-31 00:00:30\" \"B BBBBB\"",
            "time:show time:create \"2015-12-31 00:01\" \"B BBBBB\"",
            "time:show time:create \"2015-12-31 05:59:59\" \"B BBBBB\"",
            "time:show time:create \"2015-12-31 06:00\" \"B BBBBB\"",
            "time:show time:create \"2015-12-31 11:59:59\" \"B BBBBB\"",
            "time:show time:create \"2015-12-31 12:00:00\" \"B BBBBB\"",
            "time:show time:create \"2015-12-31 12:00:30\" \"B BBBBB\"",
            "time:show time:create \"2015-12-31 12:01\" \"B BBBBB\"",
            "time:show time:create \"2015-12-31 17:59:59\" \"B BBBBB\"",
            "time:show time:create \"2015-12-31 18:00\" \"B BBBBB\"",
            "time:show time:create \"2015-12-31 20:59:59\" \"B BBBBB\"",
            "time:show time:create \"2015-12-31 21:00\" \"B BBBBB\"",
            "time:show time:create \"2015-12-31 23:59:59\" \"B BBBBB\"",
        ],
    ),
    (
        "weeks-bad-00",
        "make",
        &["time:show time:create \"2015-12-31 13:45:06.789\" \"www\""],
    ),
    (
        "weeks-bad-01",
        "make",
        &["time:show time:create \"2015-12-31 13:45:06.789\" \"WW\""],
    ),
    (
        "weeks-bad-02",
        "make",
        &["time:show time:create \"2015-12-31 13:45:06.789\" \"cc\""],
    ),
    (
        "weeks-bad-03",
        "make",
        &["time:show time:create \"2015-12-31 13:45:06.789\" \"ddd\""],
    ),
    (
        "weeks-bad-04",
        "make",
        &["time:show time:create \"2015-12-31 13:45:06.789\" \"HHH\""],
    ),
    (
        "weeks-bad-05",
        "make",
        &["time:show time:create \"2015-12-31 13:45:06.789\" \"DDDD\""],
    ),
    (
        "weeks-bad-06",
        "make",
        &["time:show time:create \"2015-12-31 13:45:06.789\" \"MMMMMM\""],
    ),
    (
        "weeks-bad-07",
        "make",
        &["time:show time:create \"2015-12-31 13:45:06.789\" \"aa\""],
    ),
    (
        "weeks-bad-08",
        "make",
        &["time:show time:create \"2015-12-31 13:45:06.789\" \"EEEEEE\""],
    ),
    (
        "weeks-bad-09",
        "make",
        &["time:show time:create \"2015-12-31 13:45:06.789\" \"eeeeee\""],
    ),
    (
        "weeks-bad-10",
        "make",
        &["time:show time:create \"2015-12-31 13:45:06.789\" \"wwww\""],
    ),
    (
        "weeks-bad-11",
        "make",
        &["time:show time:create \"2015-12-31 13:45:06.789\" \"FF\""],
    ),
    (
        "weeks-bad-12",
        "make",
        &["time:show time:create \"2015-12-31 13:45:06.789\" \"QQQQQQ\""],
    ),
    (
        "weeks-bad-13",
        "make",
        &["time:show time:create \"2015-12-31 13:45:06.789\" \"SSSSSSSSSS\""],
    ),
    (
        "weeks-bad-14",
        "make",
        &["time:show time:create \"2015-12-31 13:45:06.789\" \"V\""],
    ),
    (
        "weeks-bad-15",
        "make",
        &["time:show time:create \"2015-12-31 13:45:06.789\" \"l\""],
    ),
    (
        "weeks-bad-16",
        "make",
        &["time:show time:create \"2015-12-31 13:45:06.789\" \"z\""],
    ),
    (
        "weeks-bad-17",
        "make",
        &["time:show time:create \"2015-12-31 13:45:06.789\" \"Z\""],
    ),
    (
        "weeks-get",
        "make",
        &[
            "map [ d -> time:get \"week\" time:create d ] [ \"2015-12-31\" \"2016-01-01\" \"2014-12-29\" \"2000-01-01\" \"2012-12-30\" \"2017-01-01\" \"2016-12-31\" \"2018-12-31\" \"2021-01-03\" \"2022-12-31\" \"2025-12-28\" \"2004-12-26\" ]",
            "map [ d -> time:get \"dayofweek\" time:create d ] [ \"2015-12-31\" \"2016-01-01\" \"2014-12-29\" \"2000-01-01\" \"2012-12-30\" \"2017-01-01\" \"2016-12-31\" \"2018-12-31\" \"2021-01-03\" \"2022-12-31\" \"2025-12-28\" \"2004-12-26\" ]",
            "map [ d -> time:get \"dayofyear\" time:create d ] [ \"2015-12-31\" \"2016-01-01\" \"2014-12-29\" \"2000-01-01\" \"2012-12-30\" \"2017-01-01\" \"2016-12-31\" \"2018-12-31\" \"2021-01-03\" \"2022-12-31\" \"2025-12-28\" \"2004-12-26\" ]",
            "map [ u -> time:get u time:create \"2015-12-31\" ] [ \"week\" \"weeks\" \"weekday\" \"wday\" \"dow\" ]",
        ],
    ),
    (
        "weeks-parse",
        "make",
        &[
            "w time:create-with-format \"2015-12-31 1\" \"yyyy-MM-dd w\"",
            "w time:create-with-format \"2016-01-01 1\" \"YYYY-MM-dd w\"",
            "w time:create-with-format \"2016-01-01\" \"YYYY-MM-dd\"",
            "w time:create-with-format \"2015-12-31\" \"YYYY-MM-dd\"",
            "w time:create-with-format \"2016-01-03\" \"YYYY-MM-dd\"",
            "w time:create-with-format \"2015-12-31 5\" \"yyyy-MM-dd W\"",
            "w time:create-with-format \"2015-12-31 5\" \"yyyy-MM-dd e\"",
            "w time:create-with-format \"2016-01-01 6\" \"yyyy-MM-dd c\"",
            "w time:create-with-format \"2016-01-01 6\" \"yyyy-MM-dd e\"",
            "w time:create-with-format \"2015-12-31 AD\" \"yyyy-MM-dd G\"",
            "w time:create-with-format \"2015-12-31 01\" \"yyyy-MM-dd ww\"",
            "w time:create-with-format \"2016-12-31 53\" \"yyyy-MM-dd ww\"",
            "w time:create-with-format \"2015-12-31 3\" \"yyyy-MM-dd F\"",
            "w time:create-with-format \"2015-12-31 4\" \"yyyy-MM-dd q\"",
            "w time:create-with-format \"Monday 4 Jan 2016\" \"EEEE d MMM yyyy\"",
            "w time:create-with-format \"Wed 6 Jan 2016\" \"EEE d MMM yyyy\"",
            "w time:create-with-format \"2016-01-01T10:00\" \"yyyy-MM-dd HH:mm\"",
            "w time:create-with-format \"2016-01\" \"YYYY-ww\"",
            "w time:create-with-format \"2015-53\" \"YYYY-ww\"",
            "w time:create-with-format \"2016-01-1\" \"YYYY-ww-e\"",
            "w time:create-with-format \"2016 01 7\" \"YYYY ww e\"",
            "w time:create-with-format \"2015-12-31 53\" \"yyyy-MM-dd ww\"",
            "w time:create-with-format \"2015-12-31 2016\" \"yyyy-MM-dd YYYY\"",
            "w time:create-with-format \"2015-12-31 4\" \"yyyy-MM-dd c\"",
            "w time:create-with-format \"2015-12-31 4\" \"yyyy-MM-dd F\"",
            "w time:create-with-format \"2015-12-31 1\" \"yyyy-MM-dd e\"",
            "w time:create-with-format \"2016 01\" \"yyyy ww\"",
            "w time:create-with-format \"2016-01 5\" \"YYYY-ww e\"",
            "w time:create-with-format \"1 2016\" \"w YYYY\"",
            "w time:create-with-format \"2015-12-31 3\" \"yyyy-MM-dd q\"",
            "w time:create-with-format \"2016-01-01T10:00\" \"yyyy-MM-dd'T'HH:mm\"",
            "w time:create-with-format \"Tue 5 Jan 2016\" \"EEE d MMM yyyy\"",
            "w time:create-with-format \"2015-12-31 Wed\" \"yyyy-MM-dd EEE\"",
            "w time:create-with-format \"2015-12-31 Thursday\" \"yyyy-MM-dd eeee\"",
        ],
    ),
];

/// A model with the code and a 33 by 33 world that wraps.
fn model() -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[{CODE}]]></code>
  <widgets>
    <view x="210" wrappingAllowedX="true" y="10" frameRate="30.0" minPycor="-16" height="439" showTickCounter="true" patchSize="13.0" fontSize="10" wrappingAllowedY="true" width="439" tickCounterLabel="ticks" maxPycor="16" updateMode="1" maxPxcor="16" minPxcor="-16"></view>
  </widgets>
  <info></info>
  <turtleShapes></turtleShapes>
  <linkShapes></linkShapes>
</model>
"#
    )
}

fn data_file() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/logotime.json")
}

/// An exception's own text: without the class, or the extension's prefix.
fn plain(message: &str) -> String {
    let m = message
        .strip_prefix("Extension exception: ")
        .unwrap_or(message);
    match m.find("Exception: ") {
        Some(i) => m[i + "Exception: ".len()..].to_owned(),
        None => m.to_owned(),
    }
}

/// Each case's answers on a bridge: each reporter's value or error, or the commands' error.
fn answers(bridge: &Bridge) -> Json {
    let mut out = serde_json::Map::new();
    for (name, commands, reporters) in CASES {
        let ws = bridge.open_string(&model()).expect("open").workspace;
        let answer = match bridge.command_with_timeout(ws, commands, Duration::from_secs(60)) {
            Err(e) => json!({ "error": e.to_string() }),
            Ok(()) => {
                let observed = bridge.call(
                    "workspace.observe",
                    json!({ "workspace": ws, "reporters": reporters }),
                    Duration::from_secs(60),
                );
                // NetLogo's bridge gives a Java exception that is not the extension's own for
                // the whole observation; the native engine gives it for the reporter. A case
                // named `weeks-bad-*` has one reporter and is compared by the exception's text.
                let single = name.starts_with("weeks-bad");
                match observed {
                    Err(logos_bridge_client::ClientError::Rpc(r)) if single => {
                        json!({ "error": plain(&r.message) })
                    }
                    Err(e) => panic!("observe: {e}"),
                    Ok(observed) => {
                        let values: Vec<Json> = observed["values"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|v| match v.get("error") {
                                Some(e) if single => json!({ "error": plain(e["message"].as_str().unwrap_or_default()) }),
                                Some(e) => json!({ "error": e["message"] }),
                                None => v.clone(),
                            })
                            .collect();
                        if single {
                            values[0].clone()
                        } else {
                            Json::Array(values)
                        }
                    }
                }
            }
        };
        out.insert((*name).into(), answer);
        let _ = bridge.dispose(ws);
    }
    Json::Object(out)
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar; writes tests/data/logotime.json"]
fn record() {
    let home = logos_bridge_client::find_netlogo_home("7.0.4").expect("NetLogo 7.0.4");
    let jar = std::env::var_os("LOGOS_BRIDGE_JAR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../bridge/build/libs/logos-bridge-0.0.0.jar")
        });
    let bridge = Bridge::spawn(&BridgeConfig::new(home, "7.0.4", jar)).expect("the bridge");
    let recorded = answers(&bridge);
    std::fs::write(
        data_file(),
        serde_json::to_string_pretty(&recorded).unwrap() + "\n",
    )
    .unwrap();
    let _ = bridge.shutdown();
}

#[test]
fn logotimes_match_netlogo() {
    let want: Json =
        serde_json::from_str(&std::fs::read_to_string(data_file()).expect("the recording"))
            .unwrap();
    let bridge = logos_native_bridge::start().expect("the native bridge");
    let got = answers(&bridge);
    let mut differ = Vec::new();
    for (name, _, reporters) in CASES {
        if got[name] == want[name] {
            continue;
        }
        let (w, g) = (&want[name], &got[name]);
        match (w.as_array(), g.as_array()) {
            (Some(w), Some(g)) => {
                for (i, r) in reporters.iter().enumerate() {
                    if w.get(i) != g.get(i) {
                        differ.push(format!(
                            "{name}: {r}\n  NetLogo: {}\n  native:  {}",
                            w.get(i).unwrap_or(&Json::Null),
                            g.get(i).unwrap_or(&Json::Null)
                        ));
                    }
                }
            }
            _ => differ.push(format!("{name}\n  NetLogo: {w}\n  native:  {g}")),
        }
    }
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}
