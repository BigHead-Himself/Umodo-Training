//! Exercises, routines and regimes are things; what was done is in tracks: a record for each set, and one for each battery.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::cell::RefCell;
use std::rc::Rc;
use umodo_formats::types::record::{DAY, MINUTE, Rec, SECOND};
use umodo_sdk::Cx;
use umodo_sdk::kit::{Items, Past, Thing, day_of};

/// What a set should be like.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Target {
    pub reps: u32,
    /// Kilograms.
    pub weight: f64,
    /// Seconds.
    pub pause: u32,
}

/// An exercise of a routine, with the sets that are planned.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Todo {
    /// Its id.
    pub exercise: String,
    /// Without any, those of the exercise count.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sets: Vec<Target>,
}

/// "3 sets of 12, 32 kg, pause 1:30"
pub fn say_sets(l: &[Target]) -> String {
    let Some(f) = l.first() else { return "No sets yet".into() };
    let same = |k: &dyn Fn(&Target) -> f64| l.iter().all(|t| k(t) == k(f));
    let list = |k: &dyn Fn(&Target) -> f64| l.iter().map(|t| kg(k(t))).collect::<Vec<_>>().join(", ");
    let mut s = if same(&|t| t.reps as f64) { format!("{} set{} of {}", l.len(), if l.len() == 1 { "" } else { "s" }, f.reps) } else { format!("Sets of {}", list(&|t| t.reps as f64)) };
    if l.iter().any(|t| t.weight > 0.0) {
        s += &if same(&|t| t.weight) { format!(", {} kg", kg(f.weight)) } else { format!(", {} kg", list(&|t| t.weight)) };
    }
    if f.pause > 0 {
        s += &format!(", pause {}", clock(f.pause as i64));
    }
    s
}

/// "24" or "22.5"
pub fn kg(w: f64) -> String {
    if (w - w.round()).abs() < 0.001 { format!("{w:.0}") } else { format!("{w:.1}") }
}

/// Seconds as "1:30".
pub fn clock(s: i64) -> String {
    if s.abs() >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}{}:{:02}", if s < 0 { "-" } else { "" }, s.abs() / 60, s.abs() % 60) }
}

/// A set that was done.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Set {
    pub track: String,
    pub t: i64,
    pub d: i64,
    /// The title of the exercise.
    pub exercise: String,
    pub n: u32,
    pub reps: u32,
    pub weight: f64,
    /// "left", "right" or nothing.
    pub side: String,
    pub target: Option<Target>,
    /// What wasn't measured: "t", its beginning, or "d", how long it took.
    pub guess: Vec<String>,
}

impl Set {
    pub fn read(track: &str, r: &Rec) -> Set {
        let v = &r.v;
        Set {
            track: track.into(),
            t: r.t,
            d: r.d,
            exercise: v["exercise"].as_str().unwrap_or("").into(),
            n: v["n"].as_u64().unwrap_or(1) as u32,
            reps: v["reps"].as_u64().unwrap_or(0) as u32,
            weight: v["weight"].as_f64().unwrap_or(0.0),
            side: v["side"].as_str().unwrap_or("").into(),
            target: serde_json::from_value(v["target"].clone()).ok(),
            guess: v["guess"].as_array().into_iter().flatten().filter_map(|g| g.as_str().map(String::from)).collect(),
        }
    }
    pub fn rec(&self) -> Rec {
        let mut m = Map::new();
        m.insert("exercise".into(), json!(self.exercise));
        m.insert("n".into(), json!(self.n));
        m.insert("reps".into(), json!(self.reps));
        if self.weight > 0.0 {
            m.insert("weight".into(), json!(self.weight));
        }
        if !self.side.is_empty() {
            m.insert("side".into(), json!(self.side));
        }
        if let Some(t) = &self.target {
            m.insert("target".into(), json!(t));
        }
        if !self.guess.is_empty() {
            m.insert("guess".into(), json!(self.guess));
        }
        Rec::new(self.t, self.d, Value::Object(m)).by("user")
    }
    pub fn end(&self) -> i64 {
        self.t + self.d
    }
}

/// The sets of one exercise in a row.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Session {
    pub exercise: String,
    pub sets: Vec<Set>,
}

fn mean(l: impl Iterator<Item = f64>) -> f64 {
    let (s, n) = l.fold((0.0, 0.0), |a, x| (a.0 + x, a.1 + 1.0));
    if n > 0.0 { s / n } else { 0.0 }
}

pub fn median(mut l: Vec<i64>) -> Option<i64> {
    l.sort();
    l.get(l.len() / 2).copied()
}

