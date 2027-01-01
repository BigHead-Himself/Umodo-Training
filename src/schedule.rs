//! The active regime: a column for each day, with its exercises as cards. And which muscles had how much, week by week.

use crate::Training;
use crate::model::{Todo, obj, say_sets};
use serde_json::{Value, json};
use std::cell::Cell;
use umodo_formats::types::record::DAY;
use umodo_formats::words::day::{MONTHS, WHOLE_DAYS, add_days, days_between, monday, say};
use umodo_sdk::color::theme;
use umodo_sdk::kit::day_of;
use umodo_sdk::parts::kit::heat;
use umodo_sdk::parts::{Btn, Choice, Columns, Drop, ends, pop, scroll_y, show, toggle};
use umodo_sdk::ui::Ui;
use umodo_sdk::{Area, Cx, Load};

impl Training {
    pub fn put_plan(&mut self, cx: &mut Cx, routine: &str, l: &[Todo]) {
        self.m.items.put(cx, routine, obj(json!({"plan": {"exercises": l}})), "The routine is as before");
    }

    pub fn put_days(&mut self, cx: &mut Cx, regime: &str, days: &[String], weekday: bool) {
        self.m.items.put(cx, regime, obj(json!({"plan": {"by": if weekday { "weekday" } else { "turns" }, "days": days}})), "The regime is as before");
    }

    pub fn schedule(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area) {
        let l: Vec<(String, String)> = self.m.items.of("regime").map(|r| (r.id.clone(), r.title().to_string())).collect();
        let Some(id) = self.m.active() else {
            show::nothing(ui, "calendar-range", "There is no regime yet", "A regime says which routine is done on which day.");
            ui.vertical_centered(|ui| if ui.add(Btn::new("New regime").icon("plus").main()).clicked() { self.new_thing(cx, area, "regime"); });
            return;
        };
        let mut weekday = self.m.by_weekday(&id);
        let mut days = self.m.days(&id);
        if weekday {
            days.resize(7, String::new());
        }
        let today = self.m.today(cx, &id);
        let mut n = l.iter().position(|x| x.0 == id);
        let mut by = usize::from(!weekday);
        let (was, started) = ((n, by), Cell::new(false));
        ends(ui, |ui| {
            Drop::new(l.iter().map(|x| Choice::new("", x.1.as_str()))).icon("calendar-range").tip("The regime that is followed").show(ui, &mut n);
            toggle::cycle(ui, &mut by, &[("calendar-days", "By weekday", "Each day of the week has its routine"), ("repeat", "Day after day", "It goes on where you left off, however long ago that was")]);
        }, |ui| {
            let text = if self.live.is_some() { "Go on training" } else { "Start today's" };
            started.set(ui.add(Btn::new(text).icon("play").main().tip(if days.get(today).is_none_or(|d| d.is_empty()) { "Today is a day off, but nobody minds" } else { "With today's routine" })).clicked());
        });
        if n != was.0 && let Some(n) = n {
            let all: Vec<(String, serde_json::Map<String, Value>)> = l.iter().enumerate().map(|(k, x)| (x.0.clone(), obj(json!({"active": if k == n { json!(true) } else { Value::Null }})))).collect();
            self.m.items.put_all(cx, all, "The other regime is active again");
        }
        if by != was.1 {
            weekday = by % 2 == 0;
            if weekday { days.resize(7, String::new()) } else { while days.len() > 1 && days.last().is_some_and(|d| d.is_empty()) { days.pop(); } }
            self.put_days(cx, &id, &days, weekday);
        }
        if started.get() {
            self.begin(cx, None);
        }
        ui.add_space(4.0);
        let t = theme();
        let mut edit: Option<(usize, usize, &str)> = None;
        let mut add: Option<(usize, String)> = None;
        let mut set_day: Option<(usize, String)> = None;
        let carried = Columns::new(146.0).lit(today).takes(&["training-exercise"]).show(ui, ("days", &id), days.len(), |ui, d| {
            let routine = &days[d];
            let plan = self.m.plan(routine);
            let title = self.m.items.get(routine).map_or("Day off", |r| r.title());
            let load: f64 = plan.iter().map(|x| self.m.load(&x.exercise)).sum();
            ends(ui, |ui| ui.strong_text(&if weekday { WHOLE_DAYS[d % 7].to_string() } else { format!("Day {}", d + 1) }), |ui| {
                if load > 0.0 {
                    ui.faint(&format!("{load:.0}")).tip("The load of the day: how much its exercises take out of you together");
                }
            });
            let wide = ui.available_width();
            let b = ui.add(Btn::new(title).icon(if routine.is_empty() { "coffee" } else { "list-checks" }).arrow().flat().wide(wide).left().tip("Which routine is done on this day"));
            pop::menu(&b, |ui| {
                for r in self.m.items.of("routine") {
                    if pop::menu_check(ui, r.id == *routine, r.title(), "").clicked() {
                        set_day = Some((d, r.id.clone()));
                    }
                }
                pop::menu_line(ui);
                if pop::menu_check(ui, routine.is_empty(), "A day off", "").clicked() {
                    set_day = Some((d, String::new()));
                }
                if pop::menu_item(ui, "plus", "New routine", "").clicked() {
                    set_day = Some((d, "new".into()));
                }
            });
            scroll_y(ui, "cards", |ui| {
                for (n, x) in plan.iter().enumerate() {
                    let e = self.m.items.get(&x.exercise);
                    let name = e.map_or("Exercise", |e| e.title());
                    let icon = e.map(|e| e.text("icon")).filter(|i| !i.is_empty()).unwrap_or("dumbbell");
                    let muscles = e.map_or(String::new(), |e| e.list("muscles").join(", "));
                    let load = e.and_then(|e| e.number("load")).map_or(String::new(), |l| format!("{l:.0}"));
                    let r = ui.push_id(n, |ui| show::line(name).icon(icon).ink(t.c.accent_2_light).more(say_sets(&self.m.sets_of(x))).foot(muscles).right(load).card().drag().show(ui)).inner;
                    r.carries(Load { kind: "training-exercise".into(), icon: icon.into(), text: name.into(), items: vec![d.to_string(), n.to_string()], ..Default::default() });
                    if r.clicked() {
                        edit = Some((d, n, "edit"));
                    }
                    pop::context_menu(&r.tip("Drag it to another day"), |ui| {
                        if pop::menu_item(ui, "pencil", "Edit", "").clicked() {
                            edit = Some((d, n, "edit"));
                        }
                        if pop::menu_item(ui, "copy-plus", "Once more", "").clicked() {
                            edit = Some((d, n, "twice"));
                        }
                        if pop::menu_danger(ui, "x", "Take it out of this routine", "").clicked() {
                            edit = Some((d, n, "gone"));
                        }
                    });
                }
                if !routine.is_empty() {
                    let b = ui.add(Btn::new("Exercise").icon("plus").flat().tip("Add one to this routine"));
                    let mut e = None;
                    pop::menu(&b, |ui| self.exercise_menu(ui, &mut e));
                    if let Some(e) = e {
                        add = Some((d, e));
                    }
                }
            });
        });
        if let Some((to, load)) = carried
            && let [Ok(d), Ok(n)] = [0, 1].map(|k| load.items.get(k).map_or("", String::as_str).parse::<usize>())
            && d != to && d < days.len()
        {
            let (a, b) = (days[d].clone(), days[to].clone());
            let (mut x, mut y) = (self.m.plan(&a), self.m.plan(&b));
            if b.is_empty() {
                cx.toast("coffee", "That day is off. Give it a routine first");
            } else if a != b && n < x.len() {
                y.push(x.remove(n));
                self.m.items.put_all(cx, vec![(a, obj(json!({"plan": {"exercises": x}}))), (b, obj(json!({"plan": {"exercises": y}})))], "It is back on its day");
            }
        }
        if let Some((d, n, what)) = edit {
            let mut p = self.m.plan(&days[d]);
            match what {
                "gone" => { p.remove(n); self.put_plan(cx, &days[d], &p); }
                "twice" => { p.insert(n, p[n].clone()); self.put_plan(cx, &days[d], &p); }
                _ => self.chosen = Some(format!("{}#{n}", days[d])),
            }
        }
        if let Some((d, e)) = add {
            let mut p = self.m.plan(&days[d]);
            p.push(Todo { exercise: e, sets: vec![] });
            self.put_plan(cx, &days[d], &p);
        }
        if let Some((d, r)) = set_day {
            let r = if r == "new" { self.m.items.make(cx, "routine", obj(json!({"title": "New routine", "plan": {"exercises": []}})), "The routine is gone").unwrap_or_default() } else { r };
            days[d] = r.clone();
            self.put_days(cx, &id, &days, weekday);
            if !r.is_empty() {
                self.chosen = Some(r);
            }
        }
    }

