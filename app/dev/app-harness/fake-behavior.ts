// The Agent behavior library's host commands for the harness: a small catalog and an in-memory state that
// applies and wires like the host does (wire adds a line once; apply stores the settings and includes the library).
type Args = Record<string, any>;

const sl = (name: string, min: number, max: number, def: number, step: number) => ({ name, min, max, default: def, step });
const catalog = {
  paradigms: [
    { id: "random-utility", label: "Random utility (McFadden 1974)", reference: "McFadden, D. (1974). Conditional logit analysis of qualitative choice behavior.",
      description: "Choose among options with probability rising with their utility.", breedOwnVars: ["action"], sliders: [sl("temperature", 0.1, 5, 1, 0.1)] },
    { id: "q-learning", label: "Q-learning (Watkins 1989)", reference: "Watkins, C. (1989). Learning from delayed rewards.",
      description: "Learn the value of each option from the payoff it earned.", breedOwnVars: ["q-values"], sliders: [sl("alpha", 0, 1, 0.1, 0.05), sl("epsilon", 0, 1, 0.1, 0.05)] },
    { id: "imitation", label: "Imitate the best (Nowak and May 1992)", reference: "Nowak, M. and May, R. (1992). Evolutionary games and spatial chaos.",
      description: "Copy the option of the best-off peer.", breedOwnVars: ["last-payoff"], sliders: [] },
  ],
  topologies: [{ id: "moore-radius", label: "Neighbors within a radius", description: "Peers are the agents within a radius.", sliders: [sl("peer-radius", 1, 10, 2, 1)] }],
};

const st = {
  present: false, included: false, settings: { breeds: {} as Record<string, any> },
  wiring: { initIn: [] as string[], decideIn: [] as string[], observeIn: [] as string[], hasSetup: true, hasGo: true },
  requiredSliders: [], observerReporters: [], breeds: ["turtles", "sheep", "wolves"], legacy: false, renamable: [],
  files: ["behavior.toml", "behavior.nls"], names: {} as Record<string, any>, replicate: "", renamed: false,
};
export const behaviorCalls: string[] = [];
(window as any).__behaviorCalls = behaviorCalls;
const view = () => structuredClone(st);

export const behaviorHandlers: Record<string, (a: Args) => unknown> = {
  behavior_catalog: () => structuredClone(catalog),
  behavior_state: () => view(),
  behavior_apply: (a) => {
    behaviorCalls.push("apply");
    behaviorCalls.push(`payoff ${JSON.stringify(Object.values(a.settings.breeds).map((b: any) => b.payoff_reporter))}`);
    st.settings = structuredClone(a.settings); st.present = true; st.included = true;
    for (const b of Object.keys(st.settings.breeds)) st.names[b] = { init: `init-${b}-behavior`, decide: `decide-${b}`, observe: `observe-${b}-outcome`, paradigm: `${b}-paradigm`, action: "action" };
    return view();
  },
  behavior_wire: (a) => {
    behaviorCalls.push(`wire ${a.breed} ${a.place}`);
    const key = a.place === "init" ? "initIn" : a.place === "decide" ? "decideIn" : "observeIn";
    (st.wiring as any)[key].push(a.place === "init" ? "setup" : "go");
    return view();
  },
};
