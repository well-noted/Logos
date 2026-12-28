# Working with multilayer networks

A guide to the `multiplex` extension: what a layer is in Logos, how to build a layered network and read it, what it can do that plain NetLogo links cannot, and where it stops.

The code on this page runs on the native engine, and a test (`crates/logos-engine-native/tests/multilayer_guide.rs`) reads the two code blocks out of this file, runs them, and fails if a printed answer differs from the one shown. If you change a block, change the answers beside it.

## What a multilayer network is here

A multilayer network keeps one set of nodes and several kinds of tie between them, each kind in its own layer. Two households can be kin, trade grain, and lend tools; that is one pair of nodes in three layers, not three pairs. The literature calls a network of this shape *multiplex* when every layer has the same nodes, which is the case this extension handles, and the extension keeps that name.

In Logos the pieces map onto NetLogo's own, with nothing new to learn at the bottom:

| Idea | In a model |
| :--- | :--- |
| Node | A turtle in the set you give to `multiplex:set-context` |
| Layer | A link breed, named by the breed's plural name |
| Edge | A link of that breed, with its two ends both in the node set |
| Weight | A link variable (`weight` unless you name another) |
| Group of layers | A layer attribute you set, such as `kind = "exchange"` |

The extension does not own the network. Your model creates and kills links as it always has; every primitive reads the links as they are when it runs. A removal is the one place the extension writes, and it writes through the same links.

Turn it on with `extensions [ multiplex ]`. The complete list of primitives, with their arguments and the arithmetic behind each, is [multiplex/primitives.toml](../multiplex/primitives.toml).

## Build one

Six households, three layers. Kin ties are undirected; gifts and loans are directed from giver to receiver; each tie carries a weight.

```netlogo
extensions [ multiplex ]

undirected-link-breed [ kin-ties kin-tie ]
directed-link-breed   [ gifts gift ]
directed-link-breed   [ loans loan ]

links-own [ weight ]

to setup
  clear-all
  create-turtles 6
  ask turtle 0 [
    create-kin-tie-with turtle 1 [ set weight 1 ]
    create-gift-to turtle 1 [ set weight 3 ]
    create-gift-to turtle 3 [ set weight 1 ]
  ]
  ask turtle 1 [
    create-kin-tie-with turtle 2 [ set weight 1 ]
    create-gift-to turtle 2 [ set weight 2 ]
    create-loan-to turtle 3 [ set weight 4 ]
  ]
  ask turtle 2 [
    create-kin-tie-with turtle 3 [ set weight 1 ]
    create-loan-to turtle 5 [ set weight 1 ]
  ]
  ask turtle 3 [
    create-kin-tie-with turtle 4 [ set weight 1 ]
    create-loan-to turtle 1 [ set weight 2 ]
  ]
  ask turtle 4 [ create-gift-to turtle 5 [ set weight 5 ] ]

  multiplex:set-context turtles [ "kin-ties" "gifts" "loans" ]
  multiplex:set-layer-attributes "kin-ties" [ [ "kind" "relation" ] ]
  multiplex:set-layer-attributes "gifts"    [ [ "kind" "exchange" ] ]
  multiplex:set-layer-attributes "loans"    [ [ "kind" "exchange" ] ]
end
```

Three things to notice.

- **`multiplex:set-context` names the nodes and the layers once.** It also takes the network as it is as the *reference*, which the interconnectedness measures compare against. Setting a context again clears the attributes, the removal marks, and the snapshots.
- **Layers are named by the breed's plural,** `"kin-ties"`, not the singular `kin-tie`. A name matches whatever its case. `links` is not a layer.
- **Attributes are strings in pairs.** They are how you say "all the exchange layers" without listing them.

An edge list can build the same thing: `multiplex:import-edgelist` reads the muxViz extended format (`nodeFrom layerFrom nodeTo layerTo weight`, one link per line) and `multiplex:export-edgelist` writes it. See the primitives file for what each does with repeated rows and links from a node to itself.

## Inspect it

