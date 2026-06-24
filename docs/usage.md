# Using the web app

The app lives at <https://mantoine96.github.io/workout-power-to-hr/>.
It is a static page; your workout file is read in the browser and
never uploaded anywhere.

## 1. Set your athlete profile

The profile form takes four numbers:

| Field   | What it is                              | Typical range |
|---------|-----------------------------------------|---------------|
| `FTP`   | Functional threshold power, in watts.   | 150 – 400 W   |
| `FCmax` | Maximum heart rate, in bpm.             | 170 – 210 bpm |
| `FCmin` | Resting / minimum heart rate, in bpm.   | 35 – 70 bpm   |
| `LTHR`  | Lactate threshold heart rate, in bpm.   | 140 – 185 bpm |

The form refuses to save values that violate
`0 < FCmin < LTHR < FCmax` or `FTP > 0`.

The profile is persisted to your browser's `localStorage`. It
survives reloads and is never sent over the network. To use a
different profile (e.g. on a shared machine), clear site data
for the page.

### Picking values

- **`FTP`.** From a recent 20-min test (subtract 5%), ramp test,
  or your training platform's estimate. Re-test seasonally.
- **`FCmax`.** From a recent maximal effort. Age-predicted
  formulas (`220 − age`) have a standard error of ±10–12 bpm
  against measured FCmax — see Tanaka et al. (2001), cited in
  [`model.md`](model.md#tanaka-2001) — so prefer a measured
  value if you have one.
- **`FCmin`.** Your true resting HR, measured first thing in the
  morning before getting out of bed. Not "the lowest number my
  watch ever showed."
- **`LTHR`.** From a 30-min time trial (average HR of the last
  20 min), a lactate test, or your platform's estimate.

The two HR anchors that matter most for the *shape* of the
output are `FCmin` and `LTHR`. Getting them wrong by 5 bpm
shifts every target by a few bpm.

## 2. Upload a workout

The file picker accepts:

- **`.fit`** — the standard FIT structured-workout format
  written by TrainingPeaks, Garmin Connect, intervals.icu, etc.
- **`.zwo`** — Zwift's XML workout format.

The file is parsed in the browser, converted, and rendered into
the results table below. Nothing is uploaded.

## 3. Read the results table

The table lists every step of the workout, original target on
the left, converted HR target on the right.

- **Power steps** are converted to a heart-rate band. The band
  is the outer envelope of the model's confidence interval at
  each end of the power range — see
  [model.md](model.md#why-the-output-is-a-band) for what the
  width means.
- **HR / cadence / open steps** pass through unchanged.
- **Repeats and intensity tags** (warmup / active / rest /
  cooldown / recovery / interval) are preserved as-is.

Steps with an approximate target carry a flag. The two common
cases:

- *"supra-threshold power; HR target approximate."* The step
  asks for more than FTP. The HR-power relationship is no
  longer linear up here — ride to feel, treat the HR number as
  a soft ceiling.
- *"HR target clamped to the [FCmin, FCmax] range."* The
  model's point estimate fell outside your physiological
  bounds. This usually means the profile is wrong (mis-typed
  FTP, FCmax too low) — fix the profile first.

## 4. Download the converted `.fit`

The **Download converted .fit** button encodes the rewritten
workout as a FIT file. The filename is derived from the original
workout name (alphanumerics kept, everything else replaced with
`-`, suffixed with `-hr.fit`).

Importing the resulting file into Garmin Connect (or pushing it
straight to a head unit via Garmin Express / a cable) gives you
the same workout structure, now driven by heart rate.

## Troubleshooting

**"Fix the athlete profile first."** — One of the profile fields
is empty or violates the ordering invariants. Re-check the four
values.

**"Could not parse workout file."** — The file is either not a
recognised FIT/ZWO workout, or it is a *recorded activity*
rather than a structured workout. The tool only converts
authored workouts.

**The band looks too narrow / too wide.** — The band width is
derived from your heart-rate reserve (`FCmax − FCmin`) and the
intensity of the step. A wide reserve produces a wider band at
FTP. If a band seems implausible, the anchors are likely off —
see [model.md](model.md#athlete-anchors).

**The HR target is way off from what I actually see.** — The
model is a population-level approximation, not a per-athlete
calibration. Day-to-day swings of 5–15 bpm are normal. If
*every* session is consistently outside the band in the same
direction, your `LTHR` or `FCmin` is probably off by that much.
