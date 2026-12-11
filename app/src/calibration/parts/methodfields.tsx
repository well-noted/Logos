import { type Method } from "../logic";
import { METHODS } from "./support";
import { type CalibrationCtx } from "./context";

/** The methods to choose between, and the fields of the one chosen. */
export function MethodFields({ c }: { c: CalibrationCtx }) {
  const { spec, setSpec, set, setMethod, active } = c;
  return (
    <>
      <div class="cal-methods" role="radiogroup" aria-label="Calibration method">
        {METHODS.map((x) => (
          <button role="radio" aria-checked={spec.method.kind === x.kind} class={"cal-method" + (spec.method.kind === x.kind ? " selected" : "")}
            disabled={active} onClick={() => spec.method.kind !== x.kind && set({ method: x.make() })}>
            <strong>{x.title}</strong>
            <span>{x.what}</span>
          </button>
        ))}
      </div>
      <div class="cal-fields">
        {spec.method.kind === "abc-smc" && <>
          <label>Runs per wave<input type="number" min={4} value={spec.method.particles} onChange={(e) => setMethod({ particles: Math.max(4, Number((e.target as HTMLInputElement).value) || 4) })} /></label>
          <label>Waves<input type="number" min={1} value={spec.method.waves} onChange={(e) => setMethod({ waves: Math.max(1, Number((e.target as HTMLInputElement).value) || 1) })} /></label>
          <label title="Each wave keeps the runs within this quantile of the population's distances">Quantile kept<input type="number" min={0.05} max={0.95} step={0.05} value={spec.method.quantile} onChange={(e) => setMethod({ quantile: Number((e.target as HTMLInputElement).value) || 0.5 })} /></label>
        </>}
        {spec.method.kind === "nsga2" && <>
          <label>Population<input type="number" min={4} value={spec.method.population} onChange={(e) => setMethod({ population: Math.max(4, Number((e.target as HTMLInputElement).value) || 4) })} /></label>
          <label>Generations<input type="number" min={1} value={spec.method.generations} onChange={(e) => setMethod({ generations: Math.max(1, Number((e.target as HTMLInputElement).value) || 1) })} /></label>
        </>}
        {spec.method.kind === "gp-ei" && <>
          <label>First runs<input type="number" min={2} value={spec.method.initial} onChange={(e) => setMethod({ initial: Math.max(2, Number((e.target as HTMLInputElement).value) || 2) })} /></label>
          <label>Runs per wave<input type="number" min={1} value={spec.method.batch} onChange={(e) => setMethod({ batch: Math.max(1, Number((e.target as HTMLInputElement).value) || 1) })} /></label>
          <label>Waves<input type="number" min={1} value={spec.method.waves} onChange={(e) => setMethod({ waves: Math.max(1, Number((e.target as HTMLInputElement).value) || 1) })} /></label>
        </>}
        {spec.method.kind === "simulated-annealing" && <>
          <label>Iterations<input type="number" min={1} value={spec.method.iterations} onChange={(e) => setMethod({ iterations: Math.max(1, Number((e.target as HTMLInputElement).value) || 1) })} /></label>
          <label title="On the scale of the distance: a worse setting is accepted with probability exp(−increase / temperature)">Start temperature<input type="number" min={0.001} step={0.1} value={spec.method.initial_temperature} onChange={(e) => setMethod({ initial_temperature: Number((e.target as HTMLInputElement).value) || 1 })} /></label>
          <label title="The temperature is multiplied by this after every run">Cooling rate<input type="number" min={0.5} max={0.999} step={0.01} value={spec.method.cooling_rate} onChange={(e) => setMethod({ cooling_rate: Number((e.target as HTMLInputElement).value) || 0.98 })} /></label>
          <label title="The standard deviation of a step, as a fraction of each parameter's range">Step size<input type="number" min={0.01} max={1} step={0.05} value={spec.method.step_size} onChange={(e) => setMethod({ step_size: Number((e.target as HTMLInputElement).value) || 0.2 })} /></label>
        </>}
        {spec.method.kind === "differential-evolution" && <>
          <label title="At least four">Population<input type="number" min={4} value={spec.method.population} onChange={(e) => setMethod({ population: Math.max(4, Number((e.target as HTMLInputElement).value) || 4) })} /></label>
          <label>Generations<input type="number" min={1} value={spec.method.generations} onChange={(e) => setMethod({ generations: Math.max(1, Number((e.target as HTMLInputElement).value) || 1) })} /></label>
          <label title="Mutation factor, between 0 and 2">Mutation<input type="number" min={0.1} max={2} step={0.1} value={spec.method.f} onChange={(e) => setMethod({ f: Number((e.target as HTMLInputElement).value) || 0.7 })} /></label>
          <label title="The chance that each parameter takes the mutant's value">Crossover<input type="number" min={0} max={1} step={0.05} value={spec.method.cr} onChange={(e) => setMethod({ cr: Number((e.target as HTMLInputElement).value) })} /></label>
        </>}
        {spec.method.kind === "hybrid-evolutionary" && <>
          <label title="Waves of the evolution strategy, restarts included">Generations<input type="number" min={1} value={spec.method.generations} onChange={(e) => setMethod({ generations: Math.max(1, Number((e.target as HTMLInputElement).value) || 1) })} /></label>
          <label title="Restarts with twice the population after a run stops">Restarts<input type="number" min={0} value={spec.method.restarts} onChange={(e) => setMethod({ restarts: Math.max(0, Number((e.target as HTMLInputElement).value) || 0) })} /></label>
          <label title="Settings in the first generation; empty is 4 + 3 ln(parameters)">Population<input type="number" min={4} value={spec.method.population ?? ""} placeholder="auto" onChange={(e) => { const v = Number((e.target as HTMLInputElement).value); setSpec({ ...spec, method: { ...spec.method, population: v >= 4 ? Math.floor(v) : null } as Method }); }} /></label>
          <label title="The first step, as a fraction of each parameter's range">Step size<input type="number" min={0.01} max={1} step={0.05} value={spec.method.sigma} onChange={(e) => setMethod({ sigma: Number((e.target as HTMLInputElement).value) || 0.3 })} /></label>
          <label>Polish<select value={spec.method.local_search} onChange={(e) => setSpec({ ...spec, method: { ...spec.method, local_search: (e.target as HTMLSelectElement).value } as Method })}>
            <option value="nelder-mead">Nelder-Mead</option>
            <option value="solis-wets">Solis-Wets</option>
            <option value="both">Nelder-Mead, then Solis-Wets</option>
            <option value="none">None</option>
          </select></label>
          {spec.method.local_search !== "none" && <label title="Waves of the local search, a few settings each">Polish waves<input type="number" min={1} value={spec.method.polish_waves} onChange={(e) => setMethod({ polish_waves: Math.max(1, Number((e.target as HTMLInputElement).value) || 1) })} /></label>}
        </>}
        {spec.method.kind === "morris-fit" && <>
          <label title="Each is parameters + 1 settings">Trajectories<input type="number" min={1} value={spec.method.trajectories} onChange={(e) => setMethod({ trajectories: Math.max(1, Number((e.target as HTMLInputElement).value) || 1) })} /></label>
          <label title="A parameter is kept when its effect is at least this share of the largest">Keep at least<input type="number" min={0.01} max={1} step={0.05} value={spec.method.keep} onChange={(e) => setMethod({ keep: Number((e.target as HTMLInputElement).value) || 0.1 })} /></label>
          <label>Then fit with<select value={spec.method.then.kind} onChange={(e) => {
            const kind = (e.target as HTMLSelectElement).value;
            const then = METHODS.find((x) => x.kind === kind)?.make();
            if (then) setSpec({ ...spec, method: { ...spec.method, then } as Method });
          }}>
            <option value="differential-evolution">Differential evolution</option>
            <option value="simulated-annealing">Simulated annealing</option>
            <option value="hybrid-evolutionary">Evolution strategy with polish</option>
          </select></label>
        </>}
        {spec.method.kind === "sample" && <>
          <label>Settings in the sample<input type="number" min={10} value={spec.method.settings} onChange={(e) => setMethod({ settings: Math.max(10, Number((e.target as HTMLInputElement).value) || 10) })} /></label>
        </>}
      </div>
    </>
  );
}
