use super::*;
use crate::assistant::ToolUse;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::io;

fn ignore(_: &str) {}

/// A body that gives its pieces one read at a time, then ends, fails, or waits forever.
struct Pieces {
    parts: VecDeque<Vec<u8>>,
    then: Then,
}

#[derive(Clone, Copy)]
enum Then {
    End,
    Fail,
    Hang,
}

impl Read for Pieces {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if let Some(p) = self.parts.pop_front() {
            buf[..p.len()].copy_from_slice(&p);
            return Ok(p.len());
        }
        match self.then {
            Then::End => Ok(0),
            Then::Fail => Err(io::Error::new(
                io::ErrorKind::ConnectionReset,
                "connection reset",
            )),
            Then::Hang => loop {
                std::thread::sleep(Duration::from_secs(3600));
            },
        }
    }
}

/// `text` cut into pieces of `size` bytes, through UTF-8 characters and lines alike.
fn pieces(text: &str, size: usize, then: Then) -> Pieces {
    Pieces {
        parts: text.as_bytes().chunks(size).map(<[u8]>::to_vec).collect(),
        then,
    }
}

fn run(
    body: Pieces,
    framing: Framing,
    decoder: &mut dyn Decoder,
) -> (Result<ProviderReply, String>, String) {
    let shown = RefCell::new(String::new());
    let show = |t: &str| shown.borrow_mut().push_str(t);
    let cancel = AtomicBool::new(false);
    let sink = Sink {
        cancel: &cancel,
        text: &show,
    };
    let r = read_reply(
        "Test",
        body,
        framing,
        decoder,
        &sink,
        Duration::from_secs(5),
    );
    (r, shown.into_inner())
}

fn sse(events: &[Value]) -> String {
    events
        .iter()
        .map(|e| {
            format!(
                "event: {}\ndata: {}\n\n",
                e["type"].as_str().unwrap_or("message"),
                e
            )
        })
        .collect()
}

fn anthropic_events(stop: &str) -> Vec<Value> {
    vec![
        json!({"type": "message_start", "message": {"id": "msg_1", "content": []}}),
        json!({"type": "content_block_start", "index": 0, "content_block": {"type": "text", "text": ""}}),
        json!({"type": "ping"}),
        json!({"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": "I'll add a "}}),
        json!({"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": "slider — ✓"}}),
        json!({"type": "content_block_stop", "index": 0}),
        json!({"type": "content_block_start", "index": 1, "content_block": {"type": "tool_use", "id": "toolu_1", "name": "model_add_widget", "input": {}}}),
        json!({"type": "content_block_delta", "index": 1, "delta": {"type": "input_json_delta", "partial_json": ""}}),
        json!({"type": "content_block_delta", "index": 1, "delta": {"type": "input_json_delta", "partial_json": "{\"kind\": \"sli"}}),
        json!({"type": "content_block_delta", "index": 1, "delta": {"type": "input_json_delta", "partial_json": "der\", \"name\": \"speed\"}"}}),
        json!({"type": "content_block_stop", "index": 1}),
        json!({"type": "message_delta", "delta": {"stop_reason": stop}, "usage": {"output_tokens": 40}}),
        json!({"type": "message_stop"}),
    ]
}

/// Text and a tool call split across events, and events split across reads at every size
/// (through the two-byte and three-byte characters too), give the same reply as the
/// non-streamed parser, and the chat sees the text as it came.
#[test]
fn anthropic_stream_in_any_pieces_is_the_whole_reply() {
    let body = sse(&anthropic_events("tool_use"));
    let whole = parse_anthropic_reply(&json!({
        "content": [
            {"type": "text", "text": "I'll add a slider — ✓"},
            {"type": "tool_use", "id": "toolu_1", "name": "model_add_widget", "input": {"kind": "slider", "name": "speed"}},
        ],
        "stop_reason": "tool_use",
    }))
    .unwrap();
    for size in [1, 2, 3, 7, 64, body.len()] {
        let mut d = AnthropicStream::default();
        let (r, shown) = run(pieces(&body, size, Then::End), Framing::Sse, &mut d);
        let r = r.unwrap();
        assert_eq!(r, whole, "pieces of {size}");
        assert_eq!(shown, "I'll add a slider — ✓");
    }
    assert_eq!(
        whole.tool_calls,
        vec![ToolUse {
            id: "toolu_1".into(),
            name: "model_add_widget".into(),
            input: json!({"kind": "slider", "name": "speed"}),
        }]
    );
}

