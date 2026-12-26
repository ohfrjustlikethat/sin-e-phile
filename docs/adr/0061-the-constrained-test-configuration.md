# 0061 — The constrained test configuration: a Job Object on this machine, and what measures each budget

- **Status:** Accepted 2026-12-25 (ADR-0040: a default taken, reversible; listed in the next report, with the question
  of real Tier 0 hardware put to the author without waiting on it).
- **Date:** 2026-12-25
- **Phase:** 22
- **Amends:** nothing in `SPEC.md`. Serves §2.3 ("enforced against Tier 0") and Phase 22's deliverable "tested on
  real constrained hardware or a hard-constrained VM — 4 GB RAM, 2 cores, no hardware decode".

## Context

Phase 22's E1 asks that every budget in §2.3 be met "on the constrained test configuration", and §15 names it: real
constrained hardware or a hard-constrained VM with 4 GB of RAM, two cores and no hardware decode. The development
machine is a 24-thread, 32 GB PC with a discrete GPU, running Windows 11 Home. Home has no Hyper-V and no Windows
Sandbox, so the obvious VM is not available; installing a third-party hypervisor is software on the author's PC, and
a VM image of Windows is a licence and a 20 GB download. The author has not said whether they own a Tier 0 machine.

Two facts shaped the decision:

- **The app could not have known.** `tiers::detect` read the whole machine (sysinfo, DXGI). Inside any limit it would
  still have classed itself Tier 2 and switched on Tier 2's features, so a "constrained" run would have measured the
  wrong app.
- **The player always asked for hardware decode** (`hwdec=auto-safe`), whatever the probe said.

## Decision

1. **The constrained test configuration is a Windows Job Object on the development machine**, made by
   `tools/tier0/launch.py` (standard-library Python through ctypes, ADR-0012): the launcher puts itself in a job and
   starts the program inside it, so the program and everything it starts (WebView2's processes, FFmpeg, mpv's
   threads) share the limits. Defaults, from §15: **4 GB for the whole job, the first 2 CPUs, hardware decode off.**
   `--slow N` adds a hard cap of N% on each CPU, for a Tier 0 machine whose cores are older than these. Closing the
   job kills the tree, so no constrained process outlives a measurement.
2. **The app honours what it is allowed, not what the machine has.** `tiers::detect` caps memory by the job's limit
   and cores by the process's CPU affinity (`tiers::within`); `SINEPHILE_HARDWARE_DECODE=off` (release builds too)
   reports no hardware decode; the player's `hwdec` follows the profile. Inside the job the app classes itself Tier 0
   ("memory 4096 MB, 2 physical / 2 logical cores, hardware decode false, tier Modest", `cargo run -p sinephile-tiers
   --example detect` under the launcher), and would on a real 4 GB, two-core machine, or in any container that caps it.
3. **What measures each budget** (the before and after numbers go to `docs/PERFORMANCE.md` and `docs/eval-results.md`
   with their commands, unconstrained and constrained):

   | §2.3 budget | Measured by |
   |---|---|
   | Cold start to interactive Home, < 4.0 s (< 2.0 s Tier 2) | the release build's own timing from process start to the frontend's first interactive Home, logged by the app (22.1) |
   | Search keystroke to results, < 80 ms p95 incl. query embedding | `eval search` (backend, embedding included) and the page's render after the result, in the built app (22.1) |
   | Play to first frame, local, < 500 ms | the player's own report of the first frame after the play command, on a library file (22.1) |
   | Play to first frame, healthy swarm, < 8 s | Phase 7's swarm measurement, on a public-domain test torrent (22.1) |
   | Idle RAM, < 250 MB | private working set summed over the whole process tree, WebView2 included (ADR-0044, E3), release build, after launch settles |
   | Home scroll, 60 fps | `npm run audit:ui` and `tools/uiaudit/home.mjs` (4x CPU throttle), and the real window under the job |
   | Installed size, < 120 MB | the installer's and the installed folder's size, optional models excluded |

## What it cannot do

- **Take memory from Windows.** A real 4 GB machine's own Windows uses about half of it; the job caps only the app's
  tree at 4 GB. The memory budget (250 MB idle) is far below either line, and E2 (no growth over four hours) does not
  depend on the cap, but paging under real pressure is not reproduced.
- **Slow the disk or the GPU's composition.** A Tier 0 machine's disk may be an eMMC or a hard disk; cold start on it
  is slower than here. `--slow` covers the CPU only.

So the configuration is necessary, not sufficient: E5 ("genuinely good, verified by the manual test plan") is asked
of the author, on real Tier 0 hardware if they have it.

## Consequences

- Every Phase 22 measurement is taken twice: unconstrained (Tier 2) and inside the job (Tier 0).
- Tier detection is now honest inside containers and sandboxes as well as on the test configuration.
- The release build honours one environment switch (`SINEPHILE_HARDWARE_DECODE=off`); it only ever turns a feature
  off, and is documented here and in `tools/tier0/launch.py`.
