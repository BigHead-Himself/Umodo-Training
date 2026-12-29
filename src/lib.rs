//! Training: which exercise is done when, and every set that was done, to the millisecond.

pub mod editor;
pub mod model;
pub mod schedule;
pub mod train;

use crate::model::{Model, Set, say_sets};
use crate::train::Live;
use egui::Ui;
use metalcore::{Theme, th};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use trakore::SECOND;
use umodo_explore::{Did, Explorer, Explores, InfoKind, Item, Kind, Listed, Saved, Shared, Shown};
use umodo_formats::time::utc_text;
use umodo_formats::types::info::ViewKind;
use umodo_sdk::{App, Area, AreaKind, Command, Context, Cx, Division, Edge, How, Manifest, Panel, Run, Section, View};

pub struct Training {
    pub m: Model,
    ex: Explores,
    list: Shared,
    listed: u64,
    /// Areas of training, by their kind.
    kinds: BTreeMap<Area, String>,
    pub live: Option<Live>,
    pub theme: Theme,
    pub born: std::time::Instant,
    /// What the editor shows: the id of a thing, "session@…", "battery@…" or "<routine>#2".
    pub chosen: Option<String>,
    pub first_day: usize,
    typed: Option<(String, std::time::Instant)>,
    told: (bool, bool),
    asked: i64,
}

fn list() -> Listed {
    let time = |n: &str, t: &str| InfoKind::new(n, t, "clock", Shown::Time);
    let num = |n: &str, t: &str, i: &str, u: &str| InfoKind::new(n, t, i, Shown::Number(u.into()));
    Listed::new(
        vec![
            Kind::new("regime", "Regimes", "calendar-range", "Which routine is done on which day"),
            Kind::new("routine", "Routines", "list-checks", "Exercises that are done one after the other"),
            Kind::new("exercise", "Exercises", "dumbbell", "What is done, and with which weight"),
            Kind::new("session", "Sessions", "history", "All sets of one exercise in a row"),
            Kind::new("battery", "Batteries", "layers", "Sessions that follow each other: a whole training"),
        ],
        vec![
            time("start", "Date"),
            InfoKind::text("exercise", "Exercise", "dumbbell").filter(),
            InfoKind::new("duration", "Duration", "timer", Shown::Duration),
            num("sets", "Sets", "layers", ""),
            num("reps", "Reps", "hash", ""),
            num("weight", "Weight", "weight", "kg"),
            InfoKind::new("pause", "Pause", "pause", Shown::Duration),
            InfoKind::new("tension", "Tension", "activity", Shown::Duration),
            InfoKind::text("each", "Each set", "list").wide(180.0),
            num("volume", "Moved", "weight", "kg"),
            InfoKind::new("muscles", "Muscles", "biceps-flexed", Shown::Tags).filter(),
            num("load", "Load", "flame", ""),
            InfoKind::new("needs", "Needs", "dumbbell", Shown::Tags).filter(),
            InfoKind::text("plan", "Plan", "target").wide(240.0),
            time("last", "Last done"),
            InfoKind::text("regime", "Regime", "calendar-range").unseen(),
            num("body", "Body weight", "scale", "kg"),
            InfoKind::text("notes", "Notes", "text").wide(200.0),
        ],
        &[],
    )
}

fn seeks() -> Vec<Saved> {
    vec![
        Saved::new("Schedule", "calendar-range", ViewKind::Table, "", "").extra("schedule").about("The active regime, day by day"),
        Saved::new("Sessions", "history", ViewKind::Table, "@session", "start;each;reps;weight;pause;tension;duration;volume").sort("-start").group("exercise").about("Every session, by exercise"),
        Saved::new("Batteries", "layers", ViewKind::Table, "@battery", "start;duration;sets;volume;body;notes").sort("-start").about("Every training"),
        Saved::new("Exercises", "dumbbell", ViewKind::Cards, "@exercise", "muscles;plan;last;load").about("What there is to choose from"),
        Saved::new("Progress", "chart-line", ViewKind::Lines, "@session", "start;reps;weight").axes("start", "weight").color("exercise").about("How the weight went up, or not"),
        Saved::new("Muscles", "heart-pulse", ViewKind::Table, "", "").extra("muscles").about("Which muscles had how much, week by week"),
    ]
}

