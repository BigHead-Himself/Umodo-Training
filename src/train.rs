//! What to look at while training: the exercise with its sets, and the buttons that note them down.

use crate::Training;
use crate::model::{Battery, Set, Target, Todo, clock, kg, say_sets};
use serde::{Deserialize, Serialize};
use serde_json::json;
use umodo_formats::types::record::{DAY, MINUTE, SECOND};
use umodo_formats::words::day::say;
use umodo_formats::words::duration;
use umodo_sdk::color::theme;
use umodo_sdk::emath::{Align2, vec2};
use umodo_sdk::kit::day_of;
use umodo_sdk::node::Group;
use umodo_sdk::parts::kit::{Cell, RowDid, Rows};
use umodo_sdk::parts::{Btn, Field, Num, Pop, TimeBox, ends, later, pop, row, scroll_y, show};
use umodo_sdk::ui::{Id, Sense, Ui};
use umodo_sdk::{Cx, Load};

/// A battery that is under way.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Live {
    pub start: i64,
    pub routine: String,
    pub regime: String,
    pub day: Option<usize>,
    pub todo: Vec<Todo>,
    /// The exercise that comes now.
    pub at: usize,
    /// A set is under way since then.
    pub running: Option<i64>,
    /// A pause began then, and is so long.
    pub pause: Option<(i64, i64)>,
    /// What the next set begins with; the one before, or its target, if it is nothing.
    pub weight: Option<f64>,
    /// The set that numbers are typed for: its track and its moment.
    pub last: Option<(String, i64)>,
    pub body: Option<f64>,
    pub notes: String,
}