    pub fn muscles_view(&mut self, ui: &mut Ui, cx: &mut Cx) {
        let now = cx.now();
        let today = day_of(now.at, &now);
        let last = monday(today);
        let cell = 22.0f32;
        let weeks = (((ui.available_width() - 130.0) / cell) as i64).clamp(4, 53);
        let rows = self.m.muscles();
        if rows.is_empty() {
            return show::nothing(ui, "heart-pulse", "No muscles yet", "Each exercise can say which muscles it uses.");
        }
        let mut v = vec![vec![0.0f64; weeks as usize]; rows.len()];
        for s in self.m.sets(cx).iter() {
            let w = weeks - 1 - days_between(monday(day_of(s.t, &now)), last) / 7;
            if w < 0 || now.at - s.t > 400 * DAY {
                continue;
            }
            for (k, m) in self.m.exercise(&s.exercise).map(|e| e.list("muscles")).unwrap_or_default().iter().enumerate() {
                if let Some(r) = rows.iter().position(|x| x == m) {
                    // The first one works the most.
                    v[r][w as usize] += if k == 0 { 1.0 } else { 0.5 };
                }
            }
        }
        let week = |w: i64| add_days(last, -7 * (weeks - 1 - w));
        let col: Vec<String> = (0..weeks).map(week).map(|d| if d.day() <= 7 { MONTHS[d.month() as usize - 1][..3].to_string() } else { String::new() }).collect();
        ui.faint("Sets for each muscle, week by week. The one that an exercise uses most counts whole, the others half.");
        ui.add_space(4.0);
        scroll_y(ui, "muscles", |ui| {
            heat(ui, "muscles", &col, &rows, &|c, r| Some(v[r][c]), theme().c.accent, cell, &|c, r, x| (rows[r].clone(), format!("{x} sets in the week from {}", say(week(c as i64), today))));
        });
    }
}
