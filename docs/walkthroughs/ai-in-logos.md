# AI in Logos

*A built-in walkthrough: Help › Walkthroughs › AI in Logos. 20 to 30 minutes. For researchers and instructors. No account, provider or key needed.*

Logos can use language models in three places: an **assistant** that reads a model and proposes
changes, **models whose agents ask a language model** what to do (the LLM bridge), and **outside
AI apps** that work on a model through Logos over MCP. This walkthrough shows each one, what stays
under the user's control, and what a provider adds. It needs no provider and sends nothing
anywhere: where a provider would answer, the card says what the learner would see, and the steps
marked *Read* have nothing to click.

## What you will be able to do afterwards

- Turn AI features on and off, and say what a provider and a key are.
- Say how the assistant answers questions and drafts changes, and how you approve or reject them.
- Say what the LLM bridge adds to a model, and why recording its calls makes a result
  repeatable.
- Say how an outside AI app connects over MCP, and see and revoke which apps may work on which
  project.

## Before you start

- Logos with NetLogo 7 installed (for the Models Library). The walkthrough opens
  *Sample Models/Biology/Wolf Sheep Predation* and changes nothing in it.
- A provider is optional. With one (Ollama runs a model on your own computer, free and without a
  key), steps 4 and 7 answer for real.

## The steps

Four chapters: Turn it on (1 and 2), The assistant (3 to 7), Agents that ask a language model
(8 to 10), and Outside AI apps (11 to 14). Steps 1, 3, 8, and 14 have checks the card ticks.

1. **AI is a switch.** Settings › AI features: AI features and Models that call language models
   on. Nothing is sent until a provider is added.
2. **Providers and keys.** What a provider, a key and a model name are; Anthropic and OpenAI run
   models on their servers (account, key, billing, data leaves the computer), Ollama on yours.
   What you type to the assistant goes to the provider.
3. **Open the assistant.** The activity bar's Assistant (the Modern interface's Ask). It reads the
   open model, and other files only through Data.
4. **Ask about the model.** `What does the go procedure do?` With no provider, Logos says *Set a
   model name for Anthropic in Settings or the Assistant panel*, and nothing is sent.

   ![The assistant with no provider set](../media/walkthroughs/ai-04-no-provider.png)

5. **Check what it tells you.** In the Code tab, the learner confirms one claim (wolves lose
   energy every tick) and finds the condition a confident answer could skip (sheep lose energy
   only in the grass version).
6. **Choose how much it may do.** Ask before edits, Edit freely, Read only, Run freely; an
   instructor can turn the assistant off for an assignment.
7. **Approve or reject a change.** *Read* without a provider. With one, a request such as `Write a
   reporter for the ratio of wolves to sheep.` comes back as a card with the change, Approve,
   Reject, and Always allow for this session; an approved change is one undo step.

   ![A drafted change waiting for approval (the reply is from a stand-in server, not a language model)](../media/walkthroughs/ai-06-change.png)

8. **The LLM panel.** View › Layout: GABM.
9. **What the bridge adds.** Add LLM bridge… lists the files and the code change; the learner
   reads it and presses Cancel. The bridge gives a model `llm-ask`, `llm-choose`, and agent turns,
   in plain NetLogo through the `py` extension.

   ![The Add the Logos LLM bridge dialog](../media/walkthroughs/ai-08-bridge.png)

10. **Record and replay.** *Read.* An experiment's Language model calls section on a model with
    the bridge: Recording, token and cost budgets, a cache; Replay with no network, key or cost;
    `logos replies export` to publish the replies with the model.
11. **Connect an outside app over MCP.** *Read* without an MCP app. `logos mcp --app` in the
    model's folder; Logos asks once per folder.
12. **What an outside app may change.** *Read*: every change is a card to approve or reject.

    ![An outside app asking to work on a folder](../media/walkthroughs/ai-10-connect.png)

    ![A change asked for by an outside app](../media/walkthroughs/ai-10-approve.png)

13. **Programs allowed to use Logos.** Settings › Programs and agents, with Forget.

    ![Programs allowed to use Logos](../media/walkthroughs/ai-11-programs.png)

14. **Turning it off.** Both switches off: the Assistant button disappears, outside apps are
    refused, nothing is sent.

The finish asks four questions: what happens to a drafted change before Approve, what to do before
approving an outside app's change, why record a model's calls, and how to stop an allowed app.

## How the pictures were made

The pictures come from the real app. The assistant's reply in the drafted-change picture comes
from a stand-in server on the same computer that plays a provider's role with a scripted reply; it
is not a language model, and no provider was called. The outside app in the MCP pictures is a
small script speaking MCP to `logos mcp --app`.

## Known problems

- With no provider, the assistant's message names Anthropic, the first provider in the list, even
  though none is set up.
- Steps 7, 11, and 12 show the cards a provider or an MCP app would bring as pictures on the card,
  cropped from the pictures on this page; step 10 (record and replay) has none, since it needs a
  model with the bridge and a provider.
