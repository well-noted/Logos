# The native engine's side of the `sr` extension: it runs the R code the
# engine sends and answers with what the code reports. The engine starts it as
# `Rscript -e <this script> <token>`, in the model's folder (`prims/external.rs` has the
# protocol).
#
# Each request is a line of R code on standard input that makes a list: its kind ("run",
# "eval", "set", "named" or "frame") and what that needs, the values already as R makes them
# from the JSON NetLogo's extension sends (`prims/sr.rs`). Each answer is a line on standard
# error: the token, the number of ends of output that come with it (1 when the code's standard
# output isn't sunk, a line that ends with the token there), and JSON: {"done":true},
# {"value":...} or {"error":<the message>}; the first, {"ready":true}, says the script runs.
#
# The code runs in R's global environment, and a warning ends it with a line of output, as in
# NetLogo's extension. Values go to the engine as JSON written as the rjson package writes it,
# which NetLogo's extension uses (its documentation and observed answers, and research into
# both; no code taken): NA, NaN and the infinities as text, a factor as its labels, a
# matrix or array as its values in order, and a vector or list with names as an object; but a
# double exactly, which the engine rounds to rjson's 15 significant digits. This script's own
# names stay out of the global environment.

local({
  token <- commandArgs(trailingOnly = TRUE)[[1]]
  requests <- file("stdin", open = "r")

  # The type numbers of R's internals, which rjson names when it can't write a value.
  types <- c(symbol = 1, pairlist = 2, closure = 3, environment = 4, promise = 5,
             language = 6, special = 7, builtin = 8, char = 9, logical = 10, integer = 13,
             double = 14, complex = 15, character = 16, "..." = 17, any = 18,
             expression = 20, bytecode = 21, externalptr = 22, weakref = 23, raw = 24,
             S4 = 25, object = 25)

  # Each string as a JSON string: quotes, backslashes and line breaks escaped, and every other
  # character outside printable ASCII as a Unicode escape.
  strings <- function(s) {
    vapply(enc2utf8(s), function(one) {
      if (!grepl("[^ !#-\\[\\]-~]", one, perl = TRUE)) {
        return(paste0("\"", one, "\""))
      }
      codes <- utf8ToInt(one)
      pieces <- intToUtf8(codes, multiple = TRUE)
      plain <- codes >= 32 & codes < 127
      wide <- codes > 65535
      pieces[!plain] <- sprintf("\\u%04x", codes[!plain])
      pieces[wide] <- sprintf("\\u%04x\\u%04x", 55296 + (codes[wide] - 65536) %/% 1024,
                              56320 + (codes[wide] - 65536) %% 1024)
      pieces[codes == 34] <- "\\\""
      pieces[codes == 92] <- "\\\\"
      pieces[codes == 10] <- "\\n"
      pieces[codes == 13] <- "\\r"
      pieces[codes == 9] <- "\\t"
      paste0("\"", paste(pieces, collapse = ""), "\"")
    }, "", USE.NAMES = FALSE)
  }

  # Doubles exactly, as # and their 16 hexadecimal digits: rjson writes 15 significant
  # digits, rounded as C's printf rounds them, which R's own sprintf doesn't do exactly on
  # every system, so the engine rounds them (`prims/sr.rs`).
  numbers <- function(x) {
    if (length(x) == 0) {
      return(character(0))
    }
    hex <- paste(writeBin(as.double(x), raw(), endian = "big"), collapse = "")
    starts <- seq(1, by = 16, length.out = length(x))
    out <- paste0("#", substring(hex, starts, starts + 15))
    out[is.na(x)] <- "\"NA\""
    out[is.nan(x)] <- "\"NaN\""
    out[!is.na(x) & x == Inf] <- "\"Inf\""
    out[!is.na(x) & x == -Inf] <- "\"-Inf\""
    out
  }

  # A value as JSON, as rjson writes it.
  json <- function(x) {
    if (is.null(x)) {
      return("null")
    }
    type <- typeof(x)
    if (!type %in% c("logical", "integer", "double", "character", "complex", "list")) {
      stop(sprintf("unable to convert R type %d to JSON\n", types[[type]]))
    }
    if (is.factor(x)) {
      keys <- names(x)
      x <- as.character(x)
      names(x) <- keys
      type <- "character"
    }
    # The value itself, whatever its class makes of it (a date and time's list, say).
    x <- unclass(x)
    items <- switch(type,
      logical = ifelse(is.na(x), "\"NA\"", ifelse(x, "true", "false")),
      integer = ifelse(is.na(x), "\"NA\"", sprintf("%d", x)),
      double = numbers(x),
      character = ifelse(is.na(x), "\"NA\"", strings(ifelse(is.na(x), "", x))),
      complex = {
        # rjson writes the first of the numbers, with their parts named.
        first <- if (length(x) > 0) {
          paste0("{\"real\":", numbers(Re(x[[1]])), ",\"imaginary\":",
                 numbers(Im(x[[1]])), "}")
        } else {
          character(0)
        }
        if (!is.null(names(x))) {
          return(paste0("{", first, "}"))
        }
        if (length(x) == 1) {
          return(first)
        }
        return(paste0("[", paste(first, collapse = ","), "]"))
      },
      list = vapply(x, json, "", USE.NAMES = FALSE)
    )
    keys <- names(x)
    if (!is.null(keys)) {
      if (length(keys) == 0) {
        return("{}")
      }
      keys[is.na(keys)] <- "NA"
      return(paste0("{", paste0(strings(keys), ":", items, collapse = ","), "}"))
    }
    if (type != "list" && length(x) == 1) {
      return(items)
    }
    paste0("[", paste(items, collapse = ","), "]")
  }

  # Runs code as NetLogo's extension does: a warning ends it, with a line of output that
  # gives the warning, and the code's value is then nothing.
  warned <- function(expr) {
    tryCatch(expr, warning = function(w) {
      writeLines(paste("Warning from R environment: ", conditionMessage(w)))
      NULL
    })
  }

  run <- function(code) {
    eval(parse(text = code), envir = .GlobalEnv)
  }

  handle <- function(request) {
    switch(request$kind,
      run = {
        warned(run(request$code))
        "{\"done\":true}"
      },
      eval = paste0("{\"value\":", json(warned(run(request$code))), "}"),
      set = {
        warned(assign(request$name, request$value, envir = .GlobalEnv))
        "{\"done\":true}"
      },
      named = {
        warned({
          values <- request$values
          names(values) <- unlist(request$names)
          assign(request$name, values, envir = .GlobalEnv)
        })
        "{\"done\":true}"
      },
      frame = {
        warned({
          columns <- lapply(request$columns, unlist)
          frame <- do.call(data.frame, columns)
          colnames(frame) <- unlist(request$names)
          assign(request$name, frame, envir = .GlobalEnv)
        })
        "{\"done\":true}"
      }
    )
  }

  answer <- function(text) {
    # The request runs here, when its answer is first needed.
    force(text)
    out <- sink.number() == 0
    flush(stdout())
    if (out) {
      cat(token, "\n", sep = "", file = stdout())
      flush(stdout())
    }
    cat(token, if (out) "1" else "0", text, "\n", sep = "", file = stderr())
    flush(stderr())
  }

  failed <- function(condition) {
    paste0("{\"error\":", strings(conditionMessage(condition)), "}")
  }

  # NetLogo's extension attaches rjson, so a model's code may call it; so does this script when
  # R has it.
  suppressWarnings(suppressPackageStartupMessages(
    require("rjson", quietly = TRUE, character.only = TRUE)
  ))

  answer("{\"ready\":true}")
  repeat {
    line <- readLines(requests, n = 1)
    if (length(line) == 0) {
      break
    }
    request <- eval(parse(text = line), envir = baseenv())
    answer(tryCatch(handle(request), error = failed, warning = failed))
  }
}, envir = new.env(parent = baseenv()))