/// Lines ending in `\r\n` and two text blocks (joined with a new line, as the non-streamed
/// parser joins them).
#[test]
fn anthropic_two_text_blocks_and_crlf() {
    let body = sse(&[
        json!({"type": "content_block_start", "index": 0, "content_block": {"type": "text", "text": ""}}),
        json!({"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": "One."}}),
        json!({"type": "content_block_start", "index": 1, "content_block": {"type": "thinking", "thinking": ""}}),
        json!({"type": "content_block_delta", "index": 1, "delta": {"type": "thinking_delta", "thinking": "hm"}}),
        json!({"type": "content_block_start", "index": 2, "content_block": {"type": "text", "text": ""}}),
        json!({"type": "content_block_delta", "index": 2, "delta": {"type": "text_delta", "text": "Two."}}),
        json!({"type": "message_delta", "delta": {"stop_reason": "end_turn"}}),
        json!({"type": "message_stop"}),
    ])
    .replace('\n', "\r\n");
    let mut d = AnthropicStream::default();
    let (r, shown) = run(pieces(&body, 5, Then::End), Framing::Sse, &mut d);
    let r = r.unwrap();
    assert_eq!(r.text, "One.\nTwo.");
    assert_eq!(shown, "One.\nTwo.");
    assert_eq!(r.stop, Stop::Done);
    assert!(r.tool_calls.is_empty());
}

/// A reply cut off at the length limit says so, with its incomplete tool call as far as it
/// came (the turn then runs none of its calls).
#[test]
fn anthropic_cut_off_reply() {
    let mut events = anthropic_events("max_tokens");
    events.remove(9);
    let mut d = AnthropicStream::default();
    let (r, _) = run(pieces(&sse(&events), 11, Then::End), Framing::Sse, &mut d);
    let r = r.unwrap();
    assert_eq!(r.stop, Stop::Length);
    assert_eq!(r.text, "I'll add a slider — ✓");
    assert_eq!(r.tool_calls.len(), 1);
    assert_eq!(r.tool_calls[0].input, json!({}));
}

/// An error event before any text is an error with the provider's message; after some
/// text, the text is kept and the reply says why it ended.
#[test]
fn anthropic_error_event() {
    let error =
        json!({"type": "error", "error": {"type": "overloaded_error", "message": "Overloaded"}});
    let mut d = AnthropicStream::default();
    let (r, _) = run(
        pieces(&sse(std::slice::from_ref(&error)), 9, Then::End),
        Framing::Sse,
        &mut d,
    );
    assert_eq!(
        r.unwrap_err(),
        "Test ended the reply with an error: Overloaded"
    );

    let mut events = anthropic_events("end_turn")[..5].to_vec();
    events.push(error);
    let mut d = AnthropicStream::default();
    let (r, shown) = run(pieces(&sse(&events), 9, Then::End), Framing::Sse, &mut d);
    let r = r.unwrap();
    assert_eq!(r.text, "I'll add a slider — ✓");
    assert_eq!(shown, r.text);
    assert_eq!(
        r.stop,
        Stop::Failed("Test ended the reply with an error: Overloaded".into())
    );
}

/// A connection that drops, or closes, before `message_stop` keeps what came and runs no
/// half-sent tool call; one that drops before anything came is an error.
#[test]
fn dropped_connections() {
    let events = anthropic_events("tool_use");
    let partial = sse(&events[..9]);
    for then in [Then::Fail, Then::End] {
        let mut d = AnthropicStream::default();
        let (r, _) = run(pieces(&partial, 13, then), Framing::Sse, &mut d);
        let r = r.unwrap();
        assert_eq!(r.text, "I'll add a slider — ✓");
        assert!(matches!(r.stop, Stop::Failed(_)), "{:?}", r.stop);
    }
    let mut d = AnthropicStream::default();
    let (r, _) = run(pieces("", 1, Then::Fail), Framing::Sse, &mut d);
    assert_eq!(
        r.unwrap_err(),
        "the connection to Test failed: connection reset"
    );
    let mut d = OllamaStream::default();
    let (r, _) = run(pieces("", 1, Then::End), Framing::Lines, &mut d);
    assert_eq!(
        r.unwrap_err(),
        "Test closed the connection before the reply was complete"
    );
}

