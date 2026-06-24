# The power-to-HR model

This document explains how a power target is turned into a
heart-rate target, why the output is a band rather than a single
number, and where the model stops being trustworthy.

## What the conversion is for

Structured workouts are usually authored against power because
power is the response to your effort — it reacts in seconds, it
doesn't drift, and "240 W" means the same thing on Tuesday as it
does on Sunday.

Heart rate is the *consequence* of that effort, mediated by your
cardiovascular system. It lags, it drifts with heat and fatigue,
and the same wattage produces different HR on different days.

For an indoor session driven by a smart trainer this distinction
doesn't matter — the trainer holds the wattage. For an outdoor
ride on the same workout, or for a head unit that won't pair with
the trainer, you need an HR prescription that approximates the
intended physiological load.

That's the job of this tool: take the author's intent (a power
range) and translate it, *per athlete*, into the HR range that
roughly corresponds.

## Athlete anchors

The model is parameterised by four numbers you provide once:

| Anchor   | Meaning                                |
|----------|----------------------------------------|
| `FTP`    | Functional threshold power, in watts.  |
| `LTHR`   | Lactate threshold heart rate, in bpm.  |
| `FCmin`  | Resting / minimum heart rate, in bpm.  |
| `FCmax`  | Maximum heart rate, in bpm.            |

Required ordering: `0 < FCmin < LTHR < FCmax`, `FTP > 0`. The
profile form refuses to save anything outside that envelope.

## The default model: LTHR-anchored linear

The recommended (and default) model is a straight line through
the heart-rate reserve, anchored so that `HR(FTP) = LTHR`:

```text
HR(W) = FCmin + (LTHR − FCmin) · (W / FTP)
```

