//! What is selected: an exercise, a routine, a regime, a session or a battery.

use crate::Training;
use crate::model::{Battery, Session, Set, Target, Todo, clock, kg, obj, say_sets};
use egui::Ui;
use metalcore::{Btn, Field, Lane, LaneDid, Lanes, Metal, Slide, Span, Tags, pop, show, toggle};
use serde_json::{Value, json};
use trakore::{MINUTE, SECOND};
use umodo_kit::rows::RowDid;
use umodo_kit::{Cell, Rows, real, wall};
use umodo_sdk::{Area, Cx};

/// A text that is written down once its field is left.
fn later(ui: &mut Ui, id: &str, is: &str, f: impl FnOnce(&mut Ui, &mut String) -> metalcore::field::Typed) -> Option<String> {
    let id = ui.scope_id().with(id);
    let mut s = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_else(|| is.to_string());
    let r = f(ui, &mut s);
    if r.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, s));
        return None;
    }
    ui.data_mut(|d| d.remove::<String>(id));
    (s != is).then_some(s)
}

impl Training {
    pub fn new_thing(&mut self, cx: &mut Cx, area: Area, kind: &str) {
        let (title, more) = match kind {
            "exercise" => ("New exercise", json!({"load": 5, "targets": {"sets": [{"reps": 12, "weight": 0, "pause": 90}, {"reps": 12, "weight": 0, "pause": 90}, {"reps": 12, "weight": 0, "pause": 90}]}})),
            "routine" => ("New routine", json!({"plan": {"exercises": []}})),
            _ => ("New regime", json!({"plan": {"by": "weekday", "days": ["", "", "", "", "", "", ""]}, "active": true})),
        };
        let mut m = obj(more);
        m.insert("title".into(), json!(title));
        if let Some(id) = self.m.items.make(cx, kind, m, &format!("The {kind} is gone")) {
            self.choose(area, &id);
            cx.say(umodo_sdk::Say::Section { area, name: "editor".into(), show: Some(true) });
        }
    }

    pub fn editor(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area) {
        let Some(id) = self.chosen.clone() else {
            show::nothing(ui, "mouse-pointer-click", "Nothing is selected", "Click an exercise, a session or a battery.");
            return;
        };
        ui.push_id(id.clone(), |ui| {
            metalcore::flow::scroll_y(ui, "editor", |ui| {
                if let Some(t) = id.strip_prefix("session@").and_then(|t| t.parse::<i64>().ok()) {
                    match self.m.sessions(cx).into_iter().find(|s| s.start() == t) {
                        Some(s) => self.session_editor(ui, cx, &s),
                        None => { ui.faint("It is gone."); }
                    }
                } else if let Some((track, t)) = id.strip_prefix("battery@").and_then(|t| t.rsplit_once('#')).and_then(|(k, t)| Some((k.to_string(), t.parse::<i64>().ok()?))) {
                    match self.m.batteries(cx).into_iter().find(|b| b.t == t && b.track == track) {
                        Some(b) => self.battery_editor(ui, cx, &b),
                        None => { ui.faint("It is gone."); }
                    }
                } else if let Some((r, n)) = id.split_once('#') {
                    // An exercise of a routine: its own sets first, then what it is.
                    let n: usize = n.parse().unwrap_or(0);
                    let mut plan = self.m.plan(r);
                    if let Some(x) = plan.get(n).cloned() {
                        let title = self.m.items.get(r).map_or("", |r| r.title()).to_string();
                        ui.ent("list-checks", &title);
                        let own = !x.sets.is_empty();
                        let mut on = own;
                        if toggle::switch(ui, &mut on, "Sets of its own in this routine").changed() {
                            plan[n].sets = if on { self.m.targets(&x.exercise) } else { vec![] };
                            if on && plan[n].sets.is_empty() {
                                plan[n].sets.push(Target { reps: 12, weight: 0.0, pause: 90 });
                            }
                            self.put_plan(cx, r, &plan);
                        } else if own && let Some(l) = self.targets_table(ui, "own", &x.sets) {
                            plan[n].sets = l;
                            self.put_plan(cx, r, &plan);
                        }
                        ui.add_space(8.0);
                        self.exercise_editor(ui, cx, &x.exercise);
                    }
                } else {
                    match self.m.items.get(&id).map(|t| t.kind.clone()).as_deref() {
                        Some("exercise") => self.exercise_editor(ui, cx, &id),
                        Some("routine") => self.routine_editor(ui, cx, area, &id),
                        Some("regime") => self.regime_editor(ui, cx, &id),
                        _ => { ui.faint("It is gone."); }
                    }
                }
            });
        });
    }