/// No bytes for the idle limit gives up; Stop ends the reply at once and keeps its text.
#[test]
fn idle_limit_and_stop() {
    let events = anthropic_events("end_turn");
    let mut d = AnthropicStream::default();
    let cancel = AtomicBool::new(false);
    let sink = Sink {
        cancel: &cancel,
        text: &ignore,
    };
    let started = Instant::now();
    let r = read_reply(
        "Test",
        pieces(&sse(&events[..5]), 4096, Then::Hang),
        Framing::Sse,
        &mut d,
        &sink,
        // Long enough for the reading thread to start on a busy machine.
        Duration::from_secs(2),
    )
    .unwrap();
    assert!(started.elapsed() < Duration::from_secs(30));
    assert_eq!(r.text, "I'll add a slider — ✓");
    assert_eq!(
        r.stop,
        Stop::Failed("Test sent nothing for 2 seconds, so the reply was given up".into())
    );

    // Stop pressed when the first text shows.
    let mut d = AnthropicStream::default();
    let stop = |t: &str| {
        if !t.is_empty() {
            cancel.store(true, Ordering::SeqCst);
        }
    };
    let sink = Sink {
        cancel: &cancel,
        text: &stop,
    };
    let r = read_reply(
        "Test",
        pieces(&sse(&events[..4]), 4096, Then::Hang),
        Framing::Sse,
        &mut d,
        &sink,
        IDLE_LIMIT,
    )
    .unwrap();
    assert_eq!(r.text, "I'll add a ");
    assert_eq!(r.stop, Stop::Stopped);
}

fn openai_chunk(delta: Value, finish: Option<&str>) -> Value {
    json!({"id": "c1", "object": "chat.completion.chunk", "choices": [{"index": 0, "delta": delta, "finish_reason": finish}]})
}

fn openai_body(finish: &str) -> String {
    let mut s = sse(&[
        openai_chunk(json!({"role": "assistant", "content": ""}), None),
        openai_chunk(json!({"content": "Reading "}), None),
        openai_chunk(json!({"content": "both."}), None),
        openai_chunk(
            json!({"tool_calls": [{"index": 0, "id": "call_a", "type": "function", "function": {"name": "model_read", "arguments": ""}}]}),
            None,
        ),
        openai_chunk(
            json!({"tool_calls": [{"index": 0, "function": {"arguments": "{\"pa"}}]}),
            None,
        ),
        openai_chunk(
            json!({"tool_calls": [{"index": 1, "id": "call_b", "type": "function", "function": {"name": "data_list", "arguments": "{}"}}]}),
            None,
        ),
        openai_chunk(
            json!({"tool_calls": [{"index": 0, "function": {"arguments": "th\": \"a.nlogox\"}"}}]}),
            None,
        ),
        openai_chunk(json!({}), Some(finish)),
    ]);
    s.push_str("data: [DONE]\n\n");
    s
}

/// Two tool calls whose arguments arrive in pieces and interleaved, in any size of reads.
#[test]
fn openai_stream_in_any_pieces_is_the_whole_reply() {
    let body = openai_body("tool_calls");
    let whole = parse_openai_reply(&json!({
        "choices": [{
            "message": {
                "content": "Reading both.",
                "tool_calls": [
                    {"id": "call_a", "type": "function", "function": {"name": "model_read", "arguments": "{\"path\": \"a.nlogox\"}"}},
                    {"id": "call_b", "type": "function", "function": {"name": "data_list", "arguments": "{}"}},
                ],
            },
            "finish_reason": "tool_calls",
        }],
    }))
    .unwrap();
    for size in [1, 5, 100, body.len()] {
        let mut d = OpenAiStream::default();
        let (r, shown) = run(pieces(&body, size, Then::End), Framing::Sse, &mut d);
        assert_eq!(r.unwrap(), whole, "pieces of {size}");
        assert_eq!(shown, "Reading both.");
    }
    assert_eq!(whole.tool_calls[0].input, json!({"path": "a.nlogox"}));
}

