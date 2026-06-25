//! Visual step editor for a workout `Spec`.
//!
//! Backed by a single `RwSignal<Vec<SpecStep>>` (the root list). Mutations are
//! path-based — each rendered row carries a `Vec<usize>` path into the tree,
//! which the per-field handlers use with [`update_at`] / [`remove_at`] /
//! [`move_at`] / [`insert_into`] to write back. Repeat blocks render their
//! children indented inside the same row.

use leptos::prelude::*;
use leptos::view;
use wasm_bindgen::JsCast;
use web_sys::{HtmlInputElement, HtmlSelectElement};

use workout_core::build::SpecStep;

/// Walk to the parent list at `parent_path`, returning a mutable handle.
fn list_mut<'a>(
    steps: &'a mut Vec<SpecStep>,
    parent: &[usize],
) -> Option<&'a mut Vec<SpecStep>> {
    let mut current: &mut Vec<SpecStep> = steps;
    for &idx in parent {
        match current.get_mut(idx)? {
            SpecStep::Repeat { children, .. } => current = children,
            _ => return None,
        }
    }
    Some(current)
}

fn list_at<'a>(steps: &'a [SpecStep], parent: &[usize]) -> Option<&'a [SpecStep]> {
    let mut current: &[SpecStep] = steps;
    for &idx in parent {
        match current.get(idx)? {
            SpecStep::Repeat { children, .. } => current = children,
            _ => return None,
        }
    }
    Some(current)
}

fn at<'a>(steps: &'a [SpecStep], path: &[usize]) -> Option<&'a SpecStep> {
    let (last, rest) = path.split_last()?;
    let mut current: &[SpecStep] = steps;
    for &idx in rest {
        match current.get(idx)? {
            SpecStep::Repeat { children, .. } => current = children,
            _ => return None,
        }
    }
    current.get(*last)
}

fn at_mut<'a>(steps: &'a mut Vec<SpecStep>, path: &[usize]) -> Option<&'a mut SpecStep> {
    let (last, rest) = path.split_last()?;
    list_mut(steps, rest)?.get_mut(*last)
}

pub fn update_at(
    sig: RwSignal<Vec<SpecStep>>,
    path: Vec<usize>,
    f: impl FnOnce(&mut SpecStep),
) {
    sig.update(|steps| {
        if let Some(step) = at_mut(steps, &path) {
            f(step);
        }
    });
}

pub fn remove_at(sig: RwSignal<Vec<SpecStep>>, path: Vec<usize>) {
    sig.update(|steps| {
        let Some((last, rest)) = path.split_last() else {
            return;
        };
        if let Some(list) = list_mut(steps, rest) {
            if *last < list.len() {
                list.remove(*last);
            }
        }
    });
}

/// Swap the step at `path` with its neighbour `delta` positions away
/// (typically ±1). No-op if either index would fall outside the list.
pub fn move_at(sig: RwSignal<Vec<SpecStep>>, path: Vec<usize>, delta: i32) {
    sig.update(|steps| {
        let Some((&last, rest)) = path.split_last() else {
            return;
        };
        if let Some(list) = list_mut(steps, rest) {
            let new_idx = last as i32 + delta;
            if new_idx < 0 {
                return;
            }
            let new_idx = new_idx as usize;
            if last < list.len() && new_idx < list.len() {
                list.swap(last, new_idx);
            }
        }
    });
}

/// Pop the step at `path` and push it as the *last* child of its preceding
/// sibling, which must be a [`SpecStep::Repeat`].
pub fn fold_into_prev(sig: RwSignal<Vec<SpecStep>>, path: Vec<usize>) {
    sig.update(|steps| {
        let Some((&last, rest)) = path.split_last() else {
            return;
        };
        if last == 0 {
            return;
        }
        let Some(list) = list_mut(steps, rest) else {
            return;
        };
        if last >= list.len() {
            return;
        }
        let prev_idx = last - 1;
        if !matches!(list.get(prev_idx), Some(SpecStep::Repeat { .. })) {
            return;
        }
        let me = list.remove(last);
        if let Some(SpecStep::Repeat { children, .. }) = list.get_mut(prev_idx) {
            children.push(me);
        }
    });
}

