//! Clip transitions defined in ../src/transitions.json, shared with the preview (src/transitions.ts).
//! An effect is an FFmpeg xfade name, a mask expression (1 incoming, 0 outgoing) drawn by `geq` at low resolution,
//! or layer pieces posed in 3D and drawn with `perspective`, projected like the preview's `projectPoint`.

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use std::sync::LazyLock;

use crate::render::FPS;

static SPEC: LazyLock<Value> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../src/transitions.json")).expect("valid transitions.json")
});

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Transition {
    pub kind: &'static str,
    /// Omitted for the kind's first option.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub option: Option<&'static str>,
    pub frames: u32,
}

#[derive(Deserialize)]
struct RawTransition {
    kind: String,
    option: Option<String>,
    frames: u32,
}

impl<'de> Deserialize<'de> for Transition {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Transition::try_from(RawTransition::deserialize(deserializer)?).map_err(serde::de::Error::custom)
    }
}

impl TryFrom<RawTransition> for Transition {
    type Error = String;
    fn try_from(raw: RawTransition) -> Result<Self, String> {
        let entry = SPEC["kinds"]
            .as_array()
            .and_then(|kinds| kinds.iter().find(|entry| entry["id"] == raw.kind.as_str()))
            .filter(|_| raw.kind != "random")
            .ok_or_else(|| format!("unknown transition {}", raw.kind))?;
        let options = entry["options"].as_array().map(Vec::as_slice).unwrap_or_default();
        let option = match raw.option {
            None => None,
            Some(name) => Some(
                options
                    .iter()
                    .filter_map(Value::as_str)
                    .find(|option| *option == name)
                    .ok_or_else(|| format!("unknown option {name} for transition {}", raw.kind))?,
            ),
        };
        Ok(Transition { kind: entry["id"].as_str().unwrap_or_default(), option, frames: raw.frames })
    }
}

impl Transition {
    /// Effect definition and motion direction (dx, dy) of the chosen option.
    fn effect(&self) -> (&'static Value, f64, f64) {
        let kinds = SPEC["kinds"].as_array().map(Vec::as_slice).unwrap_or_default();
        let entry = kinds.iter().find(|entry| entry["id"] == self.kind);
        let option = self.option.or_else(|| entry.and_then(|entry| entry["options"][0].as_str()));
        let fx = option
            .map(|option| &SPEC["fx"][format!("{}:{option}", self.kind)])
            .filter(|fx| !fx.is_null())
            .unwrap_or(&SPEC["fx"][self.kind]);
        let dir = option.map(|option| &SPEC["dirs"][option]);
        let component = |index: usize| dir.and_then(|dir| dir[index].as_f64()).unwrap_or(0.0);
        (fx, component(0), component(1))
    }
}

