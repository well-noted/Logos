"""Put the claim runs' numbers into the Info (src/info-body.md, at the <<RESULTS>> line or in place of the
section written before) from the claims summary in the run records and the H1/H3 files.

    python tools/fill_results.py
"""
import pathlib
import re

here = pathlib.Path(__file__).resolve().parents[1]
RUNS = here.parents[1] / "research" / "heatwave-fires" / "runs"


def main():
    text = (here / "src" / "info-body.md").read_text(encoding="utf-8")
    summary = (RUNS / "claims-summary.txt").read_text(encoding="utf-8")

    def grab(pattern):
        m = re.search(pattern, summary)
        return m.group(1) if m else "?"

    h6 = grab(r"total burned: median (\d+) ha")
    h7 = grab(r"H7 the same starts under 2021 weather: total burned median (\d+) ha")
    ratio = grab(r"paired ratio median ([\d.]+)")
    fa = grab(r"'1941 then 2021' burns a median ([\d.]+)")
    fb = grab(r"'2021 then 1941' burns ([\d.]+)")
    h5 = grab(r"burned (\d+) ha, mapped")
    inside = grab(r"inside the perimeter (\d+) ha")
    block = f"""Every claim was fixed in advance, and each is reported as it came out, pass or fail.

- **The spread code** reproduces the specification's test grids exactly, and the FBP System's published test cases to the last printed digit.
- **North Shore, the 1941 lightning (22 starts, 20 seeds):**
  - under 1941 weather, a median of {h6} ha burned;
  - under 2021 weather, {h7} ha;
  - the median ratio of the two, seed by seed, is {ratio}.
- **Three follow-up checks of that ratio,** fixed in advance after it failed. The claim was a ratio of at least 5. Each check failed:
  - each window's own hottest day as day 0 (North Shore: July 17, 1941 and June 28, 2021): 3979 ha under 1941, 2806 ha under 2021, ratio 0.71;
  - temperatures and rain from the Vancouver airport's daily records: 9966 and 8362 ha, ratio 0.85;
  - NOAA's 20th Century Reanalysis was not tried: it ends in 2015.
- **The splices:** "1941 up to day 0, then 2021" burned {fa} of the full 2021 area, and "2021 then 1941" {fb}.
- **In ERA5's weather for the North Shore,** the days after the 1941 heat were not as wet as the newspapers' coast was: about 1.4 mm of rain over days +2 to +4. The coast's 2021 heat peaked on June 26 to 28, one to three days before day 0, which is set by Lytton's peak (June 29).
- **Lytton 2021, on today's (post-fire) fuels:** {h5} ha burned, only {inside} ha of them inside the mapped perimeter. The fuels inside the perimeter are mostly mapped as ground that no longer burns, so this test can't succeed. It is reported, not tuned.
- **Initial attack (the `suppression?` switch, off in every other run):** it caught at least one fire in every seed under 1941 weather, but it caught every fire under 2021 weather, the opposite of the claim made in advance.

The question the model asks is whether the weather after the heat decides how much burns. In this model, with ERA5's weather, it did, but the other way round from the claim: the 1941 weather burned about two and a half times as much as 2021's from the same starts (the 2021 total is {ratio} of the 1941 total, seed by seed), and handing the fires to 1941's weather after day 0 burned more than 2021's full run did. On the North Shore, ERA5's 1941 fire weather stays above 2021's for five days after day 0, because ERA5's 2021 coast had already cooled by then. With each window's own day 0, or with the airport's temperatures and rain, the gap narrows, but 1941 still burns more. That is a finding about these weather series and about this model, to be checked against the mapped 1941 fires, not a verdict on history."""
    if "<<RESULTS>>" in text:
        text = text.replace("<<RESULTS>>", block)
    (here / "src" / "info-body.md").write_text(text, encoding="utf-8", newline="\n")
    print(block)


if __name__ == "__main__":
    main()