/// Pop the step at `path` and insert it as the *first* child of its following
/// sibling, which must be a [`SpecStep::Repeat`].
pub fn fold_into_next(sig: RwSignal<Vec<SpecStep>>, path: Vec<usize>) {
    sig.update(|steps| {
        let Some((&last, rest)) = path.split_last() else {
            return;
        };
        let Some(list) = list_mut(steps, rest) else {
            return;
        };
        let next_idx = last + 1;
        if next_idx >= list.len() {
            return;
        }
        if !matches!(list.get(next_idx), Some(SpecStep::Repeat { .. })) {
            return;
        }
        let me = list.remove(last);
        // The following Repeat's index shifted left by 1 after the removal.
        if let Some(SpecStep::Repeat { children, .. }) = list.get_mut(next_idx - 1) {
            children.insert(0, me);
        }
    });
}

pub fn insert_into(sig: RwSignal<Vec<SpecStep>>, parent: Vec<usize>, step: SpecStep) {
    sig.update(|steps| {
        if let Some(list) = list_mut(steps, &parent) {
            list.push(step);
        }
    });
}

/// Default starter values for each step kind.
fn default_warmup() -> SpecStep {
    SpecStep::Warmup {
        duration: "10min".into(),
        from: "50%".into(),
        to: "70%".into(),
    }
}

fn default_steady() -> SpecStep {
    SpecStep::Steady {
        duration: "1min".into(),
        power: "75%".into(),
        intensity: Some("active".into()),
        name: None,
    }
}

fn default_cooldown() -> SpecStep {
    SpecStep::Cooldown {
        duration: "10min".into(),
        from: "60%".into(),
        to: "40%".into(),
    }
}

fn default_repeat() -> SpecStep {
    SpecStep::Repeat {
        times: 3,
        children: Vec::new(),
    }
}

/// Editor entry point. Renders the root step list plus its add-step toolbar.
#[component]
pub fn StepListEditor(steps: RwSignal<Vec<SpecStep>>) -> impl IntoView {
    view! {
        <div class="step-editor">
            {render_step_list(steps, Vec::new())}
        </div>
    }
}

fn render_step_list(steps: RwSignal<Vec<SpecStep>>, parent_path: Vec<usize>) -> AnyView {
    // The closure reads the *length* at parent_path so it re-runs when steps
    // are added or removed. Within each row we use signal reads in the
    // per-field closures, so editing a field only updates that field.
    let parent_for_len = parent_path.clone();
    let parent_for_rows = parent_path.clone();
    let parent_for_toolbar = parent_path.clone();

    view! {
        <ul class="step-list">
            {move || {
                let parent = parent_for_len.clone();
                let len = steps.with(|s| {
                    // Re-walk the tree to find the list at parent_path.
                    let mut current: &Vec<SpecStep> = s;
                    for &idx in &parent {
                        match current.get(idx) {
                            Some(SpecStep::Repeat { children, .. }) => current = children,
                            _ => return 0,
                        }
                    }
                    current.len()
                });
                let parent = parent_for_rows.clone();
                (0..len)
                    .map(|i| {
                        let mut path = parent.clone();
                        path.push(i);
                        render_step_row(steps, path)
                    })
                    .collect::<Vec<_>>()
            }}
        </ul>
        {render_add_toolbar(steps, parent_for_toolbar)}
    }
    .into_any()
}

fn render_step_row(steps: RwSignal<Vec<SpecStep>>, path: Vec<usize>) -> AnyView {
    let path_for_kind = path.clone();
    let kind = steps.with_untracked(|s| at(s, &path_for_kind).map(step_kind_str));

    match kind.as_deref() {
        Some("warmup") => render_warmup_row(steps, path),
        Some("steady") => render_steady_row(steps, path),
        Some("cooldown") => render_cooldown_row(steps, path),
        Some("repeat") => render_repeat_row(steps, path),
        _ => view! { <li class="step-row missing">"missing step"</li> }.into_any(),
    }
}

fn step_kind_str(s: &SpecStep) -> String {
    match s {
        SpecStep::Warmup { .. } => "warmup".into(),
        SpecStep::Steady { .. } => "steady".into(),
        SpecStep::Cooldown { .. } => "cooldown".into(),
        SpecStep::Repeat { .. } => "repeat".into(),
    }
}