    fn gone_button(&mut self, ui: &mut Ui, cx: &mut Cx, id: &str) {
        ui.add_space(8.0);
        if ui.add(Btn::new("Delete").icon("trash-2").danger().tip("Ctrl+Z brings it back")).clicked() {
            let title = self.m.items.get(id).map_or(String::new(), |t| format!("\"{}\"", t.title()));
            self.m.items.remove(cx, &[id.to_string()], &title);
            self.chosen = None;
        }
    }

    /// Reps, weight and pause of each set.
    fn targets_table(&self, ui: &mut Ui, id: &str, l: &[Target]) -> Option<Vec<Target>> {
        let rows: Vec<Vec<String>> = l.iter().enumerate().map(|(n, t)| vec![(n + 1).to_string(), t.reps.to_string(), kg(t.weight), clock(t.pause as i64)]).collect();
        let cells = [Cell::new("Set", 34.0).says(), Cell::new("Reps", 1.0).number().faint("+"), Cell::new("Weight", 1.0).number(), Cell::new("Pause", 1.0).number()];
        let did = Rows { id: ui.scope_id().with(id), cells: &cells, total: None, fits: &|_, _| vec![] }.show(ui, &rows)?;
        let mut l = l.to_vec();
        match did {
            RowDid::Set(r, c, text) => {
                if r >= l.len() {
                    l.push(l.last().copied().unwrap_or(Target { reps: 12, weight: 0.0, pause: 90 }));
                }
                let x = l.get_mut(r)?;
                let v: Option<f64> = text.trim().replace(',', ".").parse().ok();
                match c {
                    1 => x.reps = v?.max(0.0) as u32,
                    2 => x.weight = v?.max(0.0),
                    // "1:30" or "90"
                    _ => x.pause = match text.split_once(':') { Some((m, s)) => m.trim().parse::<u32>().ok()? * 60 + s.trim().parse::<u32>().ok()?, None => v?.max(0.0) as u32 },
                }
            }
            RowDid::Gone(r) if r < l.len() => { l.remove(r); }
            _ => return None,
        }
        Some(l)
    }

    fn exercise_editor(&mut self, ui: &mut Ui, cx: &mut Cx, id: &str) {
        let Some(e) = self.m.items.get(id).cloned() else { return };
        let w = ui.available_width();
        ui.push_id("exercise", |ui| {
            if let Some(s) = later(ui, "title", e.title(), |ui, s| Field::new(s).faint("Name").wide(w).show(ui)) {
                self.m.items.set(cx, id, "title", json!(s));
            }
            let old = e.title().to_string();
            ui.ent("biceps-flexed", "Muscles");
            let mut l = e.list("muscles");
            let known = self.m.muscles();
            if (Tags { faint: "The most used one first", known: &known, hue: Some(5.0) }).show(ui, &mut l) {
                self.m.items.set(cx, id, "muscles", json!(l));
            }
            metalcore::row(ui, |ui| {
                ui.faint("Load");
                let mut v = e.number("load").unwrap_or(5.0) as f32;
                let r = ui.add(Slide::new(&mut v, 1.0, 10.0).step(1.0).tip("How much it takes out of you, from 1 to 10"));
                if r.drag_stopped() || r.changed() && !r.dragged() {
                    self.m.items.set(cx, id, "load", json!(v.round()));
                }
            });
            metalcore::row(ui, |ui| {
                ui.faint("Sides");
                let mut n = usize::from(e.text("sides") == "turns");
                if toggle::cycle(ui, &mut n, &[("columns-2", "Both at once", "One set for both"), ("arrow-left-right", "Taking turns", "Each side is a set of its own")]).clicked() {
                    self.m.items.set(cx, id, "sides", if n % 2 == 1 { json!("turns") } else { Value::Null });
                }
            });
            ui.ent("dumbbell", "Needs");
            let mut l = e.list("needs");
            let mut known: Vec<String> = self.m.items.of("exercise").flat_map(|e| e.list("needs")).collect();
            known.sort();
            known.dedup();
            if (Tags { faint: "Dumbbells, bench", known: &known, hue: Some(210.0) }).show(ui, &mut l) {
                self.m.items.set(cx, id, "needs", json!(l));
            }
            ui.ent("target", "Sets");
            if let Some(l) = self.targets_table(ui, "targets", &self.m.targets(id)) {
                self.m.items.put(cx, id, obj(json!({"targets": {"sets": l}})), "The sets are as before");
            }
            if let Some(s) = later(ui, "notes", e.text("notes"), |ui, s| Field::new(s).faint("Notes").lines(3).wide(w).show(ui)) {
                self.m.items.set(cx, id, "notes", json!(s));
            }
            // How it went lately.
            let l: Vec<f64> = self.m.sessions(cx).iter().filter(|s| s.exercise == old).map(|s| if s.weight() > 0.0 { s.volume() } else { s.reps() * s.sets.len() as f64 }).collect();
            if l.len() > 1 {
                ui.faint(&format!("{} sessions so far. What was moved in each:", l.len()));
                let from = l.len().saturating_sub(40);
                show::spark(ui, &l[from..], egui::vec2(w, 40.0), self.theme.c.accent);
            }
            self.gone_button(ui, cx, id);
        });
    }

