//! Differential fuzz: `read-from-string`.
//! Every answer is NetLogo 7.0.4's, recorded by running the program through its bridge (an
//! error is the message, with the bridge's "Runtime error: " put on compile errors trimmed; inside
//! `carefully`, the `error-message`, or "no error"), so no NetLogo is needed here. The code runs
//! from the observer.

mod common;

use common::blank;
use logos_engine_native::Value;

const CODE: &str = r#"globals [ res ]
turtles-own [ val ]
patches-own [ pv ]
to setup
  crt 2 [ setxy 1 1 ]
end"#;

/// `read-from-string` of text made of pieces (a string cut short, a number with something after it, a
/// backslash, a number too large for NetLogo's reader), each answer the `error-message` or the string
/// it reads.
const READ: &[(&str, &str)] = &[
    (
        "carefully [ set res (read-from-string \"\\\"q\\\"\") ] [ set res error-message ]",
        "q",
    ),
    (
        "carefully [ set res (read-from-string \"\\\"q\") ] [ set res error-message ]",
        "Closing double quote is missing",
    ),
    (
        "carefully [ set res (read-from-string \"q\\\"\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"9007199254740993\") ] [ set res error-message ]",
        "9007199254740993 is too large to be represented exactly as an integer in NetLogo",
    ),
    (
        "carefully [ set res (read-from-string \"[\") ] [ set res error-message ]",
        "No closing bracket for this open bracket.",
    ),
    (
        "carefully [ set res (read-from-string \"]\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"Z\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"a\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"ÃÃ\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \":\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"/\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \" \") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"-\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \".\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"(\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \")\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"{\") ] [ set res error-message ]",
        "Expected breed",
    ),
    (
        "carefully [ set res (read-from-string \"+5\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"5-\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"1.5.2\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"0x10\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"\\\\\\\"\") ] [ set res error-message ]",
        "This non-standard character is not allowed.",
    ),
    (
        "carefully [ set res (read-from-string \"\\\\\\\\\") ] [ set res error-message ]",
        "This non-standard character is not allowed.",
    ),
    (
        "carefully [ set res (read-from-string \"\\\"\") ] [ set res error-message ]",
        "Closing double quote is missing",
    ),
    (
        "carefully [ set res (read-from-string \"1/2\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"--5\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"\\\"q\\\"\\\"q\\\"\") ] [ set res error-message ]",
        "Extra characters after literal.",
    ),
    (
        "carefully [ set res (read-from-string \"\\\"q\\\"\\\"q\") ] [ set res error-message ]",
        "Closing double quote is missing",
    ),
    (
        "carefully [ set res (read-from-string \"\\\"q\\\"q\\\"\") ] [ set res error-message ]",
        "Extra characters after literal.",
    ),
    (
        "carefully [ set res (read-from-string \"\\\"q\\\"3.5\") ] [ set res error-message ]",
        "Extra characters after literal.",
    ),
    (
        "carefully [ set res (read-from-string \"\\\"q\\\"-13\") ] [ set res error-message ]",
        "Extra characters after literal.",
    ),
    (
        "carefully [ set res (read-from-string \"\\\"q\\\"0\") ] [ set res error-message ]",
        "Extra characters after literal.",
    ),
    (
        "carefully [ set res (read-from-string \"\\\"q\\\"1.0E16\") ] [ set res error-message ]",
        "Extra characters after literal.",
    ),
    (
        "carefully [ set res (read-from-string \"\\\"q\\\"1.0E20\") ] [ set res error-message ]",
        "Extra characters after literal.",
    ),
    (
        "carefully [ set res (read-from-string \"\\\"q\\\"2147483648\") ] [ set res error-message ]",
        "Extra characters after literal.",
    ),
    (
        "carefully [ set res (read-from-string \"\\\"q\\\"9007199254740993\") ] [ set res error-message ]",
        "9007199254740993 is too large to be represented exactly as an integer in NetLogo",
    ),
    (
        "carefully [ set res (read-from-string \"\\\"q\\\"1e5\") ] [ set res error-message ]",
        "Extra characters after literal.",
    ),
    (
        "carefully [ set res (read-from-string \"\\\"q\\\"[1 2]\") ] [ set res error-message ]",
        "Extra characters after literal.",
    ),
    (
        "carefully [ set res (read-from-string \"\\\"q\\\"[\") ] [ set res error-message ]",
        "Extra characters after literal.",
    ),
    (
        "carefully [ set res (read-from-string \"\\\"q\\\"]\") ] [ set res error-message ]",
        "Extra characters after literal.",
    ),
    (
        "carefully [ set res (read-from-string \"\\\"q\\\"e\") ] [ set res error-message ]",
        "Extra characters after literal.",
    ),
    (
        "carefully [ set res (read-from-string \"\\\"q\\\"a\") ] [ set res error-message ]",
        "Extra characters after literal.",
    ),
    (
        "carefully [ set res (read-from-string \"\\\"q\\\"-\") ] [ set res error-message ]",
        "Extra characters after literal.",
    ),
    (
        "carefully [ set res (read-from-string \"\\\"q\\\"1.5.2\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"\\\"q\\\"-0\") ] [ set res error-message ]",
        "Extra characters after literal.",
    ),
    (
        "carefully [ set res (read-from-string \"\\\"q-13\") ] [ set res error-message ]",
        "Closing double quote is missing",
    ),
    (
        "carefully [ set res (read-from-string \"\\\"q[1 2]\") ] [ set res error-message ]",
        "Closing double quote is missing",
    ),
    (
        "carefully [ set res (read-from-string \"\\\"qtrue\") ] [ set res error-message ]",
        "Closing double quote is missing",
    ),
    (
        "carefully [ set res (read-from-string \"\\\"q(\") ] [ set res error-message ]",
        "Closing double quote is missing",
    ),
    (
        "carefully [ set res (read-from-string \"\\\"q\\\\\\\"\") ] [ set res error-message ]",
        "Closing double quote is missing",
    ),
    (
        "carefully [ set res (read-from-string \"\\\"q--5\") ] [ set res error-message ]",
        "Closing double quote is missing",
    ),
    (
        "carefully [ set res (read-from-string \"q\\\"1.0E16\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"q\\\"]\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"q\\\":\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"q\\\"{\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"q\\\"\\\"\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"3.5\\\"q\") ] [ set res error-message ]",
        "Closing double quote is missing",
    ),
    (
        "carefully [ set res (read-from-string \"3.5[\") ] [ set res error-message ]",
        "Extra characters after literal.",
    ),
    (
        "carefully [ set res (read-from-string \"3.5nobody\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"3.5{\") ] [ set res error-message ]",
        "Extra characters after literal.",
    ),
    (
        "carefully [ set res (read-from-string \"3.5\\\"\") ] [ set res error-message ]",
        "Closing double quote is missing",
    ),
    (
        "carefully [ set res (read-from-string \"-13\\\"q\") ] [ set res error-message ]",
        "Closing double quote is missing",
    ),
    (
        "carefully [ set res (read-from-string \"-13e\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"-13/\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"-131.5.2\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"-131/2\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"0[1 2]\") ] [ set res error-message ]",
        "Extra characters after literal.",
    ),
    (
        "carefully [ set res (read-from-string \"0true\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"0{\") ] [ set res error-message ]",
        "Extra characters after literal.",
    ),
    (
        "carefully [ set res (read-from-string \"0\\\"\") ] [ set res error-message ]",
        "Closing double quote is missing",
    ),
    (
        "carefully [ set res (read-from-string \"1.0E16q\\\"\") ] [ set res error-message ]",
        "1.0E16q is too large to be represented exactly as an integer in NetLogo",
    ),
    (
        "carefully [ set res (read-from-string \"1.0E161e5\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"1.0E16ÃÃ\") ] [ set res error-message ]",
        "1.0E16ÃÃ is too large to be represented exactly as an integer in NetLogo",
    ),
    (
        "carefully [ set res (read-from-string \"1.0E16(\") ] [ set res error-message ]",
        "Extra characters after literal.",
    ),
    (
        "carefully [ set res (read-from-string \"1.0E16\\\\\\\"\") ] [ set res error-message ]",
        "This non-standard character is not allowed.",
    ),
    (
        "carefully [ set res (read-from-string \"1.0E16--5\") ] [ set res error-message ]",
        "1.0E16--5 is too large to be represented exactly as an integer in NetLogo",
    ),
    (
        "carefully [ set res (read-from-string \"1.0E201.0E20\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"1.0E20e\") ] [ set res error-message ]",
        "1.0E20e is too large to be represented exactly as an integer in NetLogo",
    ),
    (
        "carefully [ set res (read-from-string \"1.0E20/\") ] [ set res error-message ]",
        "1.0E20/ is too large to be represented exactly as an integer in NetLogo",
    ),
    (
        "carefully [ set res (read-from-string \"1.0E205-\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"1.0E20E\") ] [ set res error-message ]",
        "1.0E20E is too large to be represented exactly as an integer in NetLogo",
    ),
    (
        "carefully [ set res (read-from-string \"2147483648-13\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"2147483648Z\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"2147483648-\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"21474836480x10\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"2147483648--5\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"90071992547409939007199254740993\") ] [ set res error-message ]",
        "90071992547409939007199254740993 is too large to be represented exactly as an integer in NetLogo",
    ),
    (
        "carefully [ set res (read-from-string \"9007199254740993ÃÃ\") ] [ set res error-message ]",
        "9007199254740993ÃÃ is too large to be represented exactly as an integer in NetLogo",
    ),
    (
        "carefully [ set res (read-from-string \"9007199254740993(\") ] [ set res error-message ]",
        "9007199254740993 is too large to be represented exactly as an integer in NetLogo",
    ),
    (
        "carefully [ set res (read-from-string \"9007199254740993\\\\\\\"\") ] [ set res error-message ]",
        "9007199254740993 is too large to be represented exactly as an integer in NetLogo",
    ),
    (
        "carefully [ set res (read-from-string \"1e5\\\"q\\\"\") ] [ set res error-message ]",
        "Extra characters after literal.",
    ),
    (
        "carefully [ set res (read-from-string \"1e52147483648\") ] [ set res error-message ]",
        "Number too large",
    ),
    (
        "carefully [ set res (read-from-string \"1e5Z\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"1e5-\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"1e51.5.2\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"1e5-0\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"[1 2]-13\") ] [ set res error-message ]",
        "Extra characters after literal.",
    ),
    (
        "carefully [ set res (read-from-string \"[1 2][1 2]\") ] [ set res error-message ]",
        "Extra characters after literal.",
    ),
    (
        "carefully [ set res (read-from-string \"[1 2]true\") ] [ set res error-message ]",
        "Extra characters after literal.",
    ),
    (
        "carefully [ set res (read-from-string \"[1 2])\") ] [ set res error-message ]",
        "Extra characters after literal.",
    ),
    (
        "carefully [ set res (read-from-string \"[1 2]\\\\\\\\\") ] [ set res error-message ]",
        "This non-standard character is not allowed.",
    ),
    (
        "carefully [ set res (read-from-string \"[\\\"q\\\"\") ] [ set res error-message ]",
        "No closing bracket for this open bracket.",
    ),
    (
        "carefully [ set res (read-from-string \"[1.0E20\") ] [ set res error-message ]",
        "No closing bracket for this open bracket.",
    ),
    (
        "carefully [ set res (read-from-string \"[Z\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"[ \") ] [ set res error-message ]",
        "No closing bracket for this open bracket.",
    ),
    (
        "carefully [ set res (read-from-string \"[5-\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"[E\") ] [ set res error-message ]",
        "No closing bracket for this open bracket.",
    ),
    (
        "carefully [ set res (read-from-string \"]3.5\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"]1e5\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"]ÃÃ\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"].\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"]0x10\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"]1/2\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"e0\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"e[\") ] [ set res error-message ]",
        "Extra characters after literal.",
    ),
    (
        "carefully [ set res (read-from-string \"enobody\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"e{\") ] [ set res error-message ]",
        "Extra characters after literal.",
    ),
    (
        "carefully [ set res (read-from-string \"e\\\"\") ] [ set res error-message ]",
        "Closing double quote is missing",
    ),
    (
        "carefully [ set res (read-from-string \"Z\\\"q\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"Z2147483648\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"ZZ\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"Z \") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"Z5-\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"ZE\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"a3.5\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"a1e5\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"aÃÃ\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"a.\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"a0x10\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"a1/2\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"ÃÃ0\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"ÃÃ[\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"ÃÃnobody\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"ÃÃ)\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"ÃÃ\\\\\\\\\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"true\\\"q\\\"\") ] [ set res error-message ]",
        "Extra characters after literal.",
    ),
    (
        "carefully [ set res (read-from-string \"true1.0E20\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"truee\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"true/\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"true5-\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"trueE\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"nobody3.5\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"nobody1e5\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"nobodyÃÃ\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"nobody(\") ] [ set res error-message ]",
        "Extra characters after literal.",
    ),
    (
        "carefully [ set res (read-from-string \"nobody\\\\\\\"\") ] [ set res error-message ]",
        "This non-standard character is not allowed.",
    ),
    (
        "carefully [ set res (read-from-string \"nobody--5\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \":1.0E16\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \":]\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"::\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \":{\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \":\\\"\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"/\\\"q\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"/2147483648\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"/Z\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"/ \") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"/5-\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"/E\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \" 9007199254740993\") ] [ set res error-message ]",
        "9007199254740993 is too large to be represented exactly as an integer in NetLogo",
    ),
    (
        "carefully [ set res (read-from-string \" /\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \" +5\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \" 1/2\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"-[1 2]\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"-true\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"-(\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"-\\\\\\\"\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \".\\\"q\\\"\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \".[1 2]\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \".true\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \".(\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \".\\\\\\\"\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \".--5\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"(1.0E16\") ] [ set res error-message ]",
        "Expected a closing parenthesis.",
    ),
    (
        "carefully [ set res (read-from-string \"(]\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"(:\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"({\") ] [ set res error-message ]",
        "Expected breed",
    ),
    (
        "carefully [ set res (read-from-string \"(\\\"\") ] [ set res error-message ]",
        "Closing double quote is missing",
    ),
    (
        "carefully [ set res (read-from-string \")\\\"q\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \")2147483648\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \")Z\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \") \") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \")5-\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \")E\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"{3.5\") ] [ set res error-message ]",
        "Expected breed",
    ),
    (
        "carefully [ set res (read-from-string \"{1e5\") ] [ set res error-message ]",
        "Expected breed",
    ),
    (
        "carefully [ set res (read-from-string \"{ÃÃ\") ] [ set res error-message ]",
        "ÃÃ is not an agentset",
    ),
    (
        "carefully [ set res (read-from-string \"{.\") ] [ set res error-message ]",
        ". is not an agentset",
    ),
    (
        "carefully [ set res (read-from-string \"{0x10\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"{1/2\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"+50\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"+5[\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"+5nobody\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"+5)\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"+5\\\\\\\\\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"5-\\\"q\\\"\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"5-1.0E20\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"5-e\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"5-/\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"5-+5\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"5-1.0E-5\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"1.5.2q\\\"\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"1.5.29007199254740993\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"1.5.2a\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"1.5.2-\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"1.5.21.5.2\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"1.5.2-0\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"0x10-13\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"0x10[1 2]\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"0x10true\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"0x10(\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"0x10\\\\\\\"\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"0x10--5\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"\\\\\\\"1.0E16\") ] [ set res error-message ]",
        "This non-standard character is not allowed.",
    ),
    (
        "carefully [ set res (read-from-string \"\\\\\\\"]\") ] [ set res error-message ]",
        "This non-standard character is not allowed.",
    ),
    (
        "carefully [ set res (read-from-string \"\\\\\\\":\") ] [ set res error-message ]",
        "This non-standard character is not allowed.",
    ),
    (
        "carefully [ set res (read-from-string \"\\\\\\\"{\") ] [ set res error-message ]",
        "This non-standard character is not allowed.",
    ),
    (
        "carefully [ set res (read-from-string \"\\\\\\\"\\\"\") ] [ set res error-message ]",
        "This non-standard character is not allowed.",
    ),
    (
        "carefully [ set res (read-from-string \"\\\\\\\\\\\"q\") ] [ set res error-message ]",
        "This non-standard character is not allowed.",
    ),
    (
        "carefully [ set res (read-from-string \"\\\\\\\\2147483648\") ] [ set res error-message ]",
        "This non-standard character is not allowed.",
    ),
    (
        "carefully [ set res (read-from-string \"\\\\\\\\Z\") ] [ set res error-message ]",
        "This non-standard character is not allowed.",
    ),
    (
        "carefully [ set res (read-from-string \"\\\\\\\\ \") ] [ set res error-message ]",
        "This non-standard character is not allowed.",
    ),
    (
        "carefully [ set res (read-from-string \"\\\\\\\\5-\") ] [ set res error-message ]",
        "This non-standard character is not allowed.",
    ),
    (
        "carefully [ set res (read-from-string \"\\\\\\\\E\") ] [ set res error-message ]",
        "This non-standard character is not allowed.",
    ),
    (
        "carefully [ set res (read-from-string \"\\\"3.5\") ] [ set res error-message ]",
        "Closing double quote is missing",
    ),
    (
        "carefully [ set res (read-from-string \"\\\"1e5\") ] [ set res error-message ]",
        "Closing double quote is missing",
    ),
    (
        "carefully [ set res (read-from-string \"\\\"ÃÃ\") ] [ set res error-message ]",
        "Closing double quote is missing",
    ),
    (
        "carefully [ set res (read-from-string \"\\\".\") ] [ set res error-message ]",
        "Closing double quote is missing",
    ),
    (
        "carefully [ set res (read-from-string \"\\\"0x10\") ] [ set res error-message ]",
        "Closing double quote is missing",
    ),
    (
        "carefully [ set res (read-from-string \"\\\"1/2\") ] [ set res error-message ]",
        "Closing double quote is missing",
    ),
    (
        "carefully [ set res (read-from-string \"1.0E-51.0E16\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"1.0E-5Z\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"1.0E-5-\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"1.0E-51.5.2\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"1.0E-5-0\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"E-13\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"E[1 2]\") ] [ set res error-message ]",
        "Extra characters after literal.",
    ),
    (
        "carefully [ set res (read-from-string \"Etrue\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"E)\") ] [ set res error-message ]",
        "Extra characters after literal.",
    ),
    (
        "carefully [ set res (read-from-string \"E\\\\\\\\\") ] [ set res error-message ]",
        "This non-standard character is not allowed.",
    ),
    (
        "carefully [ set res (read-from-string \"-0\\\"q\\\"\") ] [ set res error-message ]",
        "Extra characters after literal.",
    ),
    (
        "carefully [ set res (read-from-string \"-0]\") ] [ set res error-message ]",
        "Extra characters after literal.",
    ),
    (
        "carefully [ set res (read-from-string \"-0:\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"-05-\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"-0-0\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"1/2-13\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"1/2[1 2]\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"1/2true\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"1/2(\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"1/2\\\\\\\"\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"1/2--5\") ] [ set res error-message ]",
        "Illegal number format",
    ),
    (
        "carefully [ set res (read-from-string \"--51.0E16\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"--5]\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"--5:\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"--5{\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
    (
        "carefully [ set res (read-from-string \"--5\\\"\") ] [ set res error-message ]",
        "Expected a literal value.",
    ),
];

#[test]
fn read_from_string_finds_the_errors_netlogo_does() {
    let mut m = blank(CODE);
    m.run("setup").unwrap();
    let mut wrong = Vec::new();
    for (code, expected) in READ {
        m.run(code).unwrap();
        let got = m.report("res").unwrap();
        if got != Value::string(expected) {
            wrong.push(format!(
                "{code}\n    NetLogo: {expected}\n    here:    {got:?}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn read_from_string_reads_the_constants_of_the_language() {
    let mut m = blank(CODE);
    assert_eq!(
        m.report("read-from-string \"pi\"").unwrap(),
        Value::Number(std::f64::consts::PI)
    );
    assert_eq!(
        m.report("read-from-string \"E\"").unwrap(),
        Value::Number(std::f64::consts::E)
    );
    assert_eq!(
        m.report("read-from-string \"Red\"").unwrap(),
        Value::Number(15.0)
    );
    assert_eq!(
        m.report("item 1 read-from-string \"[1 white]\"").unwrap(),
        Value::Number(9.9)
    );
}