This is the Karvonen heart-rate-reserve (HRR) formulation
[[Karvonen 1957]](#karvonen-1957) with the free coefficient `k`
fixed by a single physiologically meaningful constraint — at
threshold power, HR should equal threshold HR. That removes the
user-tuneable `k` that the literature treats as an unknown to
calibrate, and replaces it with two numbers the athlete usually
already has.

The "use HRR, not raw `%FCmax`" choice is not just convention:
Swain & Leutholtz showed that `%HRR` tracks `%VO2 reserve` (the
actual physiological load) almost 1:1, while `%FCmax` does not
[[Swain & Leutholtz 1997]](#swain-leutholtz-1997). For a model
that's supposed to approximate the cardiovascular *cost* of a
power target, HRR is the right axis.

The `LTHR` and `FTP` anchors come from the Allen & Coggan power
framework [[Allen & Coggan 2019]](#allen-coggan-2019), which is
the de-facto standard for structured cycling workouts and the
language those workouts are authored in.

Below FTP the line is a reasonable proxy for the steady-state HR
response in trained cyclists. Above FTP the assumption breaks
(see [Where the model fails](#where-the-model-fails)).

## Why the output is a band

A single number would be wrong: even if the model were perfect,
HR is not a deterministic function of power on any given day.
The output band attempts to capture *how* uncertain the point
estimate is at each intensity.

The half-width of the band, in bpm, is:

```text
floor       = max(3, 0.04 · HRR · min(W/FTP, 1))
extra_supra = max(2, 0.03 · HRR)        # only above FTP
half_width  = floor + (W > FTP ? extra_supra : 0)
```

where `HRR = FCmax − FCmin` is the heart-rate reserve.

The two terms model the two dominant unmodeled error sources:

1. **Floor (≥ 3 bpm).** Irreducible day-to-day variability,
   cardiac drift over a long step, sensor noise. Day-to-day HR
   at a fixed submaximal load typically varies by 3–6 bpm even
   in well-rested, well-hydrated subjects
   [[Achten & Jeukendrup 2003]](#achten-jeukendrup-2003).
   Present even at rest, so the band never collapses to a point.
2. **Anchor uncertainty.** Field-measured `LTHR` is itself
   uncertain by several bpm — typical protocol error in a
   30-min TT–derived value is in the 3–7 bpm range
   [[Friel 2009]](#friel-2009). A 5 bpm error in `LTHR`
   propagates through the linear model with slope
   `dHR/dLTHR = W/FTP`, so it contributes nothing at zero watts
   and up to ~5 bpm at FTP. Encoded as `0.04 · HRR · min(W/FTP, 1)`,
   this is roughly ±5–6 bpm at FTP for a typical HRR ≈ 140.

Above FTP, the linear model *itself* is wrong (not just noisy),
so an additional ≈ 3–4 bpm of slop is added on top.

The band widens with intensity. At a 25% FTP recovery step it is
about ±3 bpm; at FTP it is ±5–6 bpm; above FTP it is closer to
±9 bpm.

## Per-step output

For a step authored as a power range `[W_lo, W_hi]`:

- both ends are evaluated through the model, producing two HR
  point estimates with their own bands;
- the converted step's HR range is the **outer envelope** of the
  two bands — `low = min(low_lo, low_hi)`,
  `high = max(high_lo, high_hi)`;
- if either end is in the unreliable region (above FTP) or had
  its point estimate clamped to `[FCmin, FCmax]`, the step is
  flagged in the report with a human-readable reason.

The band edges *touching* `FCmin` or `FCmax` is structurally
normal at the extremes of the power range and does not, on its
own, flag the step. Only the **point estimate** crossing the
physiological bounds counts as a clamp.

## Where the model fails

The map is most useful in the 30%–100% FTP range. Outside that:

- **Above FTP.** Heart rate saturates near `FCmax` while power
  keeps climbing — the relationship is no longer linear and the
  per-day variability dominates. The tool will still produce a
  number (clamped to `FCmax` if it has to), but flags the step
  as approximate. Treat these as "ride hard"; the HR target is
  guidance, not a setpoint.
- **Very low power.** The model produces `≈ FCmin` at zero
  watts, which is right in principle but useless in practice —
  active recovery sits well above resting HR. The band's
  `floor = 3 bpm` keeps the target from being absurdly tight
  here, but the prescription is still a lower bound, not a
  steady-state prediction.
- **Cardiac drift.** Long steady steps in the heat drift HR up
  by 5–10 bpm over 30–60 min at constant power, driven by
  declining stroke volume as plasma volume falls
  [[Coyle & González-Alonso 2001]](#coyle-gonzalez-alonso-2001).
  The model is steady-state; it does not predict drift. Use the
  band's upper edge as your ceiling for long steps.
- **Not your day.** Sleep, fuelling, heat, illness all shift the
  power-HR curve by 5–15 bpm
  [[Achten & Jeukendrup 2003]](#achten-jeukendrup-2003). The
  band absorbs some of this; if you're consistently outside it
  on a given day, ride to RPE.

## The other model: raw Karvonen `k`

`RawKarvonenK` keeps the textbook Karvonen form with a free
coefficient:

```text
HR(W) = FCmin + (FCmax − FCmin) · (W / FTP) · k
```

When `k` is left at its default, it is derived so the line
passes through `(FTP, LTHR)` — i.e., the two models are
numerically identical. Override `k` to calibrate against your
own data (e.g., a ramp test with simultaneous HR and power), or
to compare alternative parameterisations from the literature.

This model exists for experimentation; the anchored linear model
is the recommended default and what the web UI uses.

## References

The choices above lean on a handful of well-cited primary
sources and one practitioner reference. None of them describe
*this* tool's mapping; they justify the building blocks.

<a id="karvonen-1957"></a>
**Karvonen, Kentala & Mustala (1957)** — *The effects of
training on heart rate; a longitudinal study.* Ann Med Exp Biol
Fenn 35(3):307–315. The original heart-rate-reserve paper. Source
of the `HR = FCmin + k · (FCmax − FCmin)` form the anchored
model specialises.

<a id="swain-leutholtz-1997"></a>
**Swain & Leutholtz (1997)** — *Heart rate reserve is equivalent
to %VO2 reserve, not to %VO2max.* Med Sci Sports Exerc
29(3):410–414. <https://doi.org/10.1097/00005768-199703000-00018>.
The empirical case for using HRR rather than `%FCmax` when
mapping HR to a metabolic-load axis.

<a id="tanaka-2001"></a>
**Tanaka, Monahan & Seals (2001)** — *Age-predicted maximal
heart rate revisited.* J Am Coll Cardiol 37(1):153–156.
<https://doi.org/10.1016/S0735-1097(00)01054-8>. Why `220 − age`
has an SEE of ±10–12 bpm and should not be used as an `FCmax`
input. Proposes `208 − 0.7·age` as a slightly better population
estimator, but ultimately argues for measured `FCmax`.

<a id="coyle-gonzalez-alonso-2001"></a>
**Coyle & González-Alonso (2001)** — *Cardiovascular drift
during prolonged exercise: new perspectives.* Exerc Sport Sci
Rev 29(2):88–92. The reference for HR drift at constant power
during long steady efforts.

<a id="achten-jeukendrup-2003"></a>
**Achten & Jeukendrup (2003)** — *Heart rate monitoring:
applications and limitations.* Sports Med 33(7):517–538.
<https://doi.org/10.2165/00007256-200333070-00004>. Survey of
the day-to-day and within-day sources of HR variability — heat,
hydration, sleep, caffeine — and the bpm magnitudes attributable
to each.

<a id="allen-coggan-2019"></a>
**Allen, Coggan & McGregor (2019)** — *Training and Racing with
a Power Meter*, 3rd ed. VeloPress. The standard reference for
FTP, the 20-min test (`FTP ≈ 0.95 · avg-20min-power`), and the
power-zone framework workouts are authored against.

<a id="friel-2009"></a>
**Friel (2009)** — *The Cyclist's Training Bible*, 4th ed.
VeloPress. Source of the field LTHR protocol used in
[`usage.md`](usage.md): 30-min solo TT, take the average HR of
the last 20 min.
