import { test } from "node:test";
import assert from "node:assert/strict";
import { approvedServers, serverInPrompt, withServer } from "../src/assistant/llmhosts";

test("the server is read from the consent question", () => {
  assert.equal(serverInPrompt("This model wants to send text to Api.Example.com:443 (OpenAI).\n\nWhat goes: x"), "api.example.com:443");
  assert.equal(serverInPrompt("Is it ok?"), null);
});

test("approved servers are kept once and bad entries dropped", () => {
  assert.deepEqual(approvedServers(["a:443", 3, "", " "]), ["a:443"]);
  assert.deepEqual(approvedServers(undefined), []);
  assert.deepEqual(withServer(["a:443"], "a:443"), ["a:443"]);
  assert.deepEqual(withServer(["a:443"], "b:80"), ["a:443", "b:80"]);
});