Run `setup`, then ask. Each line of the next block is a reporter, with the answer after `;; =>`.

```netlogo
multiplex:layers                                   ;; => ["kin-ties" "gifts" "loans"]
multiplex:groups "kind"                            ;; => ["exchange" "relation"]
multiplex:layers-where "kind" "exchange"           ;; => ["gifts" "loans"]
[ multiplex:degree "any" ] of turtle 1             ;; => 6
[ multiplex:layer-count "any" ] of turtle 1        ;; => 3
[ multiplex:strength "gifts" "out" ] of turtle 0   ;; => 4
[ multiplex:participation "any" ] of turtle 0      ;; => 0.667
multiplex:pair-overlap turtle 0 turtle 1           ;; => 2
multiplex:layer-overlap "kin-ties" "gifts"         ;; => 0.333
multiplex:edge-overlap                             ;; => 0.25
multiplex:interconnectedness                       ;; => 0.667
```

Reading them:

- **`degree`** is the node's links summed over the layers (turtle 1 has two kin ties, one gift in, one gift out, one loan out, and one loan in: 6). **`layer-count`** is how many layers it has any link in. The first is the *overlapping degree*, the second the node's reach across layers.
- **`strength`** sums the weights of the node's links in one layer, in the direction given (`"in"`, `"out"` or `"any"`). A weight that is not a number is an error, and a breed without the weight variable counts every link as 1.
- **`participation`** is 1 when a node's links spread evenly over the layers and 0 when they all sit in one. Turtle 0 has one kin tie, two gifts, and no loans, which gives 2/3.
- **`layer-overlap`** is the Jaccard overlap of two layers' linked pairs; **`edge-overlap`** is the share of linked pairs that appear in more than one layer. A pair joined by a loan each way is one pair.
- **`interconnectedness`** is the sum over nodes of k(k − 1), where k is the number of layers the node is active in, divided by N·L·(L − 1). It is 0 when no node is in two layers and 1 when every node is in every layer. Here it is 24 / 36.

Every reporter only answers. None changes the model, so a monitor or plot pen can ask one as often as it likes. The single exception, a robustness curve with `"random"` targeting, draws from the model's random number generator, as `random` does, and so changes a seeded run.

## Break it and watch what follows

Removal is where a layered view earns its keep. `multiplex:remove-nodes`, `multiplex:remove-layers`, and `multiplex:remove-group` delete links from the model and mark the parts removed; no turtle dies. What happens to the *other* nodes depends on the cascade:

| Cascade | After a removal |
| :--- | :--- |
| `"none"` | Only the removed parts go; every other node keeps its copies from the reference |
| `"activity"` (default) | A node left with no links in a layer is inactive there |
| `"flow"` | As `activity`, and a node that has lost every source of a resource stops passing it on; reads the layer attributes `resource` and `role` |

Snapshot first, so you can try each. This block continues from the one above, in order.

```netlogo
multiplex:snapshot "intact"
multiplex:remove-nodes turtle-set turtle 1
multiplex:last-removed                             ;; => 6
multiplex:relative-interconnectedness              ;; => 0.333
multiplex:restore "intact"
multiplex:set-cascade "none"
multiplex:remove-nodes turtle-set turtle 1
multiplex:relative-interconnectedness              ;; => 0.75
multiplex:restore "intact"
multiplex:set-cascade "activity"
multiplex:remove-group "kind" "exchange"
multiplex:last-removed                             ;; => 7
multiplex:restore "intact"
multiplex:rank-nodes "layer-count"                 ;; => [(turtle 1) (turtle 2) (turtle 3) (turtle 0) (turtle 4) (turtle 5)]
multiplex:robustness-curve "nodes" "layer-count" [ 0 0.5 ] 1  ;; => [[0 1 0] [0.5 0 0]]
```

Removing household 1 under `activity` costs two thirds of the interconnectedness, because households 0, 2, and 3 each lose a layer whose only link ran through it. Under `none` it costs a quarter, since only household 1's own copies disappear. The difference between 0.333 and 0.75 is the cascade, not the network. Removing the whole `exchange` group takes seven links and leaves only the kin layer. The curve removes the three best-ranked nodes at the 0.5 step and leaves nobody in two layers, so its mean is 0.

