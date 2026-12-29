//! The active regime: a column for each day, with its exercises as cards. And which muscles had how much, week by week.

use crate::Training;
use crate::model::{Todo, obj, say_sets};
use egui::{Align2, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use metalcore::draw::{line, put};
use metalcore::{Btn, Choice, Drop, Metal, Tips, icons, pop, show, toggle};
use serde_json::{Value, json};
use trakore::DAY;
use umodo_kit::day_of;
use umodo_sdk::{Area, Cx};

const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

impl Training {
    pub fn put_plan(&mut self, cx: &mut Cx, routine: &str, l: &[Todo]) {
        self.m.items.put(cx, routine, obj(json!({"plan": {"exercises": l}})), "The routine is as before");
    }

    pub fn put_days(&mut self, cx: &mut Cx, regime: &str, days: &[String], weekday: bool) {
        self.m.items.put(cx, regime, obj(json!({"plan": {"by": if weekday { "weekday" } else { "turns" }, "days": days}})), "The regime is as before");
    }

    pub fn schedule(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area) {
        let t = self.theme.clone();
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
        metalcore::row(ui, |ui| {
            let mut n = l.iter().position(|x| x.0 == id);
            let was = n;
            Drop::new(l.iter().map(|x| Choice::new("", x.1.as_str()))).icon("calendar-range").tip("The regime that is followed").show(ui, &mut n);
            if n != was && let Some(n) = n {
                let all: Vec<(String, serde_json::Map<String, Value>)> = l.iter().enumerate().map(|(k, x)| (x.0.clone(), obj(json!({"active": if k == n { json!(true) } else { Value::Null }})))).collect();
                self.m.items.put_all(cx, all, "The other regime is active again");
            }
            let mut n = usize::from(!weekday);
            if toggle::cycle(ui, &mut n, &[("calendar-days", "By weekday", "Each day of the week has its routine"), ("repeat", "Day after day", "It goes on where you left off, however long ago that was")]).clicked() {
                weekday = n % 2 == 0;
                if weekday { days.resize(7, String::new()) } else { while days.len() > 1 && days.last().is_some_and(|d| d.is_empty()) { days.pop(); } }
                self.put_days(cx, &id, &days, weekday);
            }
            let room = ui.available_width();
            let text = if self.live.is_some() { "Go on training" } else { "Start today's" };
            ui.add_space((room - 150.0).max(0.0));
            if ui.add(Btn::new(text).icon("play").main().tip(if days.get(today).is_none_or(|d| d.is_empty()) { "Today is a day off, but nobody minds" } else { "With today's routine" })).clicked() {
                self.begin(cx, None);
            }
        });
        ui.add_space(4.0);
        // As many days as there is room for.
        let all = ui.available_rect_before_wrap();
        let fit = (((all.width() + 6.0) / 152.0) as usize).clamp(1, days.len().max(1));
        self.first_day = self.first_day.min(days.len().saturating_sub(fit));
        if fit < days.len() {
            metalcore::row(ui, |ui| {
                if ui.ico("chevron-left", "Earlier days").clicked() {
                    self.first_day = self.first_day.saturating_sub(1);
                }
                if ui.ico("chevron-right", "Later days").clicked() {
                    self.first_day = (self.first_day + 1).min(days.len() - fit);
                }
                ui.faint(&format!("Days {} to {} of {}", self.first_day + 1, self.first_day + fit, days.len()));
            });
        }
        let all = ui.available_rect_before_wrap();
        let gap = 6.0;
        let wide = (all.width() - gap * (fit as f32 - 1.0)) / fit as f32;
        let mouse = ui.ctx().pointer_latest_pos();
        let mut drop: Option<((usize, usize), usize)> = None;
        let mut edit: Option<(usize, usize, &str)> = None;
        let mut add: Option<(usize, String)> = None;
        let mut set_day: Option<(usize, String)> = None;
        for c in 0..fit {
            let d = self.first_day + c;
            let Some(routine) = days.get(d).cloned() else { continue };
            let col = Rect::from_min_size(pos2(all.min.x + c as f32 * (wide + gap), all.min.y), vec2(wide, all.height()));
            let plan = self.m.plan(&routine);
            let title = self.m.items.get(&routine).map_or("Day off".to_string(), |r| r.title().to_string());
            let load: f64 = plan.iter().map(|x| self.m.load(&x.exercise)).sum();
            ui.painter().rect_filled(col, t.round(), t.c.panel);
            if d == today {
                ui.painter().rect_stroke(col, t.round(), Stroke::new(1.0, t.c.accent), StrokeKind::Inside);
            }
            metalcore::flow::within(ui, col.shrink(6.0), ("day", d), |ui| {
                let head = metalcore::ends(ui, |ui| {
                    let name = if weekday { DAYS[d % 7].to_string() } else { format!("Day {}", d + 1) };
                    ui.strong_text(&name)
                }, |ui| {
                    if load > 0.0 {
                        ui.faint(&format!("{load:.0}")).tip("The load of the day: how much its exercises take out of you together");
                    }
                }).0;
                let _ = head;
                let b = ui.add(Btn::new(title.as_str()).icon(if routine.is_empty() { "coffee" } else { "list-checks" }).arrow().flat().wide(ui.available_width()).left().tip("Which routine is done on this day"));
                pop::menu(&b, |ui| {
                    let l: Vec<(String, String)> = self.m.items.of("routine").map(|r| (r.id.clone(), r.title().to_string())).collect();
                    for (id, t) in l {
                        if pop::menu_check(ui, id == routine, &t, "").clicked() {
                            set_day = Some((d, id));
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
                metalcore::flow::scroll_y(ui, ("cards", d), |ui| {
                    for (n, x) in plan.iter().enumerate() {
                        let e = self.m.items.get(&x.exercise);
                        let name = e.map_or("Exercise", |e| e.title()).to_string();
                        let icon = e.map_or("", |e| e.text("icon")).to_string();
                        let muscles = e.map_or(String::new(), |e| e.list("muscles").join(", "));
                        let load = e.and_then(|e| e.number("load"));
                        let g = ui.painter().layout(say_sets(&self.m.sets_of(x)), t.small(), t.c.text_2, ui.available_width() - 16.0);
                        let high = t.row() + g.size().y + if muscles.is_empty() { 0.0 } else { t.size.small * 1.5 } + 8.0;
                        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), high), Sense::click_and_drag());
                        let p = ui.painter();
                        p.rect_filled(r, t.round_small(), if resp.hovered() { t.c.raised_2 } else { t.c.raised });
                        icons::paint(p, pos2(r.min.x + 14.0, r.min.y + t.row() * 0.55), if icon.is_empty() { "dumbbell" } else { &icon }, 15.0, t.c.accent_2_light);
                        put(p, Rect::from_min_max(pos2(r.min.x + 26.0, r.min.y), pos2(r.max.x - 4.0, r.min.y + t.row() * 1.1)), line(ui, &name, t.strong(), t.c.text_strong, r.width() - 32.0), t.c.text_strong);
                        let y = r.min.y + t.row() * 1.05;
                        let gh = g.size().y;
                        p.galley(pos2(r.min.x + 8.0, y), g, t.c.text_2);
                        if !muscles.is_empty() {
                            let q = Rect::from_min_max(pos2(r.min.x + 8.0, y + gh), pos2(r.max.x - 24.0, r.max.y - 2.0));
                            put(p, q, line(ui, &muscles, t.small(), t.c.muted, q.width()), t.c.muted);
                            if let Some(l) = load {
                                p.text(pos2(r.max.x - 7.0, q.center().y), Align2::RIGHT_CENTER, format!("{l:.0}"), t.small(), t.c.text_2);
                            }
                        }
                        if resp.clicked() {
                            edit = Some((d, n, "edit"));
                        }
                        if resp.dragged() && let Some(m) = mouse {
                            ui.set_cursor_icon(egui::CursorIcon::Grabbing);
                            ui.ctx().debug_painter().text(m + vec2(12.0, 0.0), Align2::LEFT_CENTER, &name, t.font(), t.c.text_strong);
                        }
                        if resp.drag_stopped() && let Some(m) = mouse {
                            drop = Some(((d, n), ((m.x - all.min.x) / (wide + gap)).floor().clamp(0.0, fit as f32 - 1.0) as usize + self.first_day));
                        }
                        let resp = resp.tip("Drag it to another day");
                        pop::context_menu(&resp, |ui| {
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
        }
        ui.allocate_rect(all, Sense::hover());
        if let Some(((d, n), to)) = drop.filter(|x| x.0.0 != x.1) {
            let (a, b) = (days[d].clone(), days[to].clone());
            if b.is_empty() {
                cx.toast("coffee", "That day is off. Give it a routine first");
            } else if a != b {
                let (mut x, mut y) = (self.m.plan(&a), self.m.plan(&b));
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
        let last = metalcore::widgets::time::monday(today);
        let cell = 22.0f32;
        let weeks = (((ui.available_width() - 130.0) / cell) as i64).clamp(4, 53);
        let rows = self.m.muscles();
        if rows.is_empty() {
            return show::nothing(ui, "heart-pulse", "No muscles yet", "Each exercise can say which muscles it uses.");
        }
        let mut v = vec![vec![0.0f64; weeks as usize]; rows.len()];
        for s in self.m.sets(cx).iter() {
            let w = weeks - 1 - metalcore::widgets::time::days_between(metalcore::widgets::time::monday(day_of(s.t, &now)), last) / 7;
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
        let col: Vec<String> = (0..weeks).map(|w| { let d = metalcore::widgets::time::add_days(last, -7 * (weeks - 1 - w)); if d.day() <= 7 { metalcore::widgets::time::MONTHS[d.month() as usize - 1][..3].to_string() } else { String::new() } }).collect();
        ui.faint("Sets for each muscle, week by week. The one that an exercise uses most counts whole, the others half.");
        ui.add_space(4.0);
        metalcore::flow::scroll_y(ui, "muscles", |ui| {
            metalcore::widgets::graph::heat(ui, "muscles", &col, &rows, &|c, r| Some(v[r][c]), self.theme.c.accent, cell, &|c, r, x| {
                let d = metalcore::widgets::time::add_days(last, -7 * (weeks - 1 - c as i64));
                (rows[r].clone(), format!("{x} sets in the week from {}", metalcore::widgets::time::say(d, today)))
            });
        });
    }
}