/// Replaces whole identifiers of an expression with parenthesized values.
fn substitute(expression: &str, vars: &[(&str, String)]) -> String {
    let mut out = String::with_capacity(expression.len() + 32);
    let mut chars = expression.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_ascii_alphabetic() || c == '_' {
            let mut name = String::from(c);
            while let Some(&next) = chars.peek().filter(|next| next.is_ascii_alphanumeric() || **next == '_') {
                name.push(next);
                chars.next();
            }
            match vars.iter().find(|(var, _)| *var == name) {
                Some((_, value)) => out.push_str(&format!("({value})")),
                None => out.push_str(&name),
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn text(value: &Value, vars: &[(&str, String)]) -> String {
    match value {
        Value::String(expression) => substitute(expression, vars),
        Value::Number(number) => number.as_f64().unwrap_or(0.0).to_string(),
        _ => "0".into(),
    }
}

const POSE: [(&str, &str); 7] = [("x", "0"), ("y", "0"), ("z", "0"), ("rx", "0"), ("ry", "0"), ("rz", "0"), ("s", "1")];

/// Filter chains that turn the outgoing `a` and incoming `b` streams (None: nothing) of `frames` frames into `[out]`.
pub fn filters(transition: &Transition, a: Option<&str>, b: Option<&str>, out: &str, frames: u32, width: u32, height: u32) -> Vec<String> {
    let (fx, dx, dy) = transition.effect();
    let (w, h, n) = (f64::from(width), f64::from(height), f64::from(frames));
    let span = format!("{:.6}", n / f64::from(FPS));
    let vars = vec![("dx", dx.to_string()), ("dy", dy.to_string()), ("a", format!("{:.6}", w / h))];
    let canvas = |label: &str| {
        format!("color=c=black@0:s={width}x{height}:r={FPS}:d={span},format=yuva420p,trim=end_frame={frames}[{label}]")
    };
    let mut chains = Vec::new();
    let mut both = || {
        let a = a.map(str::to_string).unwrap_or_else(|| {
            chains.push(canvas(&format!("{out}a")));
            format!("{out}a")
        });
        let b = b.map(str::to_string).unwrap_or_else(|| {
            chains.push(canvas(&format!("{out}b")));
            format!("{out}b")
        });
        (a, b)
    };
    if let Some(name) = fx["xfade"].as_str() {
        let (a, b) = both();
        chains.push(format!("[{a}][{b}]xfade=transition={name}:duration={span}:offset=0[{out}]"));
        return chains;
    }
    if let Some(mask) = fx["mask"].as_str() {
        // A per-pixel expression is slow at full size, so the mask is drawn small and scaled up, which also softens its edges.
        let mut mask_vars = vars.clone();
        mask_vars.extend([("u", "X/W".into()), ("v", "Y/H".into()), ("q", format!("N/{frames}"))]);
        let mask_width = width.min(384) & !1;
        let mask_height = ((f64::from(mask_width) * h / w).round() as u32).max(2) & !1;
        chains.push(format!(
            "color=c=black:s={mask_width}x{mask_height}:r={FPS}:d={span},format=gray,trim=end_frame={frames},geq=lum='255*({})',scale={width}:{height}[{out}m]",
            substitute(mask, &mask_vars)
        ));
        // Multiplies a stream's alpha by a mask.
        let masked = |chains: &mut Vec<String>, input: &str, mask: &str, label: &str| {
            chains.push(format!(
                "[{input}]split[{label}x][{label}y];[{label}y]alphaextract[{label}e];[{label}e][{mask}]blend=all_mode=multiply[{label}f];[{label}x][{label}f]alphamerge[{label}]"
            ));
        };
        match (a, b) {
            (Some(a), Some(b)) => {
                masked(&mut chains, b, &format!("{out}m"), &format!("{out}k"));
                chains.push(format!("[{a}][{out}k]overlay=eof_action=pass:repeatlast=0[{out}]"));
            }
            (None, Some(b)) => masked(&mut chains, b, &format!("{out}m"), out),
            (Some(a), None) => {
                chains.push(format!("[{out}m]negate[{out}n]"));
                masked(&mut chains, a, &format!("{out}n"), out);
            }
            (None, None) => chains.push(format!("[{out}m]nullsink;{}", canvas(out))),
        }
        return chains;
    }
    let pieces: Vec<&Value> = fx["layers"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|piece| match piece["src"].as_str() {
            Some("a") => a.is_some(),
            Some("b") => b.is_some(),
            _ => false,
        })
        .filter(|piece| {
            let opacity = |pose: &str| piece[pose]["o"].as_f64().unwrap_or(1.0);
            opacity("from") > 0.0 || opacity("to") > 0.0
        })
        .collect();
    // Each source feeds as many pieces as use it.
    let mut sources = Vec::new();
    for (src, label) in [("a", a), ("b", b)] {
        let Some(label) = label else { continue };
        let count = pieces.iter().filter(|piece| piece["src"] == src).count();
        let names: Vec<String> = (0..count).map(|index| format!("{out}{src}{index}")).collect();
        match count {
            0 => {}
            1 => sources.push((src, vec![label.to_string()])),
            _ => {
                chains.push(format!("[{label}]split={count}{}", names.iter().map(|name| format!("[{name}]")).collect::<String>()));
                sources.push((src, names));
            }
        }
    }
    chains.push(canvas(&format!("{out}c")));
    let mut below = format!("{out}c");
    let mut used = [0usize; 2];
    for (index, piece) in pieces.iter().enumerate() {
        let side = usize::from(piece["src"] == "b");
        let input = &sources.iter().find(|(src, _)| piece["src"] == *src).expect("source").1[used[side]];
        used[side] += 1;
        let mut chain = format!("[{input}]");
        let mut steps: Vec<String> = Vec::new();
        if let Some(rect) = piece["rect"].as_array() {
            let r: Vec<String> = rect.iter().map(|value| text(value, &vars)).collect();
            steps.push(format!(
                "crop=w='{w}*(({})-({}))':h='{h}*(({})-({}))':x='{w}*({})':y='{h}*({})',pad=w={width}:h={height}:x='{w}*({})':y='{h}*({})':color=black@0",
                r[2], r[0], r[3], r[1], r[0], r[1], r[0], r[1]
            ));
        }
        let field = |pose: &str, key: &str, default: &str| {
            let value = &piece[pose][key];
            if value.is_null() { default.to_string() } else { text(value, &vars) }
        };
        let moves = POSE.iter().any(|(key, default)| field("from", key, default) != *default || field("to", key, default) != *default);
        if moves {
            let window = |key: &str| {
                let list = piece[key].as_array().or_else(|| piece["t"].as_array());
                let at = |i: usize, default: f64| list.and_then(|list| list[i].as_f64()).unwrap_or(default);
                (at(0, 0.0), at(1, 1.0))
            };
            let (t0, t1) = window("t");
            let e = format!("clip((in/{n}-{t0})/{},0,1)", t1 - t0);
            let eased = match piece["ease"].as_str().unwrap_or("linear") {
                "in" => format!("({e})^2"),
                "out" => format!("({e})*(2-({e}))"),
                "inOut" => format!("({e})^2*(3-2*({e}))"),
                "back" => format!("(1+2.70158*(({e})-1)^3+1.70158*(({e})-1)^2)"),
                _ => e,
            };
            let animated = |key: &str, default: &str| {
                let (from, to) = (field("from", key, default), field("to", key, default));
                if from == to { format!("({from})") } else { format!("(({from})+(({to})-({from}))*ld(0))") }
            };
            let origin: Vec<String> = (0..3)
                .map(|i| piece["origin"].as_array().map_or_else(|| if i == 2 { "0".into() } else { "0.5".into() }, |o| text(&o[i], &vars)))
                .collect();
            let (ox, oy, oz) = (&origin[0], &origin[1], &origin[2]);
            let fields = format!(
                "st(0,{eased});st(1,{}*0.017453292519943295);st(2,{}*0.017453292519943295);st(3,{}*0.017453292519943295);st(4,{});st(5,{});st(6,{});st(7,{})",
                animated("rz", "0"), animated("rx", "0"), animated("ry", "0"), animated("s", "1"),
                animated("x", "0"), animated("y", "0"), animated("z", "0")
            );
            let depth = 1.5 * w;
            // Same steps as projectPoint in transitions.ts: scale, rotate z, x, y about the origin, translate, then project.
            let corner = |u: f64, v: f64| {
                let base = format!(
                    "{fields};st(8,(({u})-({ox}))*{w}*ld(4)*cos(ld(1))-(({v})-({oy}))*{h}*ld(4)*sin(ld(1)));\
                     st(9,(({u})-({ox}))*{w}*ld(4)*sin(ld(1))+(({v})-({oy}))*{h}*ld(4)*cos(ld(1)));\
                     st(1,ld(9)*cos(ld(2))+({oz})*{w}*sin(ld(2)));st(4,ld(9)*sin(ld(2))-({oz})*{w}*cos(ld(2)));\
                     st(9,-ld(8)*sin(ld(3))+ld(4)*cos(ld(3)));st(8,ld(8)*cos(ld(3))+ld(4)*sin(ld(3)));\
                     st(9,({oz})*{w}+ld(9)+ld(7)*{w});st(9,{depth}/({depth}+ld(9)))"
                );
                (
                    format!("{base};{}+(({ox})*{w}+ld(8)+ld(5)*{w}-{})*ld(9)+2", w / 2.0, w / 2.0),
                    format!("{base};{}+(({oy})*{h}+ld(1)+ld(6)*{h}-{})*ld(9)+2", h / 2.0, h / 2.0),
                )
            };
            let (u0, u1, v0, v1) = (-2.0 / w, 1.0 + 2.0 / w, -2.0 / h, 1.0 + 2.0 / h);
            let corners = [corner(u0, v0), corner(u1, v0), corner(u0, v1), corner(u1, v1)];
            let coords: String = corners
                .iter()
                .enumerate()
                .map(|(i, (x, y))| format!("x{i}='{x}':y{i}='{y}':"))
                .collect();
            steps.push(format!(
                "pad={}:{}:2:2:color=black@0,perspective={coords}sense=destination:eval=frame,crop={width}:{height}:2:2",
                width + 4,
                height + 4
            ));
        }
        for (key, alpha) in [("o", 1), ("k", 0)] {
            let level = |pose: &str| piece[pose][key].as_f64().unwrap_or(1.0);
            let (from, to) = (level("from"), level("to"));
            if from != to {
                let list = piece["ot"].as_array().or_else(|| piece["t"].as_array());
                let at = |i: usize, default: f64| list.and_then(|list| list[i].as_f64()).unwrap_or(default);
                let (t0, t1) = (at(0, 0.0), at(1, 1.0));
                steps.push(format!(
                    "fade=t={}:st={:.6}:d={:.6}:alpha={alpha}",
                    if to > from { "in" } else { "out" },
                    t0 * n / f64::from(FPS),
                    (t1 - t0) * n / f64::from(FPS)
                ));
            }
        }
        if steps.is_empty() {
            steps.push("null".into());
        }
        chain.push_str(&steps.join(","));
        chain.push_str(&format!("[{out}p{index}]"));
        chains.push(chain);
        let show = piece["show"].as_array();
        let at = |i: usize, default: f64| show.and_then(|list| list[i].as_f64()).unwrap_or(default);
        let enable = if show.is_some() {
            format!(":enable='gte(n,{})*lt(n,{})'", (at(0, 0.0) * n).round(), (at(1, 1.0) * n).round())
        } else {
            String::new()
        };
        let next = if index + 1 == pieces.len() { out.to_string() } else { format!("{out}c{index}") };
        chains.push(format!("[{below}][{out}p{index}]overlay=eof_action=pass:repeatlast=0{enable}[{next}]"));
        below = next;
    }
    if pieces.is_empty() {
        chains.push(format!("[{below}]null[{out}]"));
    }
    chains
}

#[cfg(test)]
/// Every kind and option a project can store.
pub fn every_choice() -> Vec<Transition> {
    let mut list = Vec::new();
    for entry in SPEC["kinds"].as_array().unwrap() {
        let kind = entry["id"].as_str().unwrap();
        if kind == "random" {
            continue;
        }
        let options: Vec<Option<&str>> = entry["options"].as_array().unwrap().iter().map(Value::as_str).collect();
        for option in if options.is_empty() { vec![None] } else { options } {
            list.push(serde_json::from_value(serde_json::json!({"kind": kind, "option": option, "frames": 30})).unwrap());
        }
    }
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_transition_option_resolves_and_round_trips() {
        let choices = every_choice();
        assert!(choices.len() > 100);
        for transition in &choices {
            let (fx, _, _) = transition.effect();
            assert!(fx["xfade"].is_string() || fx["mask"].is_string() || fx["layers"].is_array(), "{transition:?}");
            for piece in fx["layers"].as_array().into_iter().flatten() {
                for key in ["o", "k"] {
                    for pose in ["from", "to"] {
                        let value = &piece[pose][key];
                        assert!(value.is_null() || [0.0, 1.0].contains(&value.as_f64().unwrap()), "{transition:?} {key}");
                    }
                }
            }
            let json = serde_json::to_value(transition).unwrap();
            assert_eq!(serde_json::from_value::<Transition>(json).unwrap(), *transition);
            assert!(!filters(transition, Some("a"), Some("b"), "t", 30, 1280, 720).is_empty());
            assert!(!filters(transition, None, Some("b"), "t", 30, 1280, 720).is_empty());
            assert!(!filters(transition, Some("a"), None, "t", 30, 1280, 720).is_empty());
        }
        assert!(serde_json::from_value::<Transition>(serde_json::json!({"kind": "random", "frames": 30})).is_err());
        assert!(serde_json::from_value::<Transition>(serde_json::json!({"kind": "wipeleft", "option": "x", "frames": 30})).is_err());
        assert!(serde_json::from_value::<Transition>(serde_json::json!({"kind": "morph", "frames": 30})).is_err());
    }

    #[test]
    fn substitution_replaces_whole_identifiers_only() {
        let vars = [("a", "1.5".to_string()), ("u", "X/W".to_string())];
        assert_eq!(substitute("abs(u-a)*a", &vars), "abs((X/W)-(1.5))*(1.5)");
    }
}