pub fn app() -> Box<dyn App> {
    let l: Shared = Rc::new(RefCell::new(list()));
    let shared = l.clone();
    Box::new(Training {
        m: Model::default(),
        ex: Explores::new(&["explore"], move |_, shelf, pics| {
            let mut e = Explorer::new(Box::new(shared.clone()), shelf, pics);
            e.new = Some(("Start training".into(), "With today's routine".into()));
            e.extra = vec![("schedule".into(), "Schedule".into(), "calendar-range".into()), ("muscles".into(), "Muscles".into(), "heart-pulse".into())];
            e.nothing = ("Nothing yet".into(), "Every set you do shows up here.".into());
            e
        }),
        list: l,
        listed: u64::MAX,
        kinds: BTreeMap::new(),
        live: None,
        theme: Theme::default(),
        born: std::time::Instant::now(),
        chosen: None,
        first_day: 0,
        typed: None,
        told: (true, true),
        asked: 0,
    })
}

impl Training {
    /// Whether an area of this kind is open.
    pub fn shows(&self, kind: &str) -> bool {
        self.kinds.values().any(|k| k == kind)
    }

    pub fn choose(&mut self, area: Area, id: &str) {
        self.chosen = Some(id.into());
        if let Some(e) = self.ex.get(area) {
            e.pick(id);
        }
    }

    fn fill(&mut self, cx: &Cx) {
        let mark = self.m.mark();
        if self.listed == mark {
            return;
        }
        self.listed = mark;
        let sessions = self.m.sessions(cx);
        let mut l = vec![];
        for x in self.m.items.all() {
            let i = match x.kind.as_str() {
                "exercise" => {
                    let mut i = Item::new("exercise", &x.id, x.title(), if x.text("icon").is_empty() { "dumbbell" } else { x.text("icon") }).hue(5.0).info("plan", json!(say_sets(&self.m.targets(&x.id))));
                    for k in ["muscles", "load", "needs", "notes"] {
                        if !x.whole(k).is_null() {
                            i = i.info(k, x.whole(k).clone());
                        }
                    }
                    let own: Vec<_> = sessions.iter().filter(|s| s.exercise == x.title()).collect();
                    if let Some(s) = own.last() {
                        i = i.info("last", json!(utc_text(s.start()))).info("weight", json!(s.weight())).info("each", json!(s.say()));
                    }
                    i.info("sets", json!(own.iter().map(|s| s.sets.len()).sum::<usize>()))
                }
                "routine" => {
                    let p = self.m.plan(&x.id);
                    let names: Vec<&str> = p.iter().filter_map(|t| self.m.items.get(&t.exercise)).map(|e| e.title()).collect();
                    Item::new("routine", &x.id, x.title(), "list-checks").hue(210.0).info("plan", json!(names.join(", "))).info("load", json!(p.iter().fold(0.0, |a, t| a + self.m.load(&t.exercise)))).info("sets", json!(p.iter().map(|t| self.planned(t).len()).sum::<usize>()))
                }
                _ => {
                    let days: Vec<String> = self.m.days(&x.id).iter().map(|d| self.m.items.get(d).map_or("off".to_string(), |r| r.title().to_string())).collect();
                    Item::new("regime", &x.id, x.title(), "calendar-range").hue(160.0).info("plan", json!(days.join(", ")))
                }
            };
            l.push(i);
        }
        for s in &sessions {
            let muscles = self.m.exercise(&s.exercise).map(|e| e.list("muscles")).unwrap_or_default();
            l.push(Item::new("session", format!("session@{}", s.start()), &s.exercise, "history").hue(umodo_explore::views::hue_of(&s.exercise)).info("exercise", json!(s.exercise)).info("start", json!(utc_text(s.start()))).info("duration", json!((s.end() - s.start()) / SECOND)).info("sets", json!(s.sets.len())).info("reps", json!((s.reps() * 10.0).round() / 10.0)).info("weight", json!((s.weight() * 10.0).round() / 10.0)).info("pause", json!(s.pause().round())).info("tension", json!(s.tension().round())).info("each", json!(s.say())).info("volume", json!(s.volume().round())).info("muscles", json!(muscles)));
        }
        let sets = self.m.sets(cx);
        for b in self.m.batteries(cx) {
            let own: Vec<&Set> = sets.iter().filter(|s| s.t >= b.t && s.t <= b.t + b.d).collect();
            let mut i = Item::new("battery", format!("battery@{}#{}", b.track, b.t), if b.routine.is_empty() { "Training" } else { &b.routine }, "layers").hue(45.0).info("start", json!(utc_text(b.t))).info("duration", json!(b.d / SECOND)).info("sets", json!(own.len())).info("volume", json!(own.iter().map(|s| s.reps as f64 * s.weight).sum::<f64>().round())).info("regime", json!(b.regime));
            if let Some(w) = b.body {
                i = i.info("body", json!(w));
            }
            if !b.notes.is_empty() {
                i = i.info("notes", json!(b.notes));
            }
            l.push(i);
        }
        self.list.borrow_mut().set(l);
    }

