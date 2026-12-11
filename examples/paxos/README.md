# Paxos

*Version 1.0.0. License: GPL-3.0-or-later. Repository: <https://github.com/well-noted/distributed-systems-abm>.*

This model lives in the distributed-systems-abm repository, in the folder `paxos/` and on its `paxos` branch (https://github.com/well-noted/distributed-systems-abm/tree/paxos).

**Run it in your browser:** <https://well-noted.github.io/distributed-systems-abm/#paxos>. The page runs the Paxos model in your browser, with nothing installed, and offline from the downloaded file (`distributed-systems-abm-v1.0.0.html` in the [release](https://github.com/well-noted/distributed-systems-abm/releases/tag/v1.0.0)). It cannot read files or reach the network; **Download model** saves the NetLogo file.

## How to open

1. Install [NetLogo 7.0.4](https://www.netlogo.org/downloads/archive/7.0.4/) (full GUI; this model is
   built for that version).
2. Download the release zip `distributed-systems-abm-v1.0.0.zip` (or clone this repository) and unzip it.
3. Open `paxos/paxos.nlogox` from the unzipped folder in NetLogo with File > Open. Keep the folders `data/`
   and `info/` beside it: the model reads its data files from `data/` and the Info tab shows pictures
   from `info/`.

## How to cite

Tuoti, T. (2026). *Paxos* (version 1.0.0) [NetLogo model]. GitHub: <https://github.com/well-noted/distributed-systems-abm> (folder `paxos/`).

License: GPL-3.0-or-later (see `LICENSE`); data files
keep their own terms, stated in each `.dictionary.toml` beside them.

---

## What is it?

Picture a group of friends choosing a restaurant by text message. Two of them start organizing at once: one suggests tacos, the other pho. Some messages never arrive. One friend's phone dies halfway through, then comes back. And yet everyone has to end up at the *same* place. Nobody may go to the taco place while the others sit in the pho place.

How do you run that group chat so it can never go wrong? That is the problem of **consensus**, and **Paxos** is the classic answer.

This model replaces the friends with computers:

- the **proposers** at the top are the organizers. Each would like its own restaurant chosen;

- the **acceptors** in the middle are the friends who vote;

- the **learners** at the bottom are the friends who just want to know where to go.

The moving dots are the messages between them. You can lose messages, delay them, crash machines, cut the network, and set two organizers against each other. Paxos never lets two different restaurants be chosen. What it can't always do is finish, and the model shows you why.

This is the **second model in a series of three** on distributed systems, in this order: **CAP first**, **Paxos second** (this model), **Raft last**. The CAP model comes before this one, and the Raft model comes after it.

![One round of Paxos with one proposer (seed 1). Blue prepares go down, turquoise promises come back, orange accepts go down, green accepteds go up and on to the learners. The ballot, 1A, rides on every dot.](info/round.gif)


## Where the name comes from

Leslie Lamport first told the algorithm as a story about a parliament on the Greek island of Paxos. Its legislators were only part-time: they wandered in and out of the chamber, and their messengers were forgetful. Still, every legislator's ledger of decrees had to agree with every other's.

The story was a joke that many readers missed, and Lamport later retold the same algorithm in plain terms. This model follows the plain version, with friends instead of legislators, and keeps the ledger: each acceptor is drawn as one.


## How a round works

### Ballots

Every attempt to get a value chosen is a **ballot**, with a number. Here a ballot is written like `3A`: proposer A's third try.

- Ballots are ordered by the round first, then by the proposer: `3B` beats `3A`, and `4A` beats `3C`.

- No two proposers ever use the same ballot.

- A proposer starting a new try picks a round higher than any it has used or heard of.

The size of a majority, as the model computes it (`majority`):

![latex: q = \left\lfloor \frac{n}{2} \right\rfloor + 1](info/eq-majority.png)

Here `q` is the number of acceptors that make a majority and `n` is the number of acceptors (`num-acceptors`): 3 of 5, 3 of 4.

### Phase 1: prepare and promise

1. The proposer sends **prepare** (blue) with its ballot to every acceptor.

2. An acceptor that has never promised a higher ballot answers with a **promise** (turquoise): "I won't accept anything older than this ballot." The promise also says what the acceptor has *already accepted*, if anything: the ballot and the value.

3. An acceptor that has promised a higher ballot answers **rejected** (red) instead, and tells the proposer how high it has gone.

### Phase 2: accept and accepted

4. Once a **majority** of acceptors has promised, the proposer picks the value to propose:

   - if any promise reported an accepted value, it must take the one with the highest ballot;

   - only if none did may it propose its own.

5. It sends **accept** (orange) with its ballot and that value.

6. An acceptor that hasn't promised a higher ballot meanwhile accepts it, writes it in its ledger, and sends **accepted** (green) to the proposer and to every learner.

7. A value is **chosen** the moment a majority of acceptors has accepted the same ballot. A learner knows it once it has heard that from a majority.

The acceptor's text shows its ledger: `promised 4B` and `accepted 3A`. Its color is the restaurant it has accepted: yellow tacos, pink pho, violet pizza, gray for none yet.


## Why the choice can never change

Two facts make Paxos safe.

- **Any two majorities share at least one acceptor.** Of five acceptors, any three and any other three overlap.

- **That shared acceptor passes the value on.** Once a value is chosen, a majority has accepted it. A later proposer needs promises from a majority too, so at least one promise comes from an acceptor that accepted the chosen value. Step 4 then *forces* the later proposer to propose that same value.

So every later ballot carries the same restaurant. You can watch it happen: in step 4 of TRY THIS, proposer B turns from pink (pho) to yellow (tacos) when its promises bring tacos back. A late organizer doesn't get to change the plan; it can only repeat it.

Two parts of this are easy to miss:

- **The promise matters as much as the answer.** Without "I won't accept anything older", an old, slow accept could arrive after a newer value had been chosen and spoil the count.

- **The acceptors must remember.** An acceptor writes its promise and its accepted value down *before* it answers, and keeps them through a crash. Paxos requires this. A crashed acceptor in this model keeps its ledger, and shows it while it is down.


## What can go wrong (and what can't)

Lamport's model of the world allows exactly these faults, and so does this one:

- **Lost messages.** `drop-chance` loses each message with that chance; you see it vanish halfway with a red x. A proposer that waits too long (`retry-timeout`) simply tries again with a higher ballot.

- **Late messages.** Every hop takes `link-delay` ticks, and with chance `delay-chance` a message takes up to `max-extra-delay` more. A late dot crawls.

- **Crashes.** A crashed machine does nothing, and messages that reach it are lost. It may come back. An acceptor keeps its ledger; a proposer keeps only its highest round; a learner keeps what it learned.

- **A cut network.** `cut the network`, or drag a line with `draw a cut`.

None of these can make Paxos choose two values. They can only slow it down or stop it.

### What if acceptors forgot?

The switch `acceptors-forget?` breaks the rule on purpose: a restarted acceptor wipes its ledger. With the `amnesia` scenario, proposer A gets tacos chosen by acceptors 1 to 3. Then those three crash, and 1 and 2 come back. Proposer B asks acceptors 1, 2, 4 and 5. Nobody remembers tacos, so B is free to propose pho, and pho is chosen too.

![The amnesia scenario with `acceptors-forget?` on (seed 1, tick 300). Tacos was chosen first; after acceptors 1 and 2 forgot it, pho was chosen as well. The learners heard tacos, but acceptors 1, 2, 4 and 5 now hold pho, and acceptor 3 (crashed) still holds tacos: the group is split.](info/amnesia.png)

With the switch off (the real Paxos), the same scenario chooses tacos twice, in 20 seeds out of 20.


## Dueling proposers

Two organizers can get in each other's way. A finishes phase 1 with ballot `1A`. Before its accepts arrive, B's prepare with `1B` gets there, and the acceptors promise `1B`. A's accepts are rejected, so A tries `2A`, which spoils B's accepts, and so on. Nothing is broken, and nothing is ever chosen twice. But nothing gets chosen at all.

On an ordinary network, luck usually ends a duel in a round or two: one proposer's accepts happen to arrive first. In the model's runs, two proposers decided in all 20 seeds, by tick 52 at the latest, reaching at most round 4.

To show a duel that never ends, the switch `unlucky-timing?` plays an **unlucky network**. While it is on, an accept request that reaches an acceptor is held at the door for as long as another proposer is in the middle of a round. It gets in only after the rival's higher prepare has arrived, so it is always rejected.

- This is a **legal** schedule. Paxos assumes messages can be delayed for any length of time, and every message here is still delivered, just late.

- It is also **adversarial**: a real network is rarely this unlucky. It plays the worst timing on purpose, which is exactly the kind of timing the next section is about.

![Two proposers with `unlucky-timing?` on (seed 1). Each proposer's accepts are held until the other's higher prepare has arrived, so both keep raising their ballots, and nothing is chosen.](info/duel.gif)


## Why it can't always finish

In 1985 Fischer, Lynch and Paterson proved a result now known as **FLP**. Picture machines that can only talk by messages, where a message can take any amount of time, and where a machine might crash. From outside, a crashed machine and a slow one look the same: both are silent.

Now ask for a procedure that always ends with every working machine agreeing on one value. FLP shows that if even one machine may crash, no fixed procedure can promise this. For any such procedure, some unlucky order of delays keeps the group undecided forever.

Paxos makes a clear choice:

- it **never** breaks agreement, whatever the timing;

- it gives up the promise to **always** finish.

In practice it does finish, because real networks are usually on time. A leader picked by timeouts, or proposers that wait a random while before trying again, break the tie. The unlucky network above plays the bad timing that FLP says always exists.

FLP doesn't say agreement is rare or useless. It is about guarantees under the worst timing, for procedures without randomness.


## A stable leader

Lamport's fix for the duel is to let only one proposer, the **leader**, try at a time. With `stable-leader?` on:

- every proposer sends a small gray **heartbeat** to the others every `heartbeat-every` ticks;

- a proposer leads when it has heard nothing from a proposer with an earlier name for `leader-timeout` ticks. A leads while it is up and heard; the others wait.

With no rival, even the unlucky network has nothing to hold, and the leader decides in one round. If the leader crashes (`crash the leader`), the next proposer takes over after the silence. It uses a higher ballot, and keeps whatever was already chosen.

Choosing a leader needs clocks (the timeout), which is how real systems get around FLP. If the network splits the proposers, both sides may think they lead and duel for a while. That costs time, never safety.

![Three proposers, a stable leader and the unlucky network (seed 1, tick 60). Only A ran a ballot; B and C wait. Tacos was chosen in one round.](info/leader.png)


## The network cut, and CAP

`cut the network` splits off the rightmost `minority-size` acceptors, together with proposer B and the last learner. B's side has only two of five acceptors, so B can never gather a majority. It tries again and again, and fails. A's side has three, and decides.

![The minority cut (seed 1, tick 300). A got tacos chosen with acceptors 1 to 3. B, cut off with acceptors 4 and 5, is on its fifth ballot and still in phase 1.](info/minority-cut.png)

After `heal`, B's next ballot reaches a majority. Its promises bring tacos back, so B proposes tacos, and the learner on B's side finally hears it.

![After the heal (seed 1, tick 700). B's ballot carried tacos, every acceptor now holds it, and both learners know.](info/minority-healed.png)

This is the **CP** choice from the CAP theorem model: during a partition the majority side keeps working and the minority side waits rather than guess. Paxos is the exact, provably safe version of that choice.


## How to use it

![The whole screen with two proposers and `unlucky-timing?` on, 120 ticks after `setup` (seed 1). Settings on the left, the picture in the middle with the notes under it, the counts and plots on the right. The ballot plot shows the duel's two staircases.](info/interface.png)

The settings on the left come in five groups:

1. **The machines:** `num-proposers` (1 to 3), `num-acceptors` (3 to 7), `num-learners` (1 to 3) and the `seed`. Press `setup` after changing them.

2. **The proposers:** `stable-leader?`; the `scenario` chooser for the scripted runs (`no majority`, `minority cut`, `leader crash`, `amnesia`); and `show-ballots-on-dots?`, which writes each message's ballot on its dot.

3. **Faults you can cause:** `drop-chance`, `delay-chance`, `click a machine to crash or restart it` (press it, then click machines in the view), `crash the leader`, `restart all`, random crashes with `crash-chance` and `down-ticks`, `unlucky-timing?` and `acceptors-forget?`.

4. **The network:** `cut the network`, `heal`, `minority-size`, and `draw a cut` (press it, then drag a line across the links you want to cut).

5. **Timing:** best left alone at first. `link-delay`, `max-extra-delay`, `retry-timeout`, `leader-timeout`, `heartbeat-every`, `start-spread` (how far apart the proposers start), and the ticks the scenarios use (`restart-at`, `heal-at`, `crash-at`).

**The color key.** In tools that color settings (NetLogo 7.0.4 keeps its own look), each group of settings has one color, with the same meanings across the three models of this series:

<table border="1" cellpadding="6" cellspacing="0">
<tr><th style="background-color:#f2f2f2;color:#222222;text-align:left">Color</th><th style="background-color:#f2f2f2;color:#222222;text-align:left">Settings</th><th style="background-color:#f2f2f2;color:#222222;text-align:left">What it means</th></tr>
<tr><td style="background-color:#cfe2ff;color:#08306b">blue</td><td style="background-color:#cfe2ff;color:#08306b">num-proposers, num-acceptors, num-learners, seed, stable-leader?, scenario, show-ballots-on-dots?</td><td style="background-color:#cfe2ff;color:#08306b">The machines and the proposers</td></tr>
<tr><td style="background-color:#c9f4f8;color:#003b44">cyan</td><td style="background-color:#c9f4f8;color:#003b44">drop-chance, delay-chance, crash-chance, down-ticks, unlucky-timing?, minority-size</td><td style="background-color:#c9f4f8;color:#003b44">Faults and the network</td></tr>
<tr><td style="background-color:#ffd6d6;color:#6b0000">red</td><td style="background-color:#ffd6d6;color:#6b0000">acceptors-forget?</td><td style="background-color:#ffd6d6;color:#6b0000">Broken on purpose (off is real Paxos)</td></tr>
<tr><td style="background-color:#e0e0e0;color:#222222">gray</td><td style="background-color:#e0e0e0;color:#222222">link-delay, max-extra-delay, retry-timeout, leader-timeout, heartbeat-every, start-spread, restart-at, heal-at, crash-at</td><td style="background-color:#e0e0e0;color:#222222">Timing</td></tr>
</table>

**Colors in the view.** The messages:

<table border="1" cellpadding="6" cellspacing="0">
<tr><th style="background-color:#f2f2f2;color:#222222;text-align:left">Color</th><th style="background-color:#f2f2f2;color:#222222;text-align:left">Message</th></tr>
<tr><td style="background-color:#cfe2ff;color:#08306b">blue</td><td style="background-color:#cfe2ff;color:#08306b">Prepare</td></tr>
<tr><td style="background-color:#bfeee6;color:#00423a">turquoise</td><td style="background-color:#bfeee6;color:#00423a">Promise</td></tr>
<tr><td style="background-color:#ffd6d6;color:#6b0000">red</td><td style="background-color:#ffd6d6;color:#6b0000">Rejected</td></tr>
<tr><td style="background-color:#ffe0b8;color:#5c2c00">orange</td><td style="background-color:#ffe0b8;color:#5c2c00">Accept</td></tr>
<tr><td style="background-color:#cdeccd;color:#0f3d0f">green</td><td style="background-color:#cdeccd;color:#0f3d0f">Accepted</td></tr>
<tr><td style="background-color:#e0e0e0;color:#222222">small gray dot</td><td style="background-color:#e0e0e0;color:#222222">Heartbeat (with stable-leader? on)</td></tr>
</table>

The restaurants, which also color a proposer or an acceptor holding one:

<table border="1" cellpadding="6" cellspacing="0">
<tr><th style="background-color:#f2f2f2;color:#222222;text-align:left">Color</th><th style="background-color:#f2f2f2;color:#222222;text-align:left">Value</th></tr>
<tr><td style="background-color:#fff3a8;color:#4a4000">yellow</td><td style="background-color:#fff3a8;color:#4a4000">Tacos</td></tr>
<tr><td style="background-color:#ffd3e6;color:#5c0033">pink</td><td style="background-color:#ffd3e6;color:#5c0033">Pho</td></tr>
<tr><td style="background-color:#e3d4ff;color:#33105c">violet</td><td style="background-color:#e3d4ff;color:#33105c">Pizza</td></tr>
<tr><td style="background-color:#e0e0e0;color:#222222">gray</td><td style="background-color:#e0e0e0;color:#222222">Nothing yet</td></tr>
</table>

On the right:

- `chosen` names the value, its ballot and the tick, as a referee sees it from above. No machine sees this.

- `values chosen` should never go above 1. If it shows 2, the banner in the view turns red.

- The **ballot rounds** plot is the clearest picture of a duel: two staircases climbing together. With a leader it is one short step.

- **Acceptors holding each value** and **messages in flight** show the rest.

`go once` runs one tick, for stepping through a round.


## Things to notice

- **A value is chosen before anyone knows it.** The `chosen` monitor changes at the tick the third acceptor accepts. The learners find out a few ticks later, when the green messages arrive.

- **Proposers change their minds.** A proposer's color is the value it carries. Watch it switch when its promises bring back an older value.

- **Losing messages costs rounds, not safety.** With `drop-chance` 0.3 the ballots climb (`2A`, `3A`...), but `values chosen` stays at 1.

- **A majority, any majority.** With five acceptors, any two can be down. With three down, nothing is chosen, however long you wait.

- **The minority never guesses.** On the small side of a cut, the proposer keeps trying and the learner keeps saying "knows nothing yet".


## Things to try

- Set `num-proposers` to 3 and `drop-chance` to 0.3, and raise `crash-chance`. Can you get two values chosen without `acceptors-forget?`? (In the model's stress runs, under heavier faults than these, no seed ever did.)

- Turn on `unlucky-timing?` with two proposers, then switch on `stable-leader?` while it runs. How long until a value is chosen?

- In leader mode, cut the link between A and B with `draw a cut`. Both now think they lead. Do they duel? Is anything chosen twice?

- Make `retry-timeout` shorter than a round trip (four hops of `link-delay`). What happens to a lone proposer?

- Use 4 acceptors. A majority is now 3. Why is a 2-2 cut worse than a 1-3 cut?


## What the model shows, in numbers

The claims below were written down, with their pass marks, before the model was run. Each was checked over seeds 1 to 20 in NetLogo 7.0.4, at the default settings unless named.

- **Never two values.** Three proposers, no leader, 20% of messages lost, 30% delayed, random crashes (each machine 0.2% per tick, down 50 ticks), 3000 ticks. At most one value was chosen in **20 of 20** seeds, and no learner ever learned a wrong value. This wasn't an empty test: every seed chose a value, and every seed chose it on 14 to 30 different ballots, all carrying the same value.

- **The unlucky duel never ends.** Two proposers, `unlucky-timing?` on, 2000 ticks: nothing chosen in **20 of 20** seeds, while the ballots climbed to round 178 to 184.

- **An ordinary duel ends by luck.** The same without the unlucky network: a value chosen in **20 of 20** seeds, by tick 15 to 52, within 2 to 4 rounds.

- **A leader decides.** Three proposers, a stable leader, the unlucky network: a value chosen by tick 31 at the latest, in **20 of 20**, and only the leader ever started a ballot.

- **No majority, no decision.** Three of five acceptors down: nothing chosen in 1000 ticks, in **20 of 20**, although the proposer tried 17 ballots. One acceptor back at tick 1000, and a value was chosen by tick 1078, in **20 of 20**.

- **The minority waits, then adopts.** In the minority cut, B's side chose nothing before the heal, A's side chose tacos, pho was never chosen, and the learner on B's side learned tacos 30 to 47 ticks after the heal: **20 of 20** on each count.

- **Memory matters.** The amnesia scenario chose one value with memory and two without, **20 of 20** each.

- **Same seed, same run.** Two runs of the same seed gave identical results, down to every ledger and the random-number generator's state.

![The duels in numbers. Left: the tick of the decision (log scale). With the unlucky network, two proposers never decided (x's at 2000); without it, they decided within 52 ticks; a leader decided within 31. Right: the highest ballot round reached.](info/claims-chart.png)


## From one decision to many

This model chooses **one** value. Real systems need a sequence of them: a log of commands that every copy of a database carries out in the same order. **Multi-Paxos** is the name for running one Paxos decision per slot of the log. It is not modeled here, or anywhere in this series.

The trick that makes it cheap is the stable leader. A leader runs phase 1 once, for all future slots at the same time. After that, each new command costs only phase 2: one accept and one accepted per acceptor. Gaps left by a crashed leader are filled with "do nothing" entries.

A log of decisions is what the **Raft** algorithm was designed around, with a leader at its heart from the start. The Raft model, the last in this series, plays that design out.


## Assumptions

- **One decision**, not a log (see "From one decision to many").

- **Separate machines for each role.** In real systems one server usually plays proposer, acceptor and learner at once. Separate rows make the messages easier to follow.

- **Learners hear directly from every acceptor.** That is the simplest of Lamport's options, and costs the most messages.

- **Faults are clean.** Messages are lost or late, never garbled, duplicated or forged. Machines stop; they never lie. (Lying machines need a different family of algorithms, called Byzantine.)

- **A tick is a step of time.** Clocks are perfect, which the leader's timeouts rely on.

- **Messages that arrive in the same tick** are handled in a random order, drawn from the seed.


## NetLogo features

- Messages are turtles that move along links. The network code (links, moving dots, cutting, losing and delaying messages, the drag-a-cut line) is shared, character for character, with the CAP theorem model.

- An unlucky-network message is kept alive at its destination and offered again every tick until it may enter.

- Text under each machine is carried by invisible turtles (`tags`), since a turtle has only one label.

- The referee's record of what was chosen uses plain lists, not the table extension, so the model needs no extensions.


## Related models

- **The CAP theorem model** (the same series, first): copies of one value under a network cut, with a CP or an AP policy. Paxos is the careful form of its CP choice.

- **The Raft model** (the same series, last): a replicated list of plans kept by a leader, built around the ideas in this model.


## Credits and references

**Sources for the model**

- Lamport, L. (1998). The part-time parliament. *ACM Transactions on Computer Systems* 16(2): 133-169. The original account of Paxos, told as the story of the Paxon parliament.

- Lamport, L. (2001). Paxos made simple. *ACM SIGACT News* 32(4): 51-58. The plain retelling followed here: the roles, the two phases, learners, dueling proposers and the leader. (The journal details come from the standard citation; the copy consulted doesn't print them.)

- Fischer, M. J., Lynch, N. A. and Paterson, M. S. (1985). Impossibility of distributed consensus with one faulty process. *Journal of the ACM* 32(2): 374-382. The FLP result, cited here as Lamport (2001) cites it; the paper itself was not consulted for this model.

**Data**

- None. The model uses no outside data.

**Software**

- Wilensky, U. (1999). *NetLogo*. Center for Connected Learning and Computer-Based Modeling, Northwestern University, Evanston, IL. https://ccl.northwestern.edu/netlogo/


## Copyright and license

Copyright 2026 Thomas Tuoti.

This model is free software: you can redistribute it and modify it under the terms of the GNU General Public License, version 3 or (at your option) any later version. It is distributed in the hope that it will be useful, but without any warranty.