impl Session {
    pub fn start(&self) -> i64 {
        self.sets.first().map_or(0, |s| s.t)
    }
    pub fn end(&self) -> i64 {
        self.sets.last().map_or(0, |s| s.end())
    }
    pub fn pauses(&self) -> Vec<i64> {
        self.sets.windows(2).map(|w| w[1].t - w[0].end()).collect()
    }
    pub fn reps(&self) -> f64 {
        mean(self.sets.iter().map(|s| s.reps as f64))
    }
    pub fn weight(&self) -> f64 {
        mean(self.sets.iter().map(|s| s.weight))
    }
    pub fn tension(&self) -> f64 {
        mean(self.sets.iter().map(|s| s.d as f64 / SECOND as f64))
    }
    pub fn pause(&self) -> f64 {
        mean(self.pauses().into_iter().map(|p| p as f64 / SECOND as f64))
    }
    pub fn volume(&self) -> f64 {
        self.sets.iter().map(|s| s.reps as f64 * s.weight).sum()
    }
    /// "20, 15, 15 with 32 kg"
    pub fn say(&self) -> String {
        let r = self.sets.iter().map(|s| s.reps.to_string()).collect::<Vec<_>>().join(", ");
        let w: Vec<f64> = self.sets.iter().map(|s| s.weight).collect();
        if w.iter().all(|x| *x == 0.0) { r } else if w.iter().all(|x| *x == w[0]) { format!("{r} with {} kg", kg(w[0])) } else { self.sets.iter().map(|s| format!("{} × {}", s.reps, kg(s.weight))).collect::<Vec<_>>().join(", ") }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Battery {
    pub track: String,
    pub t: i64,
    pub d: i64,
    pub routine: String,
    pub regime: String,
    /// Which day of the regime it was, from 0.
    pub day: Option<usize>,
    pub body: Option<f64>,
    pub notes: String,
}

impl Battery {
    pub fn read(track: &str, r: &Rec) -> Battery {
        let s = |k: &str| r.v[k].as_str().unwrap_or("").to_string();
        Battery { track: track.into(), t: r.t, d: r.d, routine: s("routine"), regime: s("regime"), day: r.v["day"].as_u64().map(|d| d as usize), body: r.v["body"].as_f64(), notes: s("notes") }
    }
    pub fn rec(&self) -> Rec {
        let mut m = Map::new();
        for (k, v) in [("routine", &self.routine), ("regime", &self.regime), ("notes", &self.notes)] {
            if !v.is_empty() {
                m.insert(k.into(), json!(v));
            }
        }
        if let Some(d) = self.day {
            m.insert("day".into(), json!(d));
        }
        if let Some(b) = self.body {
            m.insert("body".into(), json!(b));
        }
        Rec::new(self.t, self.d, Value::Object(m)).by("user")
    }
}

pub struct Model {
    pub items: Items,
    pub past: Past,
    sets: RefCell<(u64, i64, Rc<Vec<Set>>)>,
}

impl Default for Model {
    fn default() -> Model {
        Model { items: Items::new(&["exercise", "routine", "regime"]), past: Past::default(), sets: RefCell::new((u64::MAX, 0, Rc::new(vec![]))) }
    }
}

impl Model {
    pub fn mark(&self) -> u64 {
        self.items.mark ^ self.past.mark << 24
    }

    /// All sets of the last three years, the first one first.
    pub fn sets(&self, cx: &Cx) -> Rc<Vec<Set>> {
        let now = cx.now().at;
        let k = (self.past.mark, now / DAY);
        let c = self.sets.borrow();
        if (c.0, c.1) == k {
            return c.2.clone();
        }
        std::mem::drop(c);
        let mut l: Vec<Set> = self.past.read(cx, "training.set", now - 1100 * DAY, now + DAY).iter().flat_map(|(t, l)| l.iter().map(move |r| Set::read(t, r))).collect();
        l.sort_by_key(|s| s.t);
        let l = Rc::new(l);
        *self.sets.borrow_mut() = (k.0, k.1, l.clone());
        l
    }

    pub fn batteries(&self, cx: &Cx) -> Vec<Battery> {
        let now = cx.now().at;
        let mut l: Vec<Battery> = self.past.read(cx, "training.battery", now - 1100 * DAY, now + DAY).iter().flat_map(|(t, l)| l.iter().map(move |r| Battery::read(t, r))).collect();
        l.sort_by_key(|s| s.t);
        l
    }

    /// Sets of the same exercise that follow each other are a session.
    pub fn sessions(&self, cx: &Cx) -> Vec<Session> {
        let mut out: Vec<Session> = vec![];
        for s in self.sets(cx).iter() {
            match out.last_mut() {
                Some(o) if o.exercise == s.exercise && s.t - o.end() < 40 * MINUTE => o.sets.push(s.clone()),
                _ => out.push(Session { exercise: s.exercise.clone(), sets: vec![s.clone()] }),
            }
        }
        out
    }

    pub fn exercise(&self, title: &str) -> Option<&Thing> {
        self.items.named("exercise", title)
    }

    pub fn targets(&self, exercise: &str) -> Vec<Target> {
        self.items.get(exercise).and_then(|e| serde_json::from_value(e.whole("targets")["sets"].clone()).ok()).unwrap_or_default()
    }

    /// The sets that are planned, those of the exercise if the routine has none of its own.
    pub fn sets_of(&self, t: &Todo) -> Vec<Target> {
        if t.sets.is_empty() { self.targets(&t.exercise) } else { t.sets.clone() }
    }

    pub fn plan(&self, routine: &str) -> Vec<Todo> {
        self.items.get(routine).and_then(|r| serde_json::from_value(r.whole("plan")["exercises"].clone()).ok()).unwrap_or_default()
    }

    /// The routine of each day of a regime. An empty one is a day off.
    pub fn days(&self, regime: &str) -> Vec<String> {
        self.items.get(regime).and_then(|r| serde_json::from_value(r.whole("plan")["days"].clone()).ok()).unwrap_or_default()
    }

    pub fn by_weekday(&self, regime: &str) -> bool {
        self.items.get(regime).is_none_or(|r| r.whole("plan")["by"].as_str() != Some("turns"))
    }

    /// The regime that is followed now.
    pub fn active(&self) -> Option<String> {
        self.items.of("regime").find(|r| r.flag("active")).or(self.items.of("regime").next()).map(|r| r.id.clone())
    }

    pub fn load(&self, exercise: &str) -> f64 {
        self.items.get(exercise).and_then(|e| e.number("load")).unwrap_or(0.0)
    }

    /// Which day of a regime is today's: that of the weekday, or the one after the last that was done.
    pub fn today(&self, cx: &Cx, regime: &str) -> usize {
        let now = cx.now();
        let days = self.days(regime).len().max(1);
        if self.by_weekday(regime) {
            return day_of(now.at, &now).weekday().to_monday_zero_offset() as usize % days;
        }
        let title = self.items.get(regime).map_or("", |r| r.title());
        self.batteries(cx).iter().rev().find(|b| b.regime == title && b.day.is_some()).and_then(|b| b.day).map_or(0, |d| (d + 1) % days)
    }

    /// How long a set usually takes, in microseconds: the median of those with a similar number of reps that weren't
    /// guessed themselves, of this exercise or of all.
    pub fn usual_tension(&self, cx: &Cx, exercise: &str, reps: u32) -> i64 {
        let l = self.sets(cx);
        let near = |s: &&Set| s.guess.is_empty() && s.d > SECOND && s.reps.abs_diff(reps) <= 3;
        let own: Vec<i64> = l.iter().rev().filter(|s| s.exercise == exercise).filter(near).take(12).map(|s| s.d).collect();
        median(own).or_else(|| median(l.iter().rev().filter(near).take(40).map(|s| s.d).collect())).unwrap_or(40 * SECOND)
    }

    pub fn usual_pause(&self, cx: &Cx, exercise: &str) -> i64 {
        let l: Vec<i64> = self.sessions(cx).iter().rev().filter(|s| s.exercise == exercise).take(5).flat_map(|s| s.sets.windows(2).filter(|w| w.iter().all(|x| x.guess.is_empty())).map(|w| w[1].t - w[0].end()).collect::<Vec<_>>()).filter(|p| *p > 0 && *p < 15 * MINUTE).collect();
        median(l).unwrap_or(90 * SECOND)
    }

    /// Muscles of all exercises.
    pub fn muscles(&self) -> Vec<String> {
        let mut l: Vec<String> = self.items.of("exercise").flat_map(|e| e.list("muscles")).collect();
        l.sort();
        l.dedup();
        l
    }
}

pub fn obj(v: Value) -> Map<String, Value> {
    match v { Value::Object(m) => m, _ => Map::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn said() {
        let t = |reps, weight| Target { reps, weight, pause: 90 };
        assert_eq!(say_sets(&[t(12, 32.0); 3]), "3 sets of 12, 32 kg, pause 1:30");
        assert_eq!(say_sets(&[t(12, 20.0), t(10, 22.5)]), "Sets of 12, 10, 20, 22.5 kg, pause 1:30");
        assert_eq!(say_sets(&[t(15, 0.0)]), "1 set of 15, pause 1:30");
        assert_eq!(clock(95), "1:35");
        assert_eq!(median(vec![5, 1, 9]), Some(5));
        let s = Set { t: 5, d: 40_000_000, exercise: "Row".into(), n: 2, reps: 12, weight: 24.0, guess: vec!["d".into()], target: Some(t(12, 24.0)), ..Default::default() };
        assert_eq!(Set::read("", &s.rec()), s);
        let x = Session { exercise: "Row".into(), sets: vec![s.clone(), Set { reps: 10, t: 130_000_005, ..s }] };
        assert_eq!((x.say().as_str(), x.pause()), ("12, 10 with 24 kg", 90.0));
    }
}