    fn is_training(&self, a: Option<Area>) -> bool {
        a.and_then(|a| self.kinds.get(&a)).is_some_and(|k| k != "explore")
    }
}

impl App for Training {
    fn manifest(&self) -> Manifest {
        let mut sections = umodo_explore::sections();
        sections.extend([
            Section::new("editor", "Editor", "pencil", "Everything about the selected exercise, session or battery").fills(),
            Section::new("routine", "Routine", "list-checks", "The exercises of today, one after the other").fills(),
            Section::new("set", "Set", "timer", "The clock, and the two buttons"),
            Section::new("battery", "Battery", "layers", "This training as a whole"),
        ]);
        let mut explore = umodo_explore::area("explore", "Explore", "dumbbell", "Regimes, routines, exercises, and everything that was done", &[], &["editor"]).up();
        for p in explore.panels.iter_mut().filter(|p| p.edge == Edge::Left) {
            *p = std::mem::take(p).closed();
        }
        let c = |name: &str, title: &str, icon: &str, keys: &[&str], area: &str| Command::new(name, title, icon, keys).area(area).group("Training");
        let mut cmds = vec![];
        for a in ["train", "set"] {
            cmds.extend([
                c("press", "Start or end a set", "play", &["Space"], a),
                c("heavier", "More weight", "plus", &["Alt+D"], a),
                c("lighter", "Less weight", "minus", &["Alt+A"], a),
                c("exercise-previous", "Previous exercise", "arrow-up", &["W", "Up"], a).quiet(),
                c("exercise-next", "Next exercise", "arrow-down", &["S", "Down"], a).quiet(),
                c("forgotten", "Add a set that was forgotten", "plus", &["N"], a),
                c("drop-set", "Delete the last set", "x", &["X", "Delete"], a),
                c("end", "End training", "flag", &["Ctrl+Enter"], a),
            ]);
        }
        cmds.push(Command::new("start", "Start training", "play", &["Ctrl+T"]).group("Training").about("With today's routine"));
        cmds.push(Command::new("toggle-set", "Show or hide the set's clock", "timer", &["CapsLock+B"]).everywhere().group("Training").about("A small window with the clock and the two buttons, over whatever app is in front"));
        cmds.extend(umodo_explore::commands(&["explore"]));
        cmds.push(Command::new("undo", "Take the last change back", "undo-2", &["Ctrl+Z"]).group("Edit"));
        let mut contexts = umodo_explore::contexts();
        contexts.extend([
            Context::new("training:battery", "A training is under way", "Its value is the routine"),
            Context::new("training:set", "A set is under way", "Its value is the exercise"),
            Context::new("training:pause", "The pause between two sets", "Its value is how many seconds are left"),
        ]);
        Manifest {
            areas: vec![
                explore,
                AreaKind::new("train", "Train", "timer", "What to look at while training")
                    .panel(Panel::at(Edge::Left).with(Division::new(230.0, &["routine"])))
                    .panel(Panel::at(Edge::Right).with(Division::new(280.0, &["set", "battery"]))),
                AreaKind::new("set", "Set", "timer", "The clock and the two buttons").hidden().bare().sized(300.0, 230.0),
            ],
            sections,
            commands: cmds,
            contexts,
            tips: vec!["Space starts a set, and ends it. Then just type how many it were.".into(), "Forgot a button? Press the next one anyway: the missing moment is guessed from your last trainings.".into(), "Drag an exercise to another day to move it there.".into()],
            awake: true,
            ..Manifest::new("training", "Training", "dumbbell", 5.0, "Exercise planning and logging")
        }
    }

    fn start(&mut self, cx: &mut Cx) {
        let folder = cx.call("folder", json!({"of": "stuff"})).ok().and_then(|v| v.as_str().map(|s| std::path::Path::new(s).join("assets/seeks/training")));
        self.ex.shelve(folder.as_deref(), seeks());
        self.event(cx, "settings", &Value::Null);
        // Pauses run out without anybody touching anything.
        let w = cx.waker.clone();
        std::thread::spawn(move || loop {
            std::thread::sleep(std::time::Duration::from_secs(1));
            w.wake();
        });
    }

