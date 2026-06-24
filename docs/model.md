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

This is the Karvonen heart-rate-reserve formulation with the
free coefficient `k` fixed by a single physiologically meaningful
constraint — at threshold power, HR should equal threshold HR.
That removes the user-tuneable `k` that the literature treats as
an unknown to calibrate, and replaces it with two numbers the
athlete usually already has.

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
   cardiac drift over a long step, sensor noise. Present even at
   rest, so the band never collapses to a point.
2. **Anchor uncertainty.** A 5 bpm error in `LTHR` propagates
   through the linear model with slope `dHR/dLTHR = W/FTP`, so it
   contributes nothing at zero watts and up to ~5 bpm at FTP.
   Encoded as `0.04 · HRR · min(W/FTP, 1)`, this is roughly
   ±5–6 bpm at FTP for a typical HRR ≈ 140.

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
- **Cardiac drift.** Long steady steps in the heat drift up
  several bpm over the step. The model is steady-state; it does
  not predict drift. Use the band's upper edge as your ceiling.
- **Not your day.** Sleep, fuelling, heat, illness all shift the
  power-HR curve by 5–15 bpm. The band absorbs some of this; if
  you're consistently outside it on a given day, ride to RPE.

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