fn render_warmup_row(steps: RwSignal<Vec<SpecStep>>, path: Vec<usize>) -> AnyView {
    let indent = path.len() > 1;
    view! {
        <li class="step-row" class:indent=indent>
            <span class="step-kind">"Warmup"</span>
            <div class="step-fields">
                {text_field(
                    "duration",
                    "10min",
                    read_string(steps, path.clone(), |s| match s {
                        SpecStep::Warmup { duration, .. } => duration.clone(),
                        _ => String::new(),
                    }),
                    write_string(steps, path.clone(), |s, v| {
                        if let SpecStep::Warmup { duration, .. } = s { *duration = v; }
                    }),
                )}
                {text_field(
                    "from",
                    "50%",
                    read_string(steps, path.clone(), |s| match s {
                        SpecStep::Warmup { from, .. } => from.clone(),
                        _ => String::new(),
                    }),
                    write_string(steps, path.clone(), |s, v| {
                        if let SpecStep::Warmup { from, .. } = s { *from = v; }
                    }),
                )}
                {text_field(
                    "to",
                    "70%",
                    read_string(steps, path.clone(), |s| match s {
                        SpecStep::Warmup { to, .. } => to.clone(),
                        _ => String::new(),
                    }),
                    write_string(steps, path.clone(), |s, v| {
                        if let SpecStep::Warmup { to, .. } = s { *to = v; }
                    }),
                )}
            </div>
            {row_controls(steps, path)}
        </li>
    }
    .into_any()
}

fn render_cooldown_row(steps: RwSignal<Vec<SpecStep>>, path: Vec<usize>) -> AnyView {
    let indent = path.len() > 1;
    view! {
        <li class="step-row" class:indent=indent>
            <span class="step-kind">"Cooldown"</span>
            <div class="step-fields">
                {text_field(
                    "duration",
                    "10min",
                    read_string(steps, path.clone(), |s| match s {
                        SpecStep::Cooldown { duration, .. } => duration.clone(),
                        _ => String::new(),
                    }),
                    write_string(steps, path.clone(), |s, v| {
                        if let SpecStep::Cooldown { duration, .. } = s { *duration = v; }
                    }),
                )}
                {text_field(
                    "from",
                    "60%",
                    read_string(steps, path.clone(), |s| match s {
                        SpecStep::Cooldown { from, .. } => from.clone(),
                        _ => String::new(),
                    }),
                    write_string(steps, path.clone(), |s, v| {
                        if let SpecStep::Cooldown { from, .. } = s { *from = v; }
                    }),
                )}
                {text_field(
                    "to",
                    "40%",
                    read_string(steps, path.clone(), |s| match s {
                        SpecStep::Cooldown { to, .. } => to.clone(),
                        _ => String::new(),
                    }),
                    write_string(steps, path.clone(), |s, v| {
                        if let SpecStep::Cooldown { to, .. } = s { *to = v; }
                    }),
                )}
            </div>
            {row_controls(steps, path)}
        </li>
    }
    .into_any()
}