#[test]
fn openai_cut_off_error_and_drop() {
    let mut d = OpenAiStream::default();
    let (r, _) = run(
        pieces(&openai_body("length"), 17, Then::End),
        Framing::Sse,
        &mut d,
    );
    assert_eq!(r.unwrap().stop, Stop::Length);

    // An error in the stream, as OpenAI-style servers send it.
    let mut d = OpenAiStream::default();
    let body =
        "data: {\"error\": {\"message\": \"Rate limit reached\", \"type\": \"requests\"}}\n\n";
    let (r, _) = run(pieces(body, 8, Then::End), Framing::Sse, &mut d);
    assert_eq!(
        r.unwrap_err(),
        "Test ended the reply with an error: Rate limit reached"
    );

    // The connection drops after the finish reason but before [DONE]: the reply is whole.
    let body = openai_body("stop");
    let cut = body.find("data: [DONE]").unwrap();
    let mut d = OpenAiStream::default();
    let (r, _) = run(pieces(&body[..cut], 9, Then::Fail), Framing::Sse, &mut d);
    assert_eq!(r.unwrap().stop, Stop::Done);

    // It drops in the middle of a tool call: the text is kept, the call isn't run.
    let cut = body.find("\"index\":1").unwrap();
    let mut d = OpenAiStream::default();
    let (r, _) = run(pieces(&body[..cut], 9, Then::Fail), Framing::Sse, &mut d);
    let r = r.unwrap();
    assert_eq!(r.text, "Reading both.");
    assert!(matches!(r.stop, Stop::Failed(_)));
}

fn ollama_body(done_reason: &str) -> String {
    [
        json!({"model": "qwen3", "message": {"role": "assistant", "content": "Here "}, "done": false}),
        json!({"model": "qwen3", "message": {"role": "assistant", "content": "it is: ünïcode"}, "done": false}),
        json!({"model": "qwen3", "message": {"role": "assistant", "content": "", "tool_calls": [{"function": {"name": "model_read", "arguments": {"path": "a.nlogox"}}}]}, "done": false}),
        json!({"model": "qwen3", "message": {"role": "assistant", "content": ""}, "done": true, "done_reason": done_reason, "eval_count": 9}),
    ]
    .iter()
    .map(|v| format!("{v}\n"))
    .collect()
}

#[test]
fn ollama_stream_in_any_pieces_is_the_whole_reply() {
    let body = ollama_body("stop");
    let whole = parse_ollama_reply(&json!({
        "message": {
            "content": "Here it is: ünïcode",
            "tool_calls": [{"function": {"name": "model_read", "arguments": {"path": "a.nlogox"}}}],
        },
        "done_reason": "stop",
    }))
    .unwrap();
    for size in [1, 2, 33, body.len()] {
        let mut d = OllamaStream::default();
        let (r, shown) = run(pieces(&body, size, Then::End), Framing::Lines, &mut d);
        assert_eq!(r.unwrap(), whole, "pieces of {size}");
        assert_eq!(shown, "Here it is: ünïcode");
    }
    assert_eq!(whole.tool_calls[0].id, "ollama_call_1");
}

#[test]
fn ollama_cut_off_error_and_drop() {
    let mut d = OllamaStream::default();
    let (r, _) = run(
        pieces(&ollama_body("length"), 10, Then::End),
        Framing::Lines,
        &mut d,
    );
    assert_eq!(r.unwrap().stop, Stop::Length);

    let mut d = OllamaStream::default();
    let body = "{\"error\": \"model 'qwen9' not found\"}\n";
    let (r, _) = run(pieces(body, 4, Then::End), Framing::Lines, &mut d);
    assert_eq!(
        r.unwrap_err(),
        "Test ended the reply with an error: model 'qwen9' not found"
    );

    let body = ollama_body("stop");
    // Cut in the middle of the third line, the one with the tool call.
    let third = body.match_indices('\n').nth(1).unwrap().0 + 1;
    let cut = third + 20;
    let mut d = OllamaStream::default();
    let (r, _) = run(pieces(&body[..cut], 6, Then::Fail), Framing::Lines, &mut d);
    let r = r.unwrap();
    assert!(r.text.starts_with("Here"));
    assert!(matches!(r.stop, Stop::Failed(_)));
}

/// A server asked to stream that answers with one JSON reply is read whole.
#[test]
fn a_whole_json_reply() {
    let body =
        json!({"choices": [{"message": {"content": "Hi"}, "finish_reason": "stop"}]}).to_string();
    let mut d = WholeReply::new(parse_openai_reply);
    let (r, shown) = run(pieces(&body, 3, Then::End), Framing::Whole, &mut d);
    assert_eq!(r.unwrap().text, "Hi");
    assert_eq!(shown, "Hi");
}
