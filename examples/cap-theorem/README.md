# CAP theorem

*Version 1.0.0. License: GPL-3.0-or-later. Repository: <https://github.com/well-noted/distributed-systems-abm>.*

This model lives in the distributed-systems-abm repository, in the folder `cap-theorem/` and on its `cap-theorem` branch (https://github.com/well-noted/distributed-systems-abm/tree/cap-theorem).

**Run it in your browser:** <https://well-noted.github.io/distributed-systems-abm/#cap-theorem>. The page runs the CAP theorem model in your browser, with nothing installed, and offline from the downloaded file (`distributed-systems-abm-v1.0.0.html` in the [release](https://github.com/well-noted/distributed-systems-abm/releases/tag/v1.0.0)). It cannot read files or reach the network; **Download model** saves the NetLogo file.

## How to open

1. Install [NetLogo 7.0.4](https://www.netlogo.org/downloads/archive/7.0.4/) (full GUI; this model is
   built for that version).
2. Download the release zip `distributed-systems-abm-v1.0.0.zip` (or clone this repository) and unzip it.
3. Open `cap-theorem/cap-theorem.nlogox` from the unzipped folder in NetLogo with File > Open. Keep the folders `data/`
   and `info/` beside it: the model reads its data files from `data/` and the Info tab shows pictures
   from `info/`.

## How to cite

Tuoti, T. (2026). *CAP theorem* (version 1.0.0) [NetLogo model]. GitHub: <https://github.com/well-noted/distributed-systems-abm> (folder `cap-theorem/`).

License: GPL-3.0-or-later (see `LICENSE`); data files
keep their own terms, stated in each `.dictionary.toml` beside them.

---

## What is it?

Picture five shops in a chain that share one price list. Each shop keeps its own copy, and when one shop changes a price, it phones the others.

Now the phone line goes dead between some of the shops. A customer walks in and asks for a price. The shop can:

- **refuse to answer** until the line is back, so it never quotes a wrong price; or

- **quote from its own copy**, which might be out of date.

There is no third option that is always right. That, in a sentence, is the **CAP theorem**.

This model replaces the shops with computers. Five **replicas** (copies of the same data, kept on different computers) each hold a copy of one number, `x`. **Clients** (the people or programs using the data) read `x` and change it. The moving dots are the messages between them. You cut the network yourself and watch what each choice costs.

This is the **first model in a series of three** on distributed systems, in this order: **CAP first** (this model), **Paxos second**, **Raft last**. This model asks what a system must give up when its network splits. The Paxos model then shows one careful way for machines to agree on a value, and the Raft model builds on that to agree on a whole list of plans.

![A partition and a heal under AP. The two sides drift to different colors (different values of x), then one color wins after healing. Seed 1, cut at tick 80, healed at tick 240. Rendered by NetLogo 7.0.4.](info/partition-ap.gif)



## The three letters

The theorem is about three properties of a system that keeps copies of data:

- **C, consistency.** Every read returns the most recent write that has finished, as if there were only one copy. The formal name is *linearizability*. This is stricter than everyday "consistent", and it is not the C of database transactions (ACID).

- **A, availability.** Every request that reaches a working replica gets an answer, eventually. Not an error: an answer.

- **P, partition tolerance.** The system keeps running when the network loses messages between some replicas. A **partition** is such a split: some computers can't hear some others.

Networks do split, so a real system must tolerate partitions. The theorem says that *during* a partition it can't also keep both C and A. It has to give up one:

- **CP** keeps consistency and refuses some requests.

- **AP** keeps answering, and some answers are stale.

When the network is whole, nothing forces the choice. A system can be consistent and available at once. It pays in waiting time instead, which is the idea behind the PACELC extension (see below).


## How it works

### The pieces

- **Replicas:** the drum shapes on the circle. Each holds a value of `x` and a *version* that says how new it is. The label shows the value, and the color does too, so **same color means same value**.

- **Clients:** the people around the outside, two per replica. Each talks only to its own replica. A client sends one request, waits for the answer, then (sometimes) sends another.

- **Messages:** the dots on the links. Each one takes `link-delay` ticks to cross between replicas. Their colors:

<table border="1" cellpadding="6" cellspacing="0">
<tr><th style="background-color:#f2f2f2;color:#222222;text-align:left">Color</th><th style="background-color:#f2f2f2;color:#222222;text-align:left">Message</th></tr>
<tr><td style="background-color:#cfe2ff;color:#08306b">blue</td><td style="background-color:#cfe2ff;color:#08306b">A read, or a replica asking</td></tr>
<tr><td style="background-color:#ffe0b8;color:#5c2c00">orange</td><td style="background-color:#ffe0b8;color:#5c2c00">A write</td></tr>
<tr><td style="background-color:#cdeccd;color:#0f3d0f">green</td><td style="background-color:#cdeccd;color:#0f3d0f">An OK or an answer</td></tr>
<tr><td style="background-color:#ffd6d6;color:#6b0000">red</td><td style="background-color:#ffd6d6;color:#6b0000">A refusal</td></tr>
<tr><td style="background-color:#e0e0e0;color:#222222">gray</td><td style="background-color:#e0e0e0;color:#222222">Background catch-up</td></tr>
</table>

### Every tick

1. **Clients ask.** An idle client sends a request with chance `request-rate`. It is a write with chance `write-share`, otherwise a read. Each write gets a new number, so "x = 17" means write number 17.

2. **Messages move.** A message on a link that has been cut is lost: you'll see a small red x.

3. **Replicas answer**, by the `policy` you chose.

4. **Catch-up.** Every `sync-every` ticks, each replica sends its copy to one replica it can still reach, picked at random. The newer version wins.

### AP: answer anyway

- A read is answered at once from the replica's own copy.

- A write changes the replica's own copy, says OK at once, and then sends the new value to every replica it can reach.

- When two copies meet, the newer version wins: **last writer wins**. The version is the tick of the write (a perfect shared clock), with the write's number to break ties.

### CP: ask a majority first

The replica that gets a request works in two rounds:

1. **Ask.** It asks every replica it can reach for its copy, and waits until a **majority** (3 of 5, counting itself) has answered. It takes the newest version it saw. For a write, it makes a version one higher.

2. **Store.** It sends that value to the others and waits for a majority to say they stored it. Only then does it answer the client.

- If a majority hasn't answered within `timeout` ticks, the client is **refused** (a red X).

- Why it works: any two majorities share at least one replica. So a request always meets the newest finished write. The second round also stops two readers from seeing time run backward. This two-round method is a classic one (Attiya, Bar-Noy and Dolev 1995).

### What is counted

- **Stale read:** a read that returns something older than a write that some client had *already been told was OK* when the read was sent. A system with C has none.

- **Refused:** requests that got an error instead of an answer.

- **Lost writes:** writes that got an OK and were then overwritten by a writer who never saw them. The model tracks who has seen what with *version vectors* (a list of counters, one per replica).

- **Replicas that disagree:** how many distinct values the replicas hold, minus one.

- **Ticks to converge:** after a heal, how long until every replica holds a version at least as new as the newest one anywhere at the moment of healing.


## How to use it

![The whole screen, under AP, 120 ticks after `cut the network` (seed 1). Rendered by Logos modeling software. Settings on the left, the picture in the middle with the notes under it, the counts and plots on the right.](info/interface.png)

- **`setup`, then `go`.** Start here.

- **`policy`:** AP or CP. You can switch it while the model runs.

- **`cut the network`:** splits the circle in two. The `minority-size` replicas on the right lose their links to the rest. **`heal`** restores every link.

- **`draw a cut (drag in the view)`:** an extra for mouse users. Press it, then drag a line across the view: every link the line crosses is cut. With it you can isolate one replica, make three islands, or cut only some links. Everything in TRY THIS works without it, so a phone or tablet is enough.

- **`scripted-partition?`:** cuts by itself at tick `cut-at` and heals at `heal-at`. This is how the pictures and the numbers below were made.

- **`seed`:** every random choice comes from it. The same seed and settings give the same run, tick for tick.

- **One run of the numbers below,** typed in the Command Center:

```
setup
set scripted-partition? true
repeat 1000 [ go ]
show (list stale-reads refused lost-writes)
```

- **The traffic sliders**, at the bottom left: `request-rate`, `write-share`, `link-delay`, `timeout` and `sync-every`. Their defaults are fine for a first look.

**The color key.** In tools that color settings (NetLogo 7.0.4 keeps its own look), each group of settings has one color, with the same meanings across the three models of this series:

<table border="1" cellpadding="6" cellspacing="0">
<tr><th style="background-color:#f2f2f2;color:#222222;text-align:left">Color</th><th style="background-color:#f2f2f2;color:#222222;text-align:left">Settings</th><th style="background-color:#f2f2f2;color:#222222;text-align:left">What it means</th></tr>
<tr><td style="background-color:#cfe2ff;color:#08306b">blue</td><td style="background-color:#cfe2ff;color:#08306b">num-replicas, clients-per-replica, seed, policy</td><td style="background-color:#cfe2ff;color:#08306b">The system and its choice</td></tr>
<tr><td style="background-color:#c9f4f8;color:#003b44">cyan</td><td style="background-color:#c9f4f8;color:#003b44">minority-size, scripted-partition?, cut-at, heal-at</td><td style="background-color:#c9f4f8;color:#003b44">The network and its cuts</td></tr>
<tr><td style="background-color:#e2f7b5;color:#2f4400">lime</td><td style="background-color:#e2f7b5;color:#2f4400">request-rate, write-share, link-delay, timeout, sync-every</td><td style="background-color:#e2f7b5;color:#2f4400">The traffic</td></tr>
</table>


## Things to notice

- **Under AP, the two sides drift apart.** Each side keeps taking writes, so their colors split. `stale reads` climbs and `refused` stays at 0.

![AP at tick 500, seed 1, while the network is cut (since tick 300). The three replicas on the left agree on x = 50. The two on the right have moved on to 53 and 54 (the newest write is still on its way across their link). Everyone still gets answers; the yellow clients just got stale ones. Rendered by NetLogo 7.0.4.](info/cut-ap.png)

- **Under CP, the small side goes quiet.** Its replicas dim, and its clients get red X's. The three on the left keep working, a little slower. `stale reads` stays at 0.

![CP at tick 500, seed 1, while the network is cut. The two replicas on the right can't reach a majority, so they refuse, and their color is dimmed. Rendered by NetLogo 7.0.4.](info/cut-cp.png)

![The same partition and heal as the first picture, under CP. Seed 1, cut at tick 80, healed at tick 240. Rendered by NetLogo 7.0.4.](info/partition-cp.gif)

- **Healing is quick here.** One color wins and spreads within a few catch-up rounds.

- **AP is a little stale even with the network whole.** A new value needs `link-delay` ticks to reach the other replicas, and a read in that gap is stale. This is PACELC's point: *if* there is a Partition, choose A or C; *else*, choose Latency or Consistency.

- **CP is slower all the time:** about 27 ticks per request against 3 for AP, at the defaults. Watch the `response time` plot.


## Things to try

- **Isolate one replica:** set `minority-size` to 1 and cut. Under CP, only its two clients are refused.

- **Make an even split:** set `num-replicas` to 4, `setup`, and cut 2 against 2. Under CP, *nobody* has a majority, so every client is refused. Why do real systems prefer an odd number of replicas?

- **Make the network slower:** raise `link-delay` and compare stale reads under AP with the network whole. What happens to CP's response time?

- **Make CP impatient:** lower `timeout` below four hops (4 × `link-delay`). Now CP refuses even when nothing is cut. Why?

- **Cut only some links** with `draw a cut`, so that A can reach B and B can reach C, but A can't reach C. Under CP, who still gets answers? (Messages here are never forwarded: a replica reaches only those it has a direct link to.)


## What was found

These claims were written down, with their pass marks, *before* the runs. Settings: the defaults, a cut at tick 300 and a heal at 700, 1000 ticks, seeds 1 to 20. Every claim passed.

- **CP never gave a stale read:** 20 of 20 seeds, with and without a cut.

- **CP refused only where it had to.** It refused requests in 20 of 20 seeds, and only to clients of the two cut-off replicas (20 of 20). During the cut, about 37% of all requests were refused.

- **AP never refused:** 20 of 20, with and without a cut.

- **AP gave stale reads during the cut:** 20 of 20 seeds, with 52 to 85 per run.

- **With the network whole, CP had both C and A:** no stale reads and no refusals in 20 of 20.

- **The cut is what makes AP badly stale.** The median share of stale reads rose from 19% with the network whole to 55% during the cut, and it was higher in 20 of 20 seeds.

- **Consistency costs time:** CP took 27 ticks per request and AP 3, in 20 of 20.

- **Lost writes:** AP lost 11 to 29 writes per run with a cut, and CP lost none (20 of 20). But AP lost about as many with the network whole (18 to 36). At these settings, lost writes come from AP's copying delay, not from the cut.

- **AP converged after the heal** within 6 to 26 ticks (median 8), in 20 of 20.

- **The same seed gives the same run:** two runs of seeds 1 to 3 under each policy were identical in every number.

![Each dot is one seed. Left: the share of reads that were stale while the network was cut. Right: the share of requests refused. AP and CP sit at opposite corners. Drawn with matplotlib from the claim runs (NetLogo 7.0.4).](info/claims-chart.png)


## What the model leaves out

- **It illustrates the theorem; it doesn't prove it.** Gilbert and Lynch's proof covers every possible system. This model shows two common designs.

- **One value only.** Real stores hold many keys, and many give up less than full consistency in clever ways: per key, per session, or by merging data types that never conflict.


## Assumptions

- **No crashes.** Computers here never fail; only links do.

- **Perfect clocks.** Last-writer-wins uses one shared clock. Real clocks drift, and then last-writer-wins can throw away a write that really was newer.

- **Fixed message times.** Every hop takes exactly `link-delay` ticks. Real networks vary, and timeouts must guess.


## Extending the model

- Give each replica a clock that drifts, and count writes lost to a "newer" clock that was wrong.

- Keep both values on a conflict ("siblings") instead of picking one, and let the next writer merge them.

- Let replicas crash and recover, separately from links.

- Use a quorum size other than a majority, and find the reads-plus-writes rule that keeps C.


## NetLogo features

- Messages are turtles that move along links. A message is lost if its link is cut while it travels.

- The `draw a cut` button uses `mouse-down?`, `mouse-xcor` and `mouse-ycor`, plus a segment-crossing test, to find the links under the line.

- The `setup` procedure clears everything except the `response time` plot, so you can compare AP and CP on one plot. `clear plots` empties it.


## Related models

- **The Paxos model** (the same series, second): one decision by ballots and majorities, with faults, dueling proposers, a stable leader, and the FLP result. Paxos is the careful form of this model's CP choice.

- **The Raft model** (the same series, last): a replicated list of plans kept by a leader, with elections, crashes and a cut network.


## Credits and references

**Sources for the model**

- Brewer, E. (2000). Towards robust distributed systems. Keynote, ACM Symposium on Principles of Distributed Computing (PODC). The CAP conjecture.

- Gilbert, S. and Lynch, N. (2002). Brewer's conjecture and the feasibility of consistent, available, partition-tolerant web services. *ACM SIGACT News* 33(2): 51-59. The theorem.

- Abadi, D. (2012). Consistency tradeoffs in modern distributed database system design. *IEEE Computer* 45(2): 37-42. PACELC.

- Attiya, H., Bar-Noy, A. and Dolev, D. (1995). Sharing memory robustly in message-passing systems. *Journal of the ACM* 42(1): 124-142. The two-round majority method used under CP.

- Lamport, L. (1978). Time, clocks, and the ordering of events in a distributed system. *Communications of the ACM* 21(7): 558-565. Logical time, the idea behind version vectors.

**Data**

- None. The model uses no outside data.

**Software**

- Wilensky, U. (1999). *NetLogo*. Center for Connected Learning and Computer-Based Modeling, Northwestern University, Evanston, IL. https://ccl.northwestern.edu/netlogo/

- Logos modeling software, for the picture marked as rendered by it: https://github.com/well-noted/Logos


## Copyright and license

Copyright 2026 Thomas Tuoti.

This model is free software: you can redistribute it and modify it under the terms of the GNU General Public License, version 3 or (at your option) any later version. It is distributed in the hope that it will be useful, but without any warranty.