impl Training {
    /// Now, with milliseconds. Where the clock is held on one moment, time goes on from there.
    pub fn clock(&self, cx: &Cx) -> i64 {
        let at = cx.now().at;
        let real = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_micros() as i64);
        if (at - real).abs() < 5 * SECOND { at } else { at + self.born.elapsed().as_micros() as i64 }
    }

    pub fn keep_live(&self, cx: &mut Cx) {
        cx.beat();
        let _ = cx.call("set", json!({"name": "live", "value": self.live}));
    }

    /// The sets of this battery.
    pub fn done(&self, cx: &Cx) -> Vec<Set> {
        let Some(l) = &self.live else { return vec![] };
        self.m.sets(cx).iter().filter(|s| s.t >= l.start).cloned().collect()
    }

    fn title(&self, id: &str) -> String {
        self.m.items.get(id).map_or("Exercise".into(), |e| e.title().to_string())
    }

    fn turns(&self, id: &str) -> bool {
        self.m.items.get(id).is_some_and(|e| e.text("sides") == "turns")
    }

    /// What is planned for an exercise: one row for each side if they take turns.
    pub fn planned(&self, t: &Todo) -> Vec<(Target, &'static str)> {
        let l = self.m.sets_of(t);
        if self.turns(&t.exercise) { l.into_iter().flat_map(|x| [(x, "left"), (x, "right")]).collect() } else { l.into_iter().map(|x| (x, "")).collect() }
    }

    pub fn begin(&mut self, cx: &mut Cx, routine: Option<&str>) {
        if self.live.is_none() {
            let regime = self.m.active();
            let day = regime.as_ref().map(|r| self.m.today(cx, r));
            let of_day = regime.as_ref().zip(day).and_then(|(r, d)| self.m.days(r).get(d).cloned()).filter(|r| !r.is_empty());
            let id = routine.map(String::from).or(of_day.clone());
            let same = id.is_some() && id == of_day;
            let todo = id.as_deref().map(|r| self.m.plan(r)).unwrap_or_default();
            let title = |id: &Option<String>| id.as_ref().and_then(|i| self.m.items.get(i)).map_or(String::new(), |r| r.title().to_string());
            let body = self.m.past.list(cx, "body.weight", cx.now().at - 30 * DAY, cx.now().at + 1).last().and_then(|r| r.v.as_f64());
            self.live = Some(Live { start: self.clock(cx), routine: title(&id), regime: if same { title(&regime) } else { String::new() }, day: if same { day } else { None }, todo, body, ..Default::default() });
            self.keep_live(cx);
        }
        // The small window with the clock is enough.
        if !self.shows("set") || self.shows("train") {
            cx.open("train", umodo_sdk::How::Best, None, json!(null));
        }
    }

    /// Writes a set down. The answer: whether there is another one to come of this exercise.
    fn finish(&mut self, cx: &mut Cx, t: i64, end: i64, guess: &[&str]) -> bool {
        let done = self.done(cx);
        let Some(l) = self.live.clone() else { return false };
        let Some(todo) = l.todo.get(l.at) else { return false };
        let title = self.title(&todo.exercise);
        let n = done.iter().filter(|s| s.exercise == title).count();
        let plan = self.planned(todo);
        let target = plan.get(n).copied();
        let before = done.iter().rev().find(|s| s.exercise == title);
        let weight = l.weight.or(before.map(|b| b.weight)).or(target.map(|t| t.0.weight)).unwrap_or(0.0);
        let s = Set { t, d: (end - t).max(SECOND), exercise: title, n: n as u32 + 1, reps: target.map(|t| t.0.reps).or(before.map(|b| b.reps)).unwrap_or(10), weight, side: target.map_or("", |t| t.1).into(), target: target.map(|t| t.0), guess: guess.iter().map(|g| g.to_string()).collect(), ..Default::default() };
        let at = self.m.past.add(cx, "training.set", &s.rec());
        if let (Some(live), Some(at)) = (&mut self.live, at) {
            live.last = Some((String::new(), at));
            live.weight = Some(weight);
            live.start = live.start.min(at);
        }
        n + 1 < plan.len()
    }

    pub fn press_start(&mut self, cx: &mut Cx) {
        if self.live.is_none() {
            return self.begin(cx, None);
        }
        let now = self.clock(cx);
        let l = self.live.clone().unwrap_or_default();
        let Some(todo) = l.todo.get(l.at).cloned() else { return cx.toast("dumbbell", "Choose an exercise first") };
        // The set before was never ended: it did its usual pause ago.
        if let Some(t) = l.running {
            let pause = self.m.usual_pause(cx, &self.title(&todo.exercise));
            self.finish(cx, t, (now - pause).max(t + 5 * SECOND), &["d"]);
        }
        if let Some(l) = &mut self.live {
            l.running = Some(now);
            l.pause = None;
        }
        self.typed = None;
        self.keep_live(cx);
    }

    pub fn press_end(&mut self, cx: &mut Cx) {
        let now = self.clock(cx);
        let Some(l) = self.live.clone() else { return };
        let Some(todo) = l.todo.get(l.at).cloned() else { return cx.toast("dumbbell", "Choose an exercise first") };
        let title = self.title(&todo.exercise);
        // Pressed twice by accident.
        if l.running.is_none() && self.done(cx).last().is_some_and(|s| now - s.end() < 2 * SECOND) {
            return;
        }
        let more = match l.running {
            Some(t) => self.finish(cx, t, now, &[]),
            None => {
                // Its start was forgotten: it began as long ago as it usually takes.
                let done = self.done(cx);
                let n = done.iter().filter(|s| s.exercise == title).count();
                let reps = self.planned(&todo).get(n).map_or(10, |t| t.0.reps);
                let t = (now - self.m.usual_tension(cx, &title, reps)).max(done.last().map_or(0, |s| s.end() + SECOND)).min(now - SECOND);
                self.finish(cx, t, now, &["t"])
            }
        };
        let target = self.done(cx).last().and_then(|s| s.target).map_or(0, |t| t.pause as i64 * SECOND);
        let usual = if target > 0 { target } else { self.m.usual_pause(cx, &title) };
        if let Some(l) = &mut self.live {
            l.running = None;
            l.pause = more.then_some((now, usual));
            self.told = (false, false);
        }
        self.typed = None;
        self.keep_live(cx);
    }

    pub fn press(&mut self, cx: &mut Cx) {
        if self.live.as_ref().is_some_and(|l| l.running.is_some()) { self.press_end(cx) } else { self.press_start(cx) }
    }

    pub fn change_set(&mut self, cx: &mut Cx, s: &Set, new: &Set) {
        self.m.past.put(cx, &s.track, s.t, &new.rec());
        if let Some(l) = &mut self.live
            && l.last.as_ref().is_some_and(|x| x.1 == s.t)
        {
            l.last = Some((String::new(), new.t));
        }
    }

    /// The set that ended last.
    fn last_set(&self, cx: &Cx) -> Option<Set> {
        let at = self.live.as_ref()?.last.as_ref()?.1;
        self.done(cx).into_iter().rev().find(|s| s.t == at)
    }

    pub fn go(&mut self, cx: &mut Cx, by: i64) {
        if let Some(l) = &mut self.live {
            let n = (l.at as i64 + by).clamp(0, l.todo.len().max(1) as i64 - 1) as usize;
            if n != l.at {
                l.at = n;
                l.weight = None;
                l.pause = None;
            }
        }
        self.keep_live(cx);
    }

    pub fn heavier(&mut self, cx: &mut Cx, by: f64) {
        let last = self.last_set(cx);
        let Some(l) = &mut self.live else { return };
        let pausing = l.running.is_none();
        let now = l.weight.or(last.as_ref().map(|s| s.weight)).unwrap_or(0.0);
        let w = (now + by).max(0.0);
        l.weight = Some(w);
        if let (true, Some(s)) = (pausing, last) {
            self.change_set(cx, &s, &Set { weight: w, ..s.clone() });
        }
        self.keep_live(cx);
    }

    pub fn end_training(&mut self, cx: &mut Cx) {
        let done = self.done(cx);
        let Some(l) = self.live.take() else { return };
        if let (Some(a), Some(b)) = (done.first(), done.last()) {
            let b = Battery { t: a.t, d: b.end() - a.t, routine: l.routine, regime: l.regime, day: l.day, body: l.body, notes: l.notes, ..Default::default() };
            self.m.past.add(cx, "training.battery", &b.rec());
            cx.toast("party-popper", format!("{} sets in {}", done.len(), duration(b.d as f64)));
        }
        self.keep_live(cx);
    }

    /// Numbers that are typed while no field has the keys are the reps of the last set.
    fn typed_reps(&mut self, ui: &Ui, cx: &mut Cx) {
        if self.live.as_ref().is_none_or(|l| l.running.is_some()) {
            return;
        }
        let digits: String = ('0'..='9').filter(|d| ui.typed(&d.to_string())).collect();
        if digits.is_empty() {
            return;
        }
        let now = std::time::Instant::now();
        let before = self.typed.take().filter(|t| t.1.elapsed().as_secs_f32() < 2.5).map_or(String::new(), |t| t.0);
        let text = format!("{before}{digits}");
        if let (Ok(n), Some(s)) = (text.parse::<u32>(), self.last_set(cx)) {
            self.change_set(cx, &s, &Set { reps: n.min(999), ..s.clone() });
        }
        self.typed = Some((text, now));
    }

    /// Sounds and messages while a pause runs out, and the contexts of the battery. When the next one is due.
    pub fn watch(&mut self, cx: &mut Cx) -> Option<f64> {
        let now = self.clock(cx);
        let l = self.live.as_ref()?;
        let mut next = None;
        if l.running.is_some() {
            let name = l.todo.get(l.at).map_or(String::new(), |t| self.title(&t.exercise));
            cx.context(&format!("training:set/{name}"));
        } else if let Some((from, long)) = l.pause {
            let end = from + long;
            let left = (end - now) / SECOND;
            if left > 0 {
                cx.context(&format!("training:pause/{left}"));
            }
            // Once a second, a moment after the clock has changed.
            next = (end > now - SECOND).then(|| (end - now).rem_euclid(SECOND) as f64 / SECOND as f64 + 0.02);
            if left <= 10 && left > 0 && !self.told.0 {
                self.told.0 = true;
                cx.toast("timer", "10 seconds left");
            }
            if left <= 0 && !self.told.1 {
                self.told = (true, true);
                let _ = cx.call("sound", json!({"name": "done"}));
                cx.remind("bell-ring", "The pause is over", "");
            }
        }
        cx.context(&format!("training:battery/{}", self.live.as_ref().map_or("", |l| &l.routine)));
        next
    }

    // ---- What is seen.

    pub fn train_main(&mut self, ui: &mut Ui, cx: &mut Cx) {
        self.typed_reps(ui, cx);
        let Some(l) = self.live.clone() else {
            let regime = self.m.active();
            let day = regime.as_ref().map(|r| self.m.today(cx, r));
            let r = regime.as_ref().zip(day).and_then(|(r, d)| self.m.days(r).get(d).cloned()).and_then(|r| self.m.items.get(&r).map(|t| t.title().to_string()));
            show::nothing(ui, "dumbbell", "Nobody is training", &r.as_ref().map_or("Today is a day off. You can train anyway.".to_string(), |r| format!("Today's routine is \"{r}\".")));
            ui.vertical_centered(|ui| {
                if ui.add(Btn::new("Start training").icon("play").main().hot("Space")).clicked() {
                    self.begin(cx, None);
                }
                let l: Vec<(String, String)> = self.m.items.of("routine").map(|r| (r.id.clone(), r.title().to_string())).collect();
                let b = ui.add(Btn::new("Another routine").icon("list").arrow());
                pop::menu(&b, |ui| {
                    for (id, t) in &l {
                        if pop::menu_item(ui, "list-checks", t, "").clicked() {
                            self.begin(cx, Some(id));
                        }
                    }
                });
            });
            return;
        };
        let t = theme();
        let Some(todo) = l.todo.get(l.at).cloned() else {
            show::nothing(ui, "dumbbell", "No exercise yet", "Add one under Routine, at the left.");
            return;
        };
        let title = self.title(&todo.exercise);
        let icon = self.m.items.get(&todo.exercise).map_or("dumbbell".into(), |e| if e.text("icon").is_empty() { "dumbbell".to_string() } else { e.text("icon").to_string() });
        let done: Vec<Set> = self.done(cx).into_iter().filter(|s| s.exercise == title).collect();
        let sessions = self.m.sessions(cx);
        let last = sessions.iter().rev().find(|s| s.exercise == title && s.end() < l.start);
        scroll_y(ui, "train", |ui| {
            // On a phone, the clock and its buttons come first.
            if ui.available_width() < 470.0 {
                ui.push_id("clock", |ui| self.set_panel(ui, cx, false));
                ui.add_space(10.0);
            }
            row(ui, |ui| {
                if ui.available_width() > 520.0 {
                    let (r, _) = ui.allocate_exact_size(vec2(150.0, 104.0), Sense::hover());
                    ui.painter().rect_filled(r, 8.0, t.c.raised);
                    ui.painter().icon(r.center(), &icon, 52.0, t.c.accent_2_light);
                }
                ui.vertical(|ui| {
                    let wide = ui.available_width();
                    let (r, _) = ui.allocate_exact_size(vec2(wide, 32.0), Sense::hover());
                    ui.painter().text_in(r.left_center(), Align2::LEFT_CENTER, &title, t.strong().size(24.0), t.c.text_strong, wide);
                    let now = cx.now();
                    ui.ent("history", &last.map_or("The first time".to_string(), |s| format!("Last time: {}, on {}", s.say(), say(day_of(s.start(), &now), day_of(now.at, &now)))));
                    let notes = self.m.items.get(&todo.exercise).map_or(String::new(), |e| e.text("notes").to_string());
                    if let Some(s) = later(ui, ("notes", &todo.exercise), &notes, |f| f.faint("Notes, which stay with the exercise").lines(2).wide(wide)) {
                        self.m.items.set(cx, &todo.exercise, "notes", json!(s));
                    }
                });
            });
            ui.add_space(8.0);
            self.sets_table(ui, cx, &todo, &title, &done);
        });
    }

    /// One row for each set, those to come too.
    fn sets_table(&mut self, ui: &mut Ui, cx: &mut Cx, todo: &Todo, title: &str, done: &[Set]) {
        let plan = self.planned(todo);
        let side = |s: &str| if s.is_empty() { String::new() } else { format!(" {s}") };
        let turns = self.turns(&todo.exercise);
        let target = |t: &Target| if t.reps == 0 { String::new() } else { format!("{} × {}", t.reps, kg(t.weight)) };
        let mut rows: Vec<Vec<String>> = done.iter().enumerate().map(|(n, s)| {
            let pause = done.get(n + 1).map(|x| (x.t - s.end()) / SECOND);
            let g = |k: &str| if s.guess.iter().any(|x| x == k) { "~" } else { "" };
            let no = if turns { n / 2 + 1 } else { n + 1 };
            vec![format!("{no}{}", side(&s.side)), s.target.as_ref().map(target).unwrap_or_default(), s.reps.to_string(), kg(s.weight), format!("{}{}", if s.guess.is_empty() { "" } else { "~" }, clock(s.d / SECOND)), pause.map_or(String::new(), |p| format!("{}{}", g("d"), clock(p)))]
        }).collect();
        for (n, (t, s)) in plan.iter().enumerate().skip(done.len()) {
            rows.push(vec![format!("{}{}", if turns { n / 2 + 1 } else { n + 1 }, side(s)), target(t), String::new(), String::new(), String::new(), String::new()]);
        }
        let cells = [Cell::new("Set", 76.0).says(), Cell::new("Target", 1.0).says(), Cell::new("Reps", 1.0).number(), Cell::new("Weight", 1.0).number(), Cell::new("Tension", 1.0).says(), Cell::new("Pause", 1.0).says()];
        let id = Id::new(("sets", title));
        match (Rows { id, cells: &cells, total: None, fits: &|_, _| vec![] }).show(ui, &rows) {
            Some(RowDid::Set(r, c, text)) => {
                let v: Option<f64> = text.trim().replace(',', ".").parse().ok();
                if let (Some(s), Some(v)) = (done.get(r), v) {
                    let mut x = s.clone();
                    if c == 2 { x.reps = v.max(0.0) as u32 } else { x.weight = v.max(0.0) }
                    self.change_set(cx, s, &x);
                } else if let Some(v) = v {
                    // Typed in a row to come: a set that was forgotten, which was right before.
                    let now = self.clock(cx);
                    let tension = self.m.usual_tension(cx, title, if c == 2 { v as u32 } else { 10 });
                    let from = (now - tension).max(done.last().map_or(0, |s| s.end() + SECOND));
                    self.finish(cx, from, from + tension, &["t", "d"]);
                    if let Some(s) = self.last_set(cx) {
                        let x = if c == 2 { Set { reps: v as u32, ..s.clone() } } else { Set { weight: v, ..s.clone() } };
                        self.change_set(cx, &s, &x);
                    }
                    self.keep_live(cx);
                }
            }
            Some(RowDid::Gone(r)) => if let Some(s) = done.get(r) {
                self.m.past.drop(cx, &s.track, s.t);
            },
            _ => {}
        }
        if done.iter().any(|s| !s.guess.is_empty()) {
            ui.faint("~ is a guess, since a button was forgotten.");
        }
    }

    pub fn routine_panel(&mut self, ui: &mut Ui, cx: &mut Cx) {
        let t = theme();
        let Some(l) = self.live.clone() else {
            ui.faint("The exercises of a training stand here.");
            return;
        };
        let done = self.done(cx);
        ui.faint(&format!("{} of {}", (l.at + 1).min(l.todo.len()), l.todo.len()));
        let mut go = None;
        let mut order = None;
        let mut gone = None;
        for (n, x) in l.todo.iter().enumerate() {
            let title = self.title(&x.exercise);
            let k = done.iter().filter(|s| s.exercise == title).count();
            let of = self.planned(x).len();
            let (icon, c) = if k >= of && of > 0 { ("circle-check", t.c.accent) } else if k > 0 { ("circle-dot", t.c.support) } else { ("circle", t.c.muted) };
            let r = ui.push_id(n, |ui| show::line(&title).icon(icon).ink(c).right(format!("{k} of {of}")).on(n == l.at).drag().high(28.0).show(ui)).inner;
            if r.clicked() {
                go = Some(n);
            }
            r.carries(Load { kind: "training-todo".into(), icon: "dumbbell".into(), text: title.clone(), items: vec![n.to_string()], ..Default::default() });
            if let Some(from) = r.takes(&["training-todo"]).and_then(|l| l.items.first()?.parse::<usize>().ok()) {
                order = Some((from, n));
            }
            let r = r.tip(say_sets(&self.m.sets_of(x)));
            pop::context_menu(&r, |ui| {
                if pop::menu_item(ui, "x", "Leave it out today", "").clicked() {
                    gone = Some(n);
                }
            });
        }
        if let Some((n, to)) = order
            && let Some(live) = &mut self.live
            && n != to && n < live.todo.len()
        {
            let x = live.todo.remove(n);
            live.todo.insert(to, x);
            live.at = if live.at == n { to } else if n < live.at && to >= live.at { live.at - 1 } else if n > live.at && to <= live.at { live.at + 1 } else { live.at };
            self.keep_live(cx);
        }
        if let (Some(n), Some(live)) = (gone, &mut self.live) {
            live.todo.remove(n);
            live.at = live.at.min(live.todo.len().saturating_sub(1));
            self.keep_live(cx);
        }
        if let Some(n) = go {
            self.go(cx, n as i64 - l.at as i64);
        }
        ui.add_space(4.0);
        let b = ui.add(Btn::new("Another exercise").icon("plus").arrow());
        let mut add = None;
        pop::menu(&b, |ui| self.exercise_menu(ui, &mut add));
        if let (Some(id), Some(live)) = (add, &mut self.live) {
            live.todo.push(Todo { exercise: id, sets: vec![] });
            live.at = live.todo.len() - 1;
            live.weight = None;
            self.keep_live(cx);
        }
    }

    pub fn exercise_menu(&self, ui: &mut Ui, out: &mut Option<String>) {
        let mut l: Vec<(String, String)> = self.m.items.of("exercise").map(|e| (e.id.clone(), e.title().to_string())).collect();
        l.sort_by_key(|x| x.1.to_lowercase());
        scroll_y(ui, "exercises", |ui| {
            for (id, t) in l {
                if pop::menu_item(ui, "dumbbell", &t, "").clicked() {
                    *out = Some(id);
                }
            }
        });
    }

    /// The circle, the two buttons, reps and weight.
    /// `typed`: numbers that are written anywhere in this view are for the set that ended last.
    pub fn set_panel(&mut self, ui: &mut Ui, cx: &mut Cx, typed: bool) {
        if typed {
            self.typed_reps(ui, cx);
        }
        let t = theme();
        let Some(l) = self.live.clone() else {
            ui.vertical_centered(|ui| {
                ui.add_space(12.0);
                if ui.add(Btn::new("Start training").icon("play").main().hot("Space")).clicked() {
                    self.begin(cx, None);
                }
            });
            return;
        };
        let now = self.clock(cx);
        let todo = l.todo.get(l.at).cloned().unwrap_or_default();
        let title = self.title(&todo.exercise);
        let done: Vec<Set> = self.done(cx).into_iter().filter(|s| s.exercise == title).collect();
        let plan = self.planned(&todo);
        let n = if l.running.is_some() || done.is_empty() { done.len() + 1 } else { done.len() };
        ends(ui, |ui| ui.strong_text(&title), |ui| { ui.faint(&format!("Set {} of {}", n.min(plan.len().max(1)), plan.len().max(n))); });
        let size = ui.available_width().min(190.0);
        // The core lets it go on.
        let c = if let Some(a) = l.running {
            let usual = self.m.usual_tension(cx, &title, plan.get(done.len()).map_or(10, |p| p.0.reps));
            show::Clock::up((now - a) / 1000).ring(size, usual / 1000).says("Tension").color(t.c.support)
        } else if let Some((a, long)) = l.pause {
            show::Clock::left((a + long - now) / 1000).ring(size, long / 1000).says("Pause").over("The pause is over").color(t.c.accent).soon(10_000, t.c.star)
        } else {
            show::Clock::at(0).ring(size, 0).text(if done.len() >= plan.len() && !plan.is_empty() { "Done" } else { "Ready" }).color(t.c.muted)
        };
        ui.vertical_centered(|ui| c.show(ui));
        ui.add_space(8.0);
        let half = (ui.available_width() - 6.0) / 2.0;
        ui.group(Group::default().how("row"), |ui| {
            ui.gap(6.0, 4.0);
            let run = l.running.is_some();
            let a = Btn::new("Start").icon("play").wide(half).high(40.0).tip("Start the set (Space)");
            if ui.add(if run { a } else { a.main() }).clicked() {
                self.press_start(cx);
            }
            let b = Btn::new("End").icon("square").wide(half).high(40.0).tip("End the set and start the pause (Space)");
            if ui.add(if run { b.main() } else { b }).clicked() {
                self.press_end(cx);
            }
        });
        // The numbers of the set that ended last, or of the one under way.
        let last = self.last_set(cx).filter(|s| s.exercise == title && l.running.is_none());
        let mut reps = last.as_ref().map_or(plan.get(done.len()).map_or(10, |p| p.0.reps), |s| s.reps) as f64;
        let mut weight = l.weight.or(last.as_ref().map(|s| s.weight)).or(done.last().map(|s| s.weight)).or(plan.first().map(|p| p.0.weight)).unwrap_or(0.0);
        let was = (reps, weight);
        row(ui, |ui| {
            ui.faint("Reps");
            ui.only_if(last.is_some(), |ui| ui.add(Num::new(&mut reps).step(1.0).range(0.0, 999.0).tip(if last.is_some() { "Of the set that just ended. You can also just type the number" } else { "Once the set has ended" })));
            ui.faint("Weight");
            ui.add(Num::new(&mut weight).step(0.5).range(0.0, 999.0).unit("kg").tip("Alt+D and Alt+A"));
        });
        if (reps, weight) != was {
            if let Some(s) = &last {
                self.change_set(cx, s, &Set { reps: reps as u32, weight, ..s.clone() });
            }
            if let Some(l) = &mut self.live {
                l.weight = Some(weight);
            }
            self.keep_live(cx);
        }
        if let Some(s) = last.filter(|s| !s.guess.is_empty()) {
            let start = s.guess.iter().any(|g| g == "t");
            ui.ent("circle-help", &if start { format!("Its start is a guess: {} before the end", clock(s.d / SECOND)) } else { format!("Its end is a guess: {} after the start", clock(s.d / SECOND)) });
            row(ui, |ui| {
                let mut ms = s.d / 1000;
                if TimeBox::new(&mut ms).duration().seconds().tip("How long it took").show(ui).changed() {
                    let d = ms.max(1000) * 1000;
                    let x = if start { Set { t: s.end() - d, d, guess: vec![], ..s.clone() } } else { Set { d, guess: vec![], ..s.clone() } };
                    self.change_set(cx, &s, &x);
                }
                if ui.btn("check", "Keep", "It is right as it is").clicked() {
                    self.change_set(cx, &s, &Set { guess: vec![], ..s.clone() });
                }
            });
        }
        ui.add_space(4.0);
        let pressed: std::cell::Cell<&str> = Default::default();
        ends(ui, |ui| {
            let b = ui.add(Btn::new("Add").icon("plus").arrow().tip("A set that was forgotten, or one more"));
            pop::menu(&b, |ui| {
                if pop::menu_item(ui, "history", "One that was forgotten, right before", "N").clicked() {
                    pressed.set("forgotten");
                }
                if pop::menu_item(ui, "plus", "One more than planned", "").clicked() {
                    pressed.set("more");
                }
            });
        }, |ui| {
            if ui.add(Btn::new("Next exercise").icon("skip-forward").hot("S").tip("The next one of today")).clicked() {
                pressed.set("next");
            }
        });
        match pressed.get() {
            "forgotten" => self.forgotten(cx),
            "more" => self.one_more(cx),
            "next" => self.go(cx, 1),
            _ => {}
        }
    }

    pub fn forgotten(&mut self, cx: &mut Cx) {
        let now = self.clock(cx);
        let Some(l) = self.live.clone() else { return };
        let title = l.todo.get(l.at).map_or(String::new(), |t| self.title(&t.exercise));
        let long = self.m.usual_tension(cx, &title, 10);
        let after = self.done(cx).last().map_or(0, |s| s.end() + SECOND);
        self.finish(cx, (now - long).max(after), now, &["t", "d"]);
        self.keep_live(cx);
    }

    pub fn one_more(&mut self, cx: &mut Cx) {
        let sets = self.live.as_ref().and_then(|l| l.todo.get(l.at)).map(|t| self.m.sets_of(t)).unwrap_or_default();
        if let Some(t) = self.live.as_mut().and_then(|l| l.todo.get_mut(l.at)) {
            t.sets = sets;
            t.sets.push(t.sets.last().copied().unwrap_or(Target { reps: 10, weight: 0.0, pause: 90 }));
        }
        self.keep_live(cx);
    }

    pub fn battery_panel(&mut self, ui: &mut Ui, cx: &mut Cx) {
        let now = self.clock(cx);
        let done = self.done(cx);
        let Some(mut l) = self.live.clone() else {
            ui.faint("Nobody is training.");
            return;
        };
        let was = l.clone();
        ui.strong_text(if l.routine.is_empty() { "Training" } else { &l.routine });
        ui.ent("timer", &format!("{} so far", duration((now - l.start) as f64)));
        ui.ctx().request_repaint_after_secs(20.0);
        ui.ent("layers", &format!("{} set{}, {} kg moved", done.len(), if done.len() == 1 { "" } else { "s" }, kg(done.iter().fold(0.0, |a, s| a + s.reps as f64 * s.weight).round())));
        row(ui, |ui| {
            ui.faint("Body weight");
            let mut b = l.body.unwrap_or(0.0);
            if ui.add(Num::new(&mut b).step(0.1).range(0.0, 400.0).unit("kg").tip("Starts at the last one that Mofoods knows")).changed() {
                l.body = (b > 0.0).then_some(b);
            }
        });
        Field::new(&mut l.notes).faint("Notes").lines(4).wide(ui.available_width()).show(ui);
        if l != was {
            let typing = l.notes != was.notes;
            self.live = Some(l);
            // Typed letters are kept with the next press of a button.
            if !typing {
                self.keep_live(cx);
            }
        }
        ui.add_space(6.0);
        if ui.add(Btn::new("End training").icon("flag").hot("Ctrl+Enter").wide(ui.available_width()).tip("Writes the battery down")).clicked() {
            self.end_training(cx);
        }
        let missing: usize = self.live.as_ref().map_or(0, |l| l.todo.iter().map(|t| self.planned(t).len()).sum::<usize>().saturating_sub(done.len()));
        if missing > 0 && self.live.is_some() {
            ui.faint(&format!("{missing} planned sets are left."));
        }
    }

    /// No set for a long time: whether that is still the same battery.
    pub fn ask_old(&mut self, ui: &mut Ui, cx: &mut Cx) {
        let now = self.clock(cx);
        let Some(l) = &self.live else { return };
        let last = self.done(cx).last().map_or(l.start, |s| s.end());
        if l.running.is_some() || now - last < 90 * MINUTE || self.asked == last {
            return;
        }
        let mut done = None;
        let p = Pop::quick("old-battery").wide(300.0).show(ui.ctx(), |ui| {
            ui.head("circle-help", "Is this still the same training?");
            ui.faint(&format!("The last set was {} ago.", duration((now - last) as f64)));
            if ui.add(Btn::new("End it with the last set").wide(ui.available_width()).main()).clicked() {
                done = Some(true);
            }
            if ui.add(Btn::new("Go on").wide(ui.available_width())).clicked() {
                done = Some(false);
            }
        });
        match done {
            Some(true) => self.end_training(cx),
            Some(false) => self.asked = last,
            None if p.ended.is_some() => self.asked = last,
            _ => {}
        }
    }
}