    fn routine_editor(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area, id: &str) {
        let Some(r) = self.m.items.get(id).cloned() else { return };
        let w = ui.available_width();
        if let Some(s) = later(ui, "title", r.title(), |ui, s| Field::new(s).faint("Name").wide(w).show(ui)) {
            self.m.items.set(cx, id, "title", json!(s));
        }
        let mut plan = self.m.plan(id);
        ui.faint(&format!("Load {:.0}", plan.iter().fold(0.0, |a, x| a + self.m.load(&x.exercise))));
        let did: std::cell::Cell<Option<(usize, i32)>> = Default::default();
        for (n, x) in plan.iter().enumerate() {
            let title = self.m.items.get(&x.exercise).map_or("Exercise".to_string(), |e| e.title().to_string());
            metalcore::ends(ui, |ui| {
                if ui.add(Btn::new(title.as_str()).icon("dumbbell").flat().tip(say_sets(&self.m.sets_of(x)))).clicked() {
                    did.set(Some((n, 9)));
                }
            }, |ui| {
                if ui.ico("x", "Take it out").clicked() {
                    did.set(Some((n, 0)));
                }
                if n + 1 < plan.len() && ui.ico("arrow-down", "Later").clicked() {
                    did.set(Some((n, 1)));
                }
                if n > 0 && ui.ico("arrow-up", "Earlier").clicked() {
                    did.set(Some((n, -1)));
                }
            });
        }
        let b = ui.add(Btn::new("Add an exercise").icon("plus").arrow());
        let mut add = None;
        pop::menu(&b, |ui| self.exercise_menu(ui, &mut add));
        let did = did.get();
        match did {
            Some((n, 9)) => return self.choose(area, &format!("{id}#{n}")),
            Some((n, 0)) => { plan.remove(n); }
            Some((n, by)) => plan.swap(n, (n as i32 + by) as usize),
            None => {}
        }
        if let Some(e) = &add {
            plan.push(Todo { exercise: e.clone(), sets: vec![] });
        }
        if did.is_some() || add.is_some() {
            self.put_plan(cx, id, &plan);
        }
        ui.add_space(6.0);
        if ui.add(Btn::new("Start it now").icon("play").wide(w)).clicked() {
            self.begin(cx, Some(id));
        }
        self.gone_button(ui, cx, id);
    }

    fn regime_editor(&mut self, ui: &mut Ui, cx: &mut Cx, id: &str) {
        let Some(r) = self.m.items.get(id).cloned() else { return };
        let w = ui.available_width();
        if let Some(s) = later(ui, "title", r.title(), |ui, s| Field::new(s).faint("Name").wide(w).show(ui)) {
            self.m.items.set(cx, id, "title", json!(s));
        }
        let mut days = self.m.days(id);
        let weekday = self.m.by_weekday(id);
        let mut n = days.len() as f64;
        if !weekday {
            metalcore::row(ui, |ui| {
                ui.faint("Days");
                if ui.add(metalcore::Num::new(&mut n).step(1.0).range(1.0, 31.0).tip("How many there are before it begins again")).changed() {
                    days.resize(n as usize, String::new());
                    self.put_days(cx, id, &days, weekday);
                }
            });
        }
        ui.md("Which routine is done on which day is said in the **Schedule**.");
        self.gone_button(ui, cx, id);
    }