fn render_steady_row(steps: RwSignal<Vec<SpecStep>>, path: Vec<usize>) -> AnyView {
    let indent = path.len() > 1;
    let path_for_intensity_read = path.clone();
    let path_for_intensity_write = path.clone();
    view! {
        <li class="step-row" class:indent=indent>
            <span class="step-kind">"Steady"</span>
            <div class="step-fields">
                {text_field(
                    "duration",
                    "1min",
                    read_string(steps, path.clone(), |s| match s {
                        SpecStep::Steady { duration, .. } => duration.clone(),
                        _ => String::new(),
                    }),
                    write_string(steps, path.clone(), |s, v| {
                        if let SpecStep::Steady { duration, .. } = s { *duration = v; }
                    }),
                )}
                {text_field(
                    "power",
                    "75%",
                    read_string(steps, path.clone(), |s| match s {
                        SpecStep::Steady { power, .. } => power.clone(),
                        _ => String::new(),
                    }),
                    write_string(steps, path.clone(), |s, v| {
                        if let SpecStep::Steady { power, .. } = s { *power = v; }
                    }),
                )}
                <label class="field">
                    <span>"intensity"</span>
                    <select
                        on:change=move |ev| {
                            let target: HtmlSelectElement = ev.target().unwrap().unchecked_into();
                            let v = target.value();
                            update_at(steps, path_for_intensity_write.clone(), |s| {
                                if let SpecStep::Steady { intensity, .. } = s {
                                    *intensity = if v.is_empty() { None } else { Some(v) };
                                }
                            });
                        }
                        prop:value=move || steps.with(|s| match at(s, &path_for_intensity_read) {
                            Some(SpecStep::Steady { intensity, .. }) =>
                                intensity.clone().unwrap_or_else(|| "active".into()),
                            _ => "active".into(),
                        })
                    >
                        <option value="active">"active"</option>
                        <option value="rest">"rest"</option>
                        <option value="recovery">"recovery"</option>
                        <option value="interval">"interval"</option>
                        <option value="warmup">"warmup"</option>
                        <option value="cooldown">"cooldown"</option>
                    </select>
                </label>
                {text_field(
                    "name",
                    "",
                    read_string(steps, path.clone(), |s| match s {
                        SpecStep::Steady { name, .. } => name.clone().unwrap_or_default(),
                        _ => String::new(),
                    }),
                    write_string(steps, path.clone(), |s, v| {
                        if let SpecStep::Steady { name, .. } = s {
                            *name = if v.is_empty() { None } else { Some(v) };
                        }
                    }),
                )}
            </div>
            {row_controls(steps, path)}
        </li>
    }
    .into_any()
}

fn render_repeat_row(steps: RwSignal<Vec<SpecStep>>, path: Vec<usize>) -> AnyView {
    let indent = path.len() > 1;
    let path_for_times_read = path.clone();
    let path_for_times_write = path.clone();
    let children_path = path.clone();
    view! {
        <li class="step-row repeat" class:indent=indent>
            <div class="repeat-head">
                <span class="step-kind">"Repeat"</span>
                <label class="field">
                    <span>"times"</span>
                    <input
                        type="number"
                        min="1"
                        step="1"
                        prop:value=move || steps.with(|s| match at(s, &path_for_times_read) {
                            Some(SpecStep::Repeat { times, .. }) => times.to_string(),
                            _ => "1".into(),
                        })
                        on:input=move |ev| {
                            let target: HtmlInputElement = ev.target().unwrap().unchecked_into();
                            if let Ok(v) = target.value().trim().parse::<u32>() {
                                let v = v.max(1);
                                update_at(steps, path_for_times_write.clone(), |s| {
                                    if let SpecStep::Repeat { times, .. } = s { *times = v; }
                                });
                            }
                        }
                    />
                </label>
                {row_controls(steps, path.clone())}
            </div>
            <div class="repeat-body">
                {render_step_list(steps, children_path)}
            </div>
        </li>
    }
    .into_any()
}

fn row_controls(steps: RwSignal<Vec<SpecStep>>, path: Vec<usize>) -> AnyView {
    let up_path = path.clone();
    let down_path = path.clone();
    let del_path = path.clone();
    let fold_prev_path = path.clone();
    let fold_next_path = path.clone();

    // Reactive sibling-kind checks for the fold buttons — read the parent
    // list each time so the visibility flips when siblings are reordered.
    let prev_repeat_path = path.clone();
    let next_repeat_path = path;
    let prev_is_repeat = move || sibling_is_repeat(steps, &prev_repeat_path, -1);
    let next_is_repeat = move || sibling_is_repeat(steps, &next_repeat_path, 1);

    view! {
        <div class="step-controls">
            <button
                type="button"
                class="fold"
                title="Fold into previous repeat (becomes its last child)"
                class:hidden=move || !prev_is_repeat()
                on:click=move |_| fold_into_prev(steps, fold_prev_path.clone())
            >"⇧↻"</button>
            <button
                type="button"
                class="fold"
                title="Fold into next repeat (becomes its first child)"
                class:hidden=move || !next_is_repeat()
                on:click=move |_| fold_into_next(steps, fold_next_path.clone())
            >"↻⇩"</button>
            <button
                type="button"
                title="Move up"
                on:click=move |_| move_at(steps, up_path.clone(), -1)
            >"↑"</button>
            <button
                type="button"
                title="Move down"
                on:click=move |_| move_at(steps, down_path.clone(), 1)
            >"↓"</button>
            <button
                type="button"
                title="Delete"
                on:click=move |_| remove_at(steps, del_path.clone())
            >"×"</button>
        </div>
    }
    .into_any()
}