    fn event(&mut self, cx: &mut Cx, name: &str, with: &Value) {
        self.m.past.event(name, with);
        self.m.items.event(name);
        if name == "settings"
            && let Ok(v) = cx.call("settings", Value::Null)
        {
            self.live = serde_json::from_value(v["live"].clone()).ok().flatten();
        }
    }

    fn open(&mut self, cx: &mut Cx, a: Area, kind: &str, state: &Value) {
        self.m.items.keep(cx);
        self.kinds.insert(a, kind.into());
        self.ex.open(a, kind, state);
        if let Some(s) = state["thing"].as_str() {
            self.chosen = Some(s.into());
        }
    }

    fn close(&mut self, _: &mut Cx, a: Area) {
        self.kinds.remove(&a);
        self.ex.close(a);
    }

    fn save(&self, a: Area) -> Value {
        self.ex.save(a)
    }

    fn tick(&mut self, cx: &mut Cx) {
        self.m.items.keep(cx);
    }

    fn beat(&mut self, cx: &mut Cx) -> Option<f64> {
        self.m.items.keep(cx);
        self.watch(cx)
    }

    fn view(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        self.theme = (*th(ui)).clone();
        let a = v.area;
        match (self.kinds.get(&a).map(String::as_str), v.section()) {
            (Some("train"), "") => {
                self.train_main(ui, cx, v.focus);
                self.ask_old(ui, cx);
            }
            (Some("set"), "") => self.set_panel(ui, cx, v.focus),
            (Some("train"), "routine") => self.routine_panel(ui, cx),
            (Some("train"), "set") => self.set_panel(ui, cx, false),
            (Some("train"), "battery") => self.battery_panel(ui, cx),
            (_, "editor") => self.editor(ui, cx, a),
            _ => {
                self.fill(cx);
                if !self.ex.view(ui, cx, v) && v.is_main() {
                    match self.ex.get(a).and_then(|e| e.custom.clone()).as_deref() {
                        Some("muscles") => self.muscles_view(ui, cx),
                        _ => self.schedule(ui, cx, a),
                    }
                }
                for (area, d) in self.ex.did(cx) {
                    match d {
                        Did::Picked => if let Some(i) = self.ex.active(Some(area)) { self.chosen = Some(i.id.clone()) },
                        Did::Open(i, _) => {
                            self.chosen = Some(i.id.clone());
                            cx.say(umodo_sdk::Say::Section { area, name: "editor".into(), show: Some(true) });
                        }
                        Did::Act(n, _) if n == "new" => self.begin(cx, None),
                        Did::Act(n, l) if n == "delete" => {
                            let ids: Vec<String> = l.iter().filter(|i| self.m.items.get(&i.id).is_some()).map(|i| i.id.clone()).collect();
                            self.m.items.remove(cx, &ids, "What was deleted");
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    fn run(&mut self, cx: &mut Cx, r: &Run) -> bool {
        match r.command.as_str() {
            "undo" => {
                if !self.m.items.undo(cx) {
                    cx.toast("undo-2", "There is nothing to take back");
                }
            }
            "start" => self.begin(cx, None),
            "toggle-set" => {
                match self.kinds.iter().find(|k| k.1 == "set").map(|k| *k.0) {
                    Some(a) => cx.say(umodo_sdk::Say::Close(a)),
                    None => cx.open("set", How::PopUp, None, Value::Null),
                }
            }
            "press" => self.press(cx),
            "press-start" => self.press_start(cx),
            "press-end" => self.press_end(cx),
            "heavier" => self.heavier(cx, 2.5),
            "lighter" => self.heavier(cx, -2.5),
            "exercise-previous" if self.is_training(r.area) || self.live.is_some() => self.go(cx, -1),
            "exercise-next" if self.is_training(r.area) || self.live.is_some() => self.go(cx, 1),
            "forgotten" => self.forgotten(cx),
            "drop-set" => if let Some(s) = self.done(cx).last().cloned() { self.m.past.drop(cx, &s.track, s.t) },
            "end" => self.end_training(cx),
            "new" => {
                let (Some(a), Some(k)) = (r.area.or(self.kinds.keys().next().copied()), r.args.get("kind").as_str().map(String::from)) else { return false };
                self.new_thing(cx, a, &k);
            }
            _ => return self.ex.run(cx, r),
        }
        true
    }
}
