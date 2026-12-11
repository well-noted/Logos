# Raft

*Version 1.0.0. License: GPL-3.0-or-later. Repository: <https://github.com/well-noted/distributed-systems-abm>.*

This model lives in the distributed-systems-abm repository, in the folder `raft/` and on its `raft` branch (https://github.com/well-noted/distributed-systems-abm/tree/raft).

**Run it in your browser:** <https://well-noted.github.io/distributed-systems-abm/#raft>. The page runs the Raft model in your browser, with nothing installed, and offline from the downloaded file (`distributed-systems-abm-v1.0.0.html` in the [release](https://github.com/well-noted/distributed-systems-abm/releases/tag/v1.0.0)). It cannot read files or reach the network; **Download model** saves the NetLogo file.

## How to open

1. Install [NetLogo 7.0.4](https://www.netlogo.org/downloads/archive/7.0.4/) (full GUI; this model is
   built for that version).
2. Download the release zip `distributed-systems-abm-v1.0.0.zip` (or clone this repository) and unzip it.
3. Open `raft/raft.nlogox` from the unzipped folder in NetLogo with File > Open. Keep the folders `data/`
   and `info/` beside it: the model reads its data files from `data/` and the Info tab shows pictures
   from `info/`.

## How to cite

Tuoti, T. (2026). *Raft* (version 1.0.0) [NetLogo model]. GitHub: <https://github.com/well-noted/distributed-systems-abm> (folder `raft/`).

License: GPL-3.0-or-later (see `LICENSE`); data files
keep their own terms, stated in each `.dictionary.toml` beside them.

---

## What is it?

This is the **last model in a series of three** on distributed systems, in this order: **CAP first**, **Paxos second**, **Raft last** (this model). The Paxos model chooses one value; this one keeps a whole list.

The friends from the Paxos model now plan more than one dinner. Their group chat keeps a numbered list of plans: "1. tacos on Friday, 2. a hike on Saturday, 3. pho on Sunday...". Every friend's phone keeps its own copy of the list. Phones die, messages go missing, and sometimes the chat splits into two rooms. Still, everyone must end up with the same plans in the same order.

**Raft** is a way to run that chat. Diego Ongaro and John Ousterhout introduced it in 2014, in the paper "In Search of an Understandable Consensus Algorithm" (Ongaro and Ousterhout 2014, called "the paper" from here on). They wrote it because they found Paxos hard to understand and to build on, and they designed Raft to be easier to learn.

**The name.** The paper does not explain the name. It introduces Raft as "a consensus algorithm called Raft", the result of an experiment to design something with better properties than Paxos, and says nothing about where the word comes from. Ongaro explained it in a post to the raft-dev mailing list (Ongaro 2015): it is not quite an acronym, but the authors were thinking of the words reliable, replicated, redundant and fault-tolerant, of logs and what can be built from them, and of the island of Paxos and how to escape it. The draft of the paper used a randomly generated placeholder name until the authors settled on Raft in September 2012, after a vote at a group meeting.

Raft's trick is to let one friend organize at a time:

- the **servers** are the phones, `S1` to `S5` on the ring;

- the **leader** is the friend organizing for now (gold, with a crown). Only the leader adds plans; the others copy what it sends;

- a **term** is one organizer's turn, numbered 1, 2, 3... A new term begins whenever someone decides the organizer has gone quiet and calls a vote;

- the **log** is the list of plans. The table on the right shows every phone's copy, one row per phone;

- **committed** means safe to write in the calendar: that plan can never be taken back.

The moving dots are messages. You can lose them, delay them, crash phones, cut the network, and break two of Raft's rules on purpose to see why they are there.

![An election and the first plans (seed 1). The first ring to run out turns its phone orange; it asks for votes, wins, and turns gold. Then plans go out as orange dots, and boxes fill in once a plan is on a majority of phones.](info/election.gif)


## Why a list, not one decision

The Paxos model in this series chooses one value. Real systems need a whole sequence of them. A database copied onto five machines stays the same on all five only if every copy carries out the same commands in the same order. That is a **replicated state machine**: the same list, carried out in order, gives the same result everywhere (the paper, section 2).

Here, each phone's "state machine" is its calendar. A phone writes a plan into its calendar only once it knows the plan is committed, and always in list order. The line under the table, `the agreed list`, shows the plans settled so far.


## Terms and elections

Every phone is in one of three roles:

- **follower** (blue-gray): it answers messages and copies the leader;

- **candidate** (orange): it is asking for votes;

- **leader** (gold, with a crown).

Each follower runs an **election timer**, drawn as the ring around it. Every message from the leader starts the ring again. If the ring runs out, the follower decides the leader has gone quiet:

1. it adds one to its term, turns orange and votes for itself;

2. it sends **request vote** (blue) to everyone else;

3. each phone gives at most one vote per term, first come, first served, and answers **vote yes** (green) or **vote no** (red);

4. with votes from a majority (3 of 5), the candidate becomes the leader and at once sends a **heartbeat** (small light-gray dot) to everyone.

The size of a majority, as the model computes it (`majority`):

![latex: q = \left\lfloor \frac{n}{2} \right\rfloor + 1](info/eq-majority.png)

Here `q` is the number of phones that make a majority and `n` is the number of phones (`num-servers`): 3 of 5, 3 of 4.

Because each phone votes once per term, and any two majorities share a phone, there can never be two leaders in the same term.

Terms work as a clock that only goes forward. Any message carrying a higher term than a phone's own makes that phone take the higher term and become a follower. That is how an old leader finds out it has been replaced.

### Why the timers are random

If every follower's ring ran out at the same moment, they would all stand at once, each vote for itself, and nobody would get a majority: a **split vote**. They would all wait the same time and split again, forever. Raft draws each wait at random from a range (the paper suggests 150 to 300 milliseconds), so usually one phone stands well before the others and wins (section 5.2). Here the range is `election-timeout-min` to `election-timeout-max` ticks. See "Split votes" below.


## How plans spread

When the leader gets a new plan, it adds it to its own list, tagged with its current term, and sends it to everyone in an **append entries** message (orange). With each plan it also sends the index and term of the entry just before it.

- **The consistency check.** A follower accepts only if its own list has an entry at that index with that term. Then it adds the new plans and answers **append ok** (turquoise).

- **Repairing a follower.** If the check fails, the follower answers **append refused** (magenta). The leader steps back one entry and tries again, and again, until the two lists agree. Then the follower's wrong tail is deleted and replaced with the leader's entries.

- **Committing.** Once a plan from the leader's current term is on a majority of phones, the leader marks it committed. Every later message tells the followers how far the committed part goes, and they write those plans into their calendars.

In the table, the number in each box is the term in which the plan was added, and the color goes with the term, as in the paper's own figures: green 1, yellow 2, blue 3, pink 4. A **filled** box is committed (as far as that phone knows); an **open** box is not yet.

Because of the consistency check, two lists that hold the same index with the same term are identical all the way up to it. The paper calls this the Log Matching Property.


## Where plans come from

Every `new-plan-every` ticks, a new plan reaches every phone that believes it is the leader. Normally that is one phone. The button `suggest a plan now` does the same at once.

This is a shortcut. In a real system, a client sends its request to a server, gets told who the leader is, and tries again there. The paper leaves clients to a longer version (section 7), and so does this model. The shortcut has one useful effect: during a cut ("A cut network, and CAP"), an old leader that doesn't know it has been replaced keeps getting plans. They pile up in its list as open boxes, and they never become committed.


## What survives a crash

Click a phone with `click a server to crash or restart it`, or press `crash the leader`. A crashed phone turns dark, says "crashed", and messages that reach it are lost.

- **Kept,** as if written to disk before answering any message: its term, who it voted for in that term, and its list. The table keeps showing the list while the phone is down.

- **Lost:** its role, how much it knows is committed, and its calendar. A restarted phone comes back as a follower and rebuilds its calendar from its list as the leader tells it what is committed.

The vote must be kept. A phone that forgot it had voted could vote twice in one term, and two candidates could both win it. The Paxos model's `acceptors-forget?` switch shows the same lesson for Paxos.


## Two rules that keep it safe

The mechanisms so far are not quite enough. Raft adds two rules.

- **Only an up-to-date candidate can win.** A request vote carries the index and term of the candidate's last entry. A phone refuses its vote if its own list is more up to date: its last entry has a later term, or the same term and a longer list (section 5.4.1). Every committed plan is on a majority, any winner needs a majority's votes, and those two majorities share a phone. So the winner already holds every committed plan, and plans only ever flow from the leader outward. The switch `vote-for-any-log?` breaks this rule ("A stale candidate").

- **A leader counts copies only of its own term's plans.** A plan from an earlier term can sit on a majority of phones and still be replaced later. The leader commits it only indirectly, when a plan of its own term after it is committed (section 5.4.2). The switch `count-old-terms?` breaks this rule. The next section shows why it matters.

The paper lists five properties that Raft keeps at all times (Figure 3 there). The model's referee checks every one of them, all the time, and counts every break in the monitors under `safety alarms`:

- **Election safety:** at most one leader per term (`two leaders/term` should stay at 1 or less);

- **Leader append-only:** a leader never deletes or rewrites its own list (`leader rewrote`);

- **Log matching:** lists that share an entry are identical up to it (`logs mismatch`);

- **Leader completeness:** a new leader holds every committed plan (`new leader lacks`);

- **State machine safety:** no two phones write different plans at the same place in their calendars (`calendar clash`, and `commit clash` for two leaders committing different plans at one index).


## Figure 8, played out

The paper's Figure 8 shows, in five small panels, why the second rule is needed. The scenario `figure 8` plays it out with five phones and the paper's own terms. Each step waits for an event, so random message delays can't reorder the story.

1. S2 leads term 1. Its plan reaches everyone and is committed (the green 1 in every row).

2. **(a)** S1 leads term 2. Its plan, a yellow 2, reaches only S2.

3. **(b)** S1 crashes. S5 stands and wins term 3 with votes from S3, S4 and itself. (S2 refuses: its list ends in term 2, later than S5's.) S5 takes a different plan for index 2, a blue 3, and crashes before sending it.

4. **(c)** S1 comes back and wins term 4. It copies its yellow 2 to S3. Now that plan is on S1, S2 and S3: a majority. But it is **not committed**, because it is not from S1's term. S1 takes a plan of term 4 and crashes before it can send it.

5. **(d)** S5 comes back and wins term 5 with votes from S2, S3 and S4: its list ends in term 3, later than theirs. It overwrites the yellow 2 everywhere with its blue 3. That is allowed, because the yellow 2 was never committed.

![The figure 8 scenario (seed 1). Watch index 2: the yellow 2 spreads to three of five phones in panel (c) and is still replaced by the blue 3 in panel (d).](info/fig8.gif)

![The four panels of the same run, at the end of each step. Compare them with Figure 8 of Ongaro and Ousterhout (2014).](info/fig8-panels.png)

Now turn on `count-old-terms?` and run it again. In (c), S1 counts three copies of the yellow 2 and commits it, and writes it into its calendar. In (d), S5's blue 3 is committed at the same index. When S1 restarts, it rebuilds its calendar from its new list and writes the blue 3 at index 2. Two different plans settled at one place: the banner turns red.

![The same run with `count-old-terms?` on (seed 1, tick 700): the alarm, and the clash counted under `calendar clash`.](info/fig8-broken.png)

The scenario `figure 8 (e)` plays the paper's last panel instead. In (c), S1's term-4 plan reaches S2 and S3 before S1 crashes. That plan is committed by counting, and the yellow 2 before it is committed with it. Now S5 can never win: S2 and S3 refuse it, because their lists end in term 4. One of them leads instead, and the yellow 2 stays.


## Split votes

Set `scenario` to `leader crash`, turn off `randomized-timeouts?`, set `delay-chance` to 0, and press `setup` and `go`. (With fixed timeouts, the phones' first timers are spaced 10 ticks apart, as if they were switched on one after another, so S1 leads first.)

Soon after tick 400 the leader crashes, just after sending a round of heartbeats. All four followers heard that round at the same moment, so all four rings run out at the same moment. Each stands, votes for itself, and refuses the others. Every term splits. The term climbs forever and nobody leads.

![Fixed timeouts after the leader's crash (seed 1). All four phones turn orange together, again and again; the term climbs, and no crown appears.](info/split.gif)

Turn `randomized-timeouts?` back on while it runs: within a few hundred ticks one phone stands first and wins.

The paper measured the same thing on real servers (section 8.3, Figure 14). With no randomness, electing a new leader took over 10 seconds, because of repeated split votes. A few milliseconds of randomness were enough to fix most of it.

This is the lesson of the Paxos model's section "Why it can't always finish" (the FLP result), met again. Raft never needs timing to be right to stay safe. It needs timing, here the random timers, to make progress.


## A cut network, and CAP

Press `cut off the leader`: the leader and the next phone around the ring (`minority-size` 2 in all) lose their links to the other three.

- The old leader doesn't know it has been cut off. It stays gold and keeps adding plans, but it can't get any of them onto a majority, so they stay open boxes.

- On the other side, a ring runs out, a phone wins a higher term, and the three of them go on committing.

- For a while there are **two crowns**, in two different terms. Only one of them can commit.

- Press `heal`. The old leader hears the higher term, steps down, and its open boxes are replaced by the new leader's plans.

![The minority leader scenario during the cut (seed 1, tick 800). Two leaders in different terms; the old leader's plans (open boxes) pile up and never commit.](info/minority.png)

![The same run after the heal (seed 1, tick 1150). Every list agrees again; the old leader's plans are gone.](info/minority-healed.png)

Like Paxos, this is the **CP** choice from the CAP theorem model. The minority side can't commit, so nothing it did needs taking back.


## A stale candidate

The scenario `stale candidate` cuts one follower off on its own at `cut-at`. Alone, it keeps standing for election and raising its term, while the others commit plans without it. At `heal-at` it comes back and stands at once, with a higher term than anyone and an old list.

- **With the rule:** its high term makes the leader step down, but nobody votes for it, because their lists are more up to date. Another phone wins the next term, and the stale phone catches up.

- **With `vote-for-any-log?` on:** everyone votes for it. It leads, and it overwrites committed plans with its own. The banner turns red.

![The stale candidate with `vote-for-any-log?` on (seed 1, tick 1200). The phone that missed the plans (S4 here) won, and its list replaced committed ones: every box from index 7 on is its term 6.](info/stale.png)

A returning phone with a high term disturbs an election even under the rule. The paper adds a fix for servers that have been removed from the group (section 6); this model leaves it out with the rest of membership changes ("What is left out").


## Raft and Paxos

**What is the same.**

- The same faults: machines stop and come back, and messages are late, lost or out of order. Nobody lies.

- The same majorities: any two share a member, and that member carries what was decided forward.

- The same bargain with timing: safety never depends on it, progress does. Paxos's stable leader needs timeouts too.

- Ongaro and Ousterhout say Raft gives a result equivalent to (multi-)Paxos, and is as efficient.

**What is different.**

- **Terms and ballots.** Both are numbers that only go up and make old leaders obsolete. A Paxos ballot belongs to one proposer by construction (`3A`). A Raft term is won by at most one server, through a vote.

- **The election is phase 1.** The paper describes Raft's election as the first of consensus's two phases. In Paxos, promises carry accepted values back to the new proposer, which must propose them again. In Raft, the election restriction means the winner already holds every committed entry, so entries flow only from the leader outward.

- **A strong leader.** In Paxos a leader is a speed-up, not needed for safety. In Raft everything goes through the leader.

- **A list without holes.** Multi-Paxos decides each slot of the list on its own and may leave gaps to fill. Raft's lists grow in order, and the consistency check keeps them identical up to any shared entry.

- **Old entries keep their old terms.** A new Paxos leader proposes an old value again under its own new ballot. A Raft leader copies old entries with their original term numbers. That is why it can't count copies of them to commit them: the Figure 8 rule.

The paper's authors designed Raft to be easier to understand, and tested that: of 43 students who learned both, 33 scored higher on a quiz about Raft than on one about Paxos (section 8.1). The authors note that the students' own impressions may have been biased. Both algorithms solve the same problem; the Paxos model shows the single-decision core they share.


## How to use it

![The top of the screen in NetLogo 7.0.4, 300 ticks after `setup` (seed 1). Settings on the left (the first four of eight groups show here), the picture in the middle with the notes under it, the counts and plots on the right.](info/interface.png)

The settings on the left come in eight groups:

1. **The group:** `num-servers` (3 to 7) and the `seed`. Press `setup` after changing them.

2. **Elections:** `randomized-timeouts?`, the range `election-timeout-min` to `election-timeout-max`, and `heartbeat-every`.

3. **Plans:** `new-plan-every` (0 for none) and `suggest a plan now`.

4. **Faults you can cause:** `drop-chance`, `delay-chance`, `click a server to crash or restart it`, `crash the leader`, `restart all`, random crashes with `crash-chance` and `down-ticks`, and `leader-crash-chance`: the chance that a leader crashes in the middle of sending a new plan, after only some phones have it.

5. **The network:** `cut off the leader`, `heal`, `minority-size`, and `draw a cut` (press it, then drag a line across the links you want to cut).

6. **Scenarios:** the `scenario` chooser (`leader crash`, `minority leader`, `figure 8`, `figure 8 (e)`, `stale candidate`) and `show-terms-on-dots?`, which writes each message's term on its dot.

7. **Broken on purpose:** `count-old-terms?` and `vote-for-any-log?`. Off is real Raft.

8. **Timing:** best left alone at first. `link-delay`, `max-extra-delay`, `max-batch` (how many plans one message carries), and the ticks the scenarios use (`crash-at`, `cut-at`, `heal-at`, `restart-at`).

**The color key.** In tools that color settings (NetLogo 7.0.4 keeps its own look), each group of settings has one color, with the same meanings across the three models of this series:

<table border="1" cellpadding="6" cellspacing="0">
<tr><th style="background-color:#f2f2f2;color:#222222;text-align:left">Color</th><th style="background-color:#f2f2f2;color:#222222;text-align:left">Settings</th><th style="background-color:#f2f2f2;color:#222222;text-align:left">What it means</th></tr>
<tr><td style="background-color:#cfe2ff;color:#08306b">blue</td><td style="background-color:#cfe2ff;color:#08306b">num-servers, seed (group 1); randomized-timeouts?, election-timeout-min, election-timeout-max, heartbeat-every (group 2)</td><td style="background-color:#cfe2ff;color:#08306b">The servers and how Raft runs</td></tr>
<tr><td style="background-color:#e2f7b5;color:#2f4400">lime</td><td style="background-color:#e2f7b5;color:#2f4400">new-plan-every (group 3)</td><td style="background-color:#e2f7b5;color:#2f4400">The work the servers are given</td></tr>
<tr><td style="background-color:#c9f4f8;color:#003b44">cyan</td><td style="background-color:#c9f4f8;color:#003b44">drop-chance, delay-chance, crash-chance, down-ticks, leader-crash-chance (group 4); minority-size (group 5)</td><td style="background-color:#c9f4f8;color:#003b44">Faults and the network</td></tr>
<tr><td style="background-color:#e0e0e0;color:#222222">gray</td><td style="background-color:#e0e0e0;color:#222222">scenario, show-terms-on-dots? (group 6); link-delay, max-extra-delay, max-batch, crash-at, cut-at, heal-at, restart-at (group 8)</td><td style="background-color:#e0e0e0;color:#222222">Scenarios, display and timing</td></tr>
<tr><td style="background-color:#ffd6d6;color:#6b0000">red</td><td style="background-color:#ffd6d6;color:#6b0000">count-old-terms?, vote-for-any-log? (group 7)</td><td style="background-color:#ffd6d6;color:#6b0000">Broken on purpose (off is real Raft)</td></tr>
</table>

**Colors in the view.** The three roles:

<table border="1" cellpadding="6" cellspacing="0">
<tr><th style="background-color:#f2f2f2;color:#222222;text-align:left">Color</th><th style="background-color:#f2f2f2;color:#222222;text-align:left">Role</th></tr>
<tr><td style="background-color:#d3dce8;color:#1c2a3a">blue-gray</td><td style="background-color:#d3dce8;color:#1c2a3a">Follower</td></tr>
<tr><td style="background-color:#ffe0b8;color:#5c2c00">orange</td><td style="background-color:#ffe0b8;color:#5c2c00">Candidate, asking for votes</td></tr>
<tr><td style="background-color:#fbe08a;color:#4a3600">gold, with a crown</td><td style="background-color:#fbe08a;color:#4a3600">Leader</td></tr>
</table>

The messages:

<table border="1" cellpadding="6" cellspacing="0">
<tr><th style="background-color:#f2f2f2;color:#222222;text-align:left">Color</th><th style="background-color:#f2f2f2;color:#222222;text-align:left">Message</th></tr>
<tr><td style="background-color:#cfe2ff;color:#08306b">blue</td><td style="background-color:#cfe2ff;color:#08306b">Request vote</td></tr>
<tr><td style="background-color:#cdeccd;color:#0f3d0f">green</td><td style="background-color:#cdeccd;color:#0f3d0f">Vote yes</td></tr>
<tr><td style="background-color:#ffd6d6;color:#6b0000">red</td><td style="background-color:#ffd6d6;color:#6b0000">Vote no</td></tr>
<tr><td style="background-color:#ececec;color:#222222">small light-gray dot</td><td style="background-color:#ececec;color:#222222">Heartbeat</td></tr>
<tr><td style="background-color:#ffe0b8;color:#5c2c00">orange</td><td style="background-color:#ffe0b8;color:#5c2c00">Append entries (a new plan or plans)</td></tr>
<tr><td style="background-color:#bfeee6;color:#00423a">turquoise</td><td style="background-color:#bfeee6;color:#00423a">Append ok</td></tr>
<tr><td style="background-color:#ffd0f0;color:#5c0047">magenta</td><td style="background-color:#ffd0f0;color:#5c0047">Append refused</td></tr>
</table>

The boxes in the table, by the term in which a plan was added:

<table border="1" cellpadding="6" cellspacing="0">
<tr><th style="background-color:#f2f2f2;color:#222222;text-align:left">Color</th><th style="background-color:#f2f2f2;color:#222222;text-align:left">Term</th></tr>
<tr><td style="background-color:#cdeccd;color:#0f3d0f">green</td><td style="background-color:#cdeccd;color:#0f3d0f">1</td></tr>
<tr><td style="background-color:#fff3a8;color:#4a4000">yellow</td><td style="background-color:#fff3a8;color:#4a4000">2</td></tr>
<tr><td style="background-color:#cfe2ff;color:#08306b">blue</td><td style="background-color:#cfe2ff;color:#08306b">3</td></tr>
<tr><td style="background-color:#ffd3e6;color:#5c0033">pink</td><td style="background-color:#ffd3e6;color:#5c0033">4</td></tr>
</table>

A filled box is committed (as far as that phone knows); an open box is not yet. Later terms repeat the colors.

On the right:

- `leader` names the leader and its term, or both leaders during a cut.

- `safety alarms` should stay at 0. Under it, six small monitors count each kind of break ("Two rules that keep it safe").

- `split votes` counts the terms that ended with no leader.

- The plots show each phone's term, each phone's commit index, the number of leaders in each term (never more than 1 unless a rule is broken), and the messages in flight by kind.

`go once` runs one tick.


## Things to notice

- **The ring tells you who stands next.** It turns orange just before it runs out.

- **A box can be on a majority and still open.** In the figure 8 scenario, look at index 2 in panel (c).

- **A restarted phone's boxes turn open.** It has forgotten how much is committed, until the leader's next message tells it. Its list is still there.

- **A new leader can't commit the old boxes at once.** They fill in only when a plan of its own term is committed after them.

- **The minority never guesses.** During a cut, the old leader's new boxes stay open.


## Things to try

- Seven phones, `drop-chance` 0.3, `crash-chance` 0.001. Can you make `safety alarms` rise without a broken-on-purpose switch? (In the model's stress runs, 60 runs in all, none ever did.)

- Set `election-timeout-max` to 105 (a narrow random range) and use the `leader crash` scenario with `delay-chance` 0. How long are the elections now?

- Make `heartbeat-every` longer than `election-timeout-min`. What happens to a perfectly healthy leader?

- With four phones, a majority is three. What does a 2-2 `draw a cut` do?

- Crash a follower for a long time while plans keep coming. When it comes back, watch the magenta refusals as the leader steps back to find where their lists agree.


## What the model shows, in numbers

The claims below were written down, with their pass marks, before the model was run. Each was checked over seeds 1 to 20 in NetLogo 7.0.4, at the default settings unless named.

- **Never two leaders in one term, and the lists never disagree.** Under 20% of messages lost, 30% delayed and random crashes, for 5000 ticks, every one of the paper's five properties held in **20 of 20** seeds, at two crash rates (0.05% and 0.2% per phone per tick). Plans kept being committed throughout: 81 to 121 per run at the lower rate.

- **Some stress tests were milder than planned.** Each claim also said how much should happen, so that a pass would mean something. At the lower crash rate the leader crashed less often than expected: fewer than 5 terms with a leader in 16 of the 20 seeds, and fewer than 3 changes of leader in 11. At the higher rate, 3 seeds still had fewer than 5 terms with a leader. At either rate, a follower's uncommitted entry was seldom overwritten (in 5 of 40 runs). Those marks were not met, and the report says so. The other scenarios show overwriting every time.

- **Crashes aimed at the leader.** So a further test, with its pass marks written down before it ran, crashed the leader in the middle of sending a plan (`leader-crash-chance` 0.1), on top of the same lost and late messages and random crashes. It met every mark in **20 of 20** seeds:
  - 6 to 12 such crashes per run;
  - 7 to 15 terms with a leader;
  - uncommitted entries overwritten in every run (2 to 8 each time);
  - the paper's five properties held throughout.

- **Fixed timeouts split forever.** After the leader's crash, four phones with the same timeout split every vote for 2000 ticks, in **20 of 20** seeds: 19 split votes in a row.

- **Random timeouts don't.** With timeouts drawn from 100 to 200 ticks, a new leader came 112 to 257 ticks after the crash, in **20 of 20** seeds, with at most one split vote. With a narrow range (100 to 105), it took 113 to 1237 ticks and up to 17 split votes.

- **The minority never commits.** In the minority leader scenario the old leader's 15 plans during the cut were never committed, the other side elected a new leader and committed 8 to 12 plans, two leaders held the role at once, and every list agreed within 48 ticks of the heal: **20 of 20** on each count.

- **Figure 8.** With the rule, the term-2 plan reached a majority and was still replaced, and nothing committed was ever lost, in **20 of 20**. With `count-old-terms?` on, two plans were settled at one index in **20 of 20**. In panel (e), S5 never won, in **20 of 20**.

- **The election restriction.** The stale phone never led with the rule, and always led and overwrote committed plans without it: **20 of 20** each.

- **Same seed, same run.** Two runs of the same seed gave identical results, down to every phone's list and the random-number generator's state.

![Electing a new leader after a crash. Left: ticks until a new leader (log scale); with fixed timeouts there was none in 2000 ticks (x's). Right: split votes on the way.](info/claims-chart.png)


## What is left out

- **Membership changes.** Adding or removing phones safely needs a two-step change through a joint configuration (the paper's section 6). Here the group is fixed at `setup`.

- **Snapshots.** Real lists are trimmed by saving a snapshot of the state machine. The paper leaves this to a longer version (section 7), and so does the model.

- **Clients,** as "Where plans come from" says.

- **Faster repair.** The leader steps back one entry at a time; the paper mentions a faster way in its longer version.

- **Duplicated messages.** The network loses, delays and reorders messages, but never sends one twice.


## Assumptions

- **A tick is a step of time.** A message takes `link-delay` ticks per hop; election timeouts are 100 to 200 ticks by default, about ten round trips, the ratio the paper recommends.

- **Clocks are perfect.** Every phone counts ticks the same way.

- **Plans appear at the leader** ("Where plans come from").

- **The table shows the last 14 places** of the longest list. The `index` row says which.

- **Messages that arrive in the same tick** are handled in a random order, drawn from the seed.

- **The referee sees everything.** No phone sees the monitors or the banner.


## NetLogo features

- Messages are turtles that move along links. The network code (links, moving dots, cutting, losing and delaying messages, the drag-a-cut line) is shared, character for character, with the CAP theorem and Paxos models.

- The table's boxes are turtles with two shapes, filled and open; the numbers in them are carried by invisible turtles (`tags`), as is the text under each phone.

- The election timer's ring is a turtle whose size follows the timer.

- The referee keeps plain lists, so the model needs no extensions.

- Watching never changes a run. The drawing and the referee run inside `with-local-randomness`, and the monitors and plots read the phones through sorted lists (`sort servers`), because `[ ... ] of servers`, `one-of` and `sort-on` draw from the random-number generator. So a run is the same whether or not anything watches it, even a program that reads the monitors with the model's own generator. (NetLogo's window already keeps its monitors and plots apart from the model's generator: 300 ticks in the window and 300 ticks headless give the same numbers.)


## Related models

- **The CAP theorem model** (the same series, first): copies of one value under a network cut, with a CP or an AP policy.

- **The Paxos model** (the same series, second): one decision by ballots and majorities, dueling proposers, a stable leader, and the FLP result.


## Credits and references

**Sources for the model**

- Ongaro, D. and Ousterhout, J. (2014). In search of an understandable consensus algorithm. In *Proceedings of the 2014 USENIX Annual Technical Conference (USENIX ATC '14)*, pp. 305-319. Philadelphia: USENIX Association. The source of the algorithm as modeled here: Figure 2's rules, Figure 3's properties, the election restriction and the commit rule (section 5.4), Figure 8, and the election timing results (section 8.3).

- Ongaro, D. (2015). Why the "Raft" name? Post to the raft-dev mailing list, December 15, 2015. https://groups.google.com/g/raft-dev/c/95rZqptGpmU. For where the name comes from.

- Lamport, L. (2001). Paxos made simple. *ACM SIGACT News* 32(4): 51-58. For the comparison with Paxos. (The journal details come from the standard citation; the copy consulted doesn't print them.)

**Data**

- None. The model uses no outside data.

**Software**

- Wilensky, U. (1999). *NetLogo*. Center for Connected Learning and Computer-Based Modeling, Northwestern University, Evanston, IL. https://ccl.northwestern.edu/netlogo/


## Copyright and license

Copyright 2026 Thomas Tuoti.

This model is free software: you can redistribute it and modify it under the terms of the GNU General Public License, version 3 or (at your option) any later version. It is distributed in the hope that it will be useful, but without any warranty.