fn sibling_is_repeat(
    steps: RwSignal<Vec<SpecStep>>,
    path: &[usize],
    delta: i32,
) -> bool {
    let Some((&last, rest)) = path.split_last() else {
        return false;
    };
    let target_idx = last as i32 + delta;
    if target_idx < 0 {
        return false;
    }
    let target_idx = target_idx as usize;
    steps.with(|s| {
        list_at(s, rest)
            .and_then(|list| list.get(target_idx))
            .map(|sib| matches!(sib, SpecStep::Repeat { .. }))
            .unwrap_or(false)
    })
}

fn render_add_toolbar(steps: RwSignal<Vec<SpecStep>>, parent_path: Vec<usize>) -> AnyView {
    let warmup_path = parent_path.clone();
    let steady_path = parent_path.clone();
    let cooldown_path = parent_path.clone();
    let repeat_path = parent_path;
    view! {
        <div class="add-step-toolbar">
            <span class="add-label">"+ Add"</span>
            <button
                type="button"
                on:click=move |_| insert_into(steps, warmup_path.clone(), default_warmup())
            >"Warmup"</button>
            <button
                type="button"
                on:click=move |_| insert_into(steps, steady_path.clone(), default_steady())
            >"Steady"</button>
            <button
                type="button"
                on:click=move |_| insert_into(steps, cooldown_path.clone(), default_cooldown())
            >"Cooldown"</button>
            <button
                type="button"
                on:click=move |_| insert_into(steps, repeat_path.clone(), default_repeat())
            >"Repeat"</button>
        </div>
    }
    .into_any()
}

/// Build a labelled text input that reads from `read` and writes through `write`.
fn text_field<R, W>(label: &'static str, placeholder: &'static str, read: R, write: W) -> AnyView
where
    R: Fn() -> String + Send + Sync + 'static,
    W: Fn(String) + Send + Sync + 'static,
{
    view! {
        <label class="field">
            <span>{label}</span>
            <input
                type="text"
                placeholder=placeholder
                prop:value=read
                on:input=move |ev| {
                    let target: HtmlInputElement = ev.target().unwrap().unchecked_into();
                    write(target.value());
                }
            />
        </label>
    }
    .into_any()
}

/// Closure that reads a String field from the step at `path` via `pick`.
fn read_string(
    sig: RwSignal<Vec<SpecStep>>,
    path: Vec<usize>,
    pick: fn(&SpecStep) -> String,
) -> impl Fn() -> String + Send + Sync + 'static {
    move || sig.with(|s| at(s, &path).map(pick).unwrap_or_default())
}

/// Closure that writes a String value through `apply` into the step at `path`.
fn write_string(
    sig: RwSignal<Vec<SpecStep>>,
    path: Vec<usize>,
    apply: fn(&mut SpecStep, String),
) -> impl Fn(String) + Send + Sync + 'static {
    move |v: String| update_at(sig, path.clone(), |s| apply(s, v))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ws(d: &str, p: &str) -> SpecStep {
        SpecStep::Steady {
            duration: d.into(),
            power: p.into(),
            intensity: None,
            name: None,
        }
    }

    #[test]
    fn at_walks_into_repeat_children() {
        let steps = vec![
            ws("30s", "100%"),
            SpecStep::Repeat {
                times: 3,
                children: vec![ws("40s", "115%"), ws("20s", "55%")],
            },
        ];
        let inner = at(&steps, &[1, 0]).expect("inner step exists");
        match inner {
            SpecStep::Steady { duration, .. } => assert_eq!(duration, "40s"),
            _ => panic!("expected steady"),
        }
    }

    #[test]
    fn list_mut_returns_repeat_children() {
        let mut steps = vec![SpecStep::Repeat {
            times: 2,
            children: vec![ws("1s", "50%")],
        }];
        let inner = list_mut(&mut steps, &[0]).unwrap();
        inner.push(ws("2s", "60%"));
        assert!(matches!(
            &steps[0],
            SpecStep::Repeat { children, .. } if children.len() == 2
        ));
    }
}