    fn session_editor(&mut self, ui: &mut Ui, cx: &mut Cx, s: &Session) {
        let now = cx.now();
        let t = self.theme.clone();
        show::entry(ui, "dumbbell", &s.exercise, t.strong(), t.c.text_strong);
        ui.faint(&metalcore::widgets::graph::moment(wall(s.start(), &now)));
        // One lane with its sets. Dragging their ends corrects the times.
        let (a, b) = (wall(s.start(), &now), wall(s.end(), &now));
        let pad = ((b - a) * 0.06).max(15.0 * SECOND as f64);
        let id = ui.scope_id().with("view");
        let mut view = ui.data(|d| d.get_temp::<(f64, f64)>(id)).unwrap_or((a - pad, b + pad));
        let lane = Lane { spans: s.sets.iter().enumerate().map(|(n, x)| Span { id: n as u64 + 2, from: wall(x.t, &now), to: wall(x.end(), &now), text: x.reps.to_string(), color: t.hue(5.0), about: format!("{} × {} kg", x.reps, kg(x.weight)), faint: !x.guess.is_empty(), ..Default::default() }).collect(), high: t.row() * 1.5, ..Default::default() };
        let lanes = [lane];
        let done = Lanes::new("session", &lanes, &mut view, (a - 30.0 * MINUTE as f64, b + 30.0 * MINUTE as f64)).no_names().edit(0.0).long(t.row() * 1.5 + 26.0).show(ui);
        ui.data_mut(|d| d.insert_temp(id, view));
        if let Some(LaneDid::Changed { id, from, to, .. }) = done.did
            && let Some(x) = s.sets.get(id as usize - 2)
        {
            let (f, e) = (real(from, &now), real(to, &now));
            let first = id == 2;
            self.m.past.put(cx, &x.track, x.t, &Set { t: f, d: (e - f).max(SECOND), guess: vec![], ..x.clone() }.rec());
            if first {
                self.chosen = Some(format!("session@{f}"));
            }
        }
        let rows: Vec<Vec<String>> = s.sets.iter().enumerate().map(|(n, x)| vec![if x.side.is_empty() { (n + 1).to_string() } else { format!("{} {}", n / 2 + 1, x.side) }, metalcore::widgets::graph::hour(wall(x.t, &now), true), clock(x.d / SECOND), x.reps.to_string(), kg(x.weight)]).collect();
        let cells = [Cell::new("Set", 48.0).says(), Cell::new("Start", 1.4).says(), Cell::new("Took", 1.0).says(), Cell::new("Reps", 1.0).number(), Cell::new("Weight", 1.0).number()];
        match (Rows { id: ui.scope_id().with("rows"), cells: &cells, total: Some(vec![String::new(), String::new(), clock(s.pause() as i64), format!("{:.1}", s.reps()), kg(s.weight())]), fits: &|_, _| vec![] }).show(ui, &rows) {
            Some(RowDid::Set(r, c, text)) => {
                if let (Some(x), Ok(v)) = (s.sets.get(r), text.trim().replace(',', ".").parse::<f64>()) {
                    let mut y = x.clone();
                    if c == 3 { y.reps = v.max(0.0) as u32 } else { y.weight = v.max(0.0) }
                    self.m.past.put(cx, &x.track, x.t, &y.rec());
                }
            }
            Some(RowDid::Gone(r)) => if let Some(x) = s.sets.get(r) { self.m.past.drop(cx, &x.track, x.t) },
            _ => {}
        }
        ui.faint("Below: the average pause, reps and weight.");
        if let Some(e) = self.m.exercise(&s.exercise).map(|e| e.id.clone())
            && ui.btn("dumbbell", "The exercise", "What it is, and how it went over time").clicked()
        {
            self.chosen = Some(e);
        }
    }

    fn battery_editor(&mut self, ui: &mut Ui, cx: &mut Cx, b: &Battery) {
        let now = cx.now();
        let t = self.theme.clone();
        show::entry(ui, "layers", if b.routine.is_empty() { "Training" } else { &b.routine }, t.strong(), t.c.text_strong);
        ui.faint(&format!("{}, {}", metalcore::widgets::graph::moment(wall(b.t, &now)), metalcore::widgets::lanes::duration(b.d as f64)));
        let mut n = b.clone();
        metalcore::row(ui, |ui| {
            ui.faint("Body weight");
            let mut v = b.body.unwrap_or(0.0);
            if ui.add(metalcore::Num::new(&mut v).step(0.1).range(0.0, 400.0).unit("kg")).changed() {
                n.body = (v > 0.0).then_some(v);
            }
        });
        if let Some(s) = later(ui, "notes", &b.notes, |ui, s| Field::new(s).faint("Notes").lines(3).wide(ui.available_width()).show(ui)) {
            n.notes = s;
        }
        if n != *b {
            self.m.past.put(cx, &b.track, b.t, &n.rec());
        }
        ui.add_space(4.0);
        for s in self.m.sessions(cx).iter().filter(|s| s.start() >= b.t - MINUTE && s.start() < b.t + b.d + MINUTE) {
            if ui.add(Btn::new(format!("{}: {}", s.exercise, s.say())).icon("dumbbell").flat().left().wide(ui.available_width())).clicked() {
                self.chosen = Some(format!("session@{}", s.start()));
            }
        }
    }
}