`multiplex:rank-nodes` lists the nodes not yet removed, best target first, ties by smallest `who`; the criterion can be `"out-strength"`, `"in-strength"`, `"total-strength"`, `"layer-count"`, `"degree"`, `"participation"`, `"interconnectedness-loss"`, or your own list of turtles. `multiplex:robustness-curve` runs a whole removal experiment on a private copy of the network and reports `[fraction mean sd]` per step, so a plot can draw Baggio-style curves without touching the model's own links. With `"random"` targeting it shuffles the units once per run; `runs` is a whole number up to 1,000,000.

## How it compares with plain NetLogo

NetLogo already has link breeds, `my-in-links`, `link-neighbors`, and the like, and for one layer at a time they are all you need. Layers on their own are an old idiom: one breed per kind of tie.

What the extension adds is everything that spans breeds:

| Question | Plain NetLogo | With `multiplex` |
| :--- | :--- | :--- |
| Which layers is a node in? | A loop over breeds, written by hand | `multiplex:layer-count` |
| How alike are two layers? | Build the two sets of pairs, intersect them | `multiplex:layer-overlap` |
| Do the same people appear in the busy layers? | Write the rank correlation, with its ties rule | `multiplex:layer-correlation`, with the ties rule named |
| What does losing a node or a kind of tie cost? | A removal routine and a bookkeeping scheme for what counts as active | A removal, a cascade, and a single measure |
| What does a robustness curve look like? | Copy the world or undo your own kills | `multiplex:robustness-curve` on a private copy |
| Does the answer depend on the order you looped in? | It can, in the last digits of a sum | No: nodes go in `who` order, layers in context order, links in link order |

The extension is not magic and not required. If your model has two layers and you want the degree of one node, `count my-links` is the right tool and the extension is overhead. It earns its place when you ask the same cross-layer question at many nodes, on many ticks, or on a private copy.

Two relations to the rest of NetLogo's network tooling. The `nw` extension answers per-layer questions (paths, centralities, components of one breed); `multiplex` does not repeat them, and the two read the same links. And because every measure is specified in the primitives file with its order of arithmetic written down, two implementations of it can be held to the same bits.

## Limits

- **Native engine only, for now.** The primitives run on Logos's native engine. The primitives file marks the NetLogo Java extension as planned, so a model that says `extensions [ multiplex ]` will not compile in stock NetLogo 7.0.4. A plain-NetLogo subset of the measures exists for models that must open there; whether a given measure has one is the `plain` key of its entry in the primitives file, and the removal and curve primitives are not all in it.
- **Same nodes in every layer.** A layer cannot have its own node set. A node a layer does not use is simply without links there.
- **Layers are link breeds, so NetLogo's rules hold.** One link of a breed between two turtles in one direction, so a repeated edge-list row adds its weight to the link already there; a link from a node to itself cannot be made, though an imported edge list can hold one, and the extension counts it and reports it in `multiplex:import-report`.
- **The context is fixed when you set it.** A turtle made later is not a node. A node that dies stays a node, without links. N and L in the measures never change; a removed node stays in the count, marked.
- **No interlayer links of its own.** The measures treat the tie between a node's copies in two layers as implicit, one node in several layers, as the interconnectedness formula assumes. A model that needs distinct interlayer edges with their own weights has to keep them as links of its own.
- **Whole-network measures have not been timed for this page.** `multiplex:components` and a robustness curve look at every link; on a large network, measure before you put one in a per-tick monitor.
- **Weights must be numbers.** A non-numeric weight is an error, and `multiplex:weighted-participation` is meant for weights that are not negative.

## See also

- [multiplex/primitives.toml](../multiplex/primitives.toml): every primitive, its arguments, its arithmetic, and what each implementation has done.
- [corpus/multiplex/README.md](../corpus/multiplex/README.md): the test network and the recorded curves the extension is held to, bit for bit.
