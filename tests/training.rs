//! A training from its first set to its end, with a button that was forgotten, and a plan that is dragged around.

use serde_json::{Value, json};
use umodo_try::{World, run, until};

fn records(w: &World, kind: &str) -> Vec<Value> {
    let p = w.home.join("your-stuff/tracks/studio-pc/training").join(kind).join("2026-11.jsonl");
    std::fs::read_to_string(p).unwrap_or_default().lines().skip(1).filter_map(|l| serde_json::from_str(l).ok()).collect()
}

#[test]
fn a_training() {
    let w = World::with("training", vec![umodo_training::app]);
    let mut q = w.window("training", "explore", json!({}));
    q.size(1500.0, 900.0);
    until(&mut q, "the schedule is there", |q| q.says("Start today's") && q.says("Bench press"));
    let before = records(&w, "training.set").len();

    q.click("Start today's");
    until(&mut q, "the first exercise is there", |q| q.says("Set 1 of 4") && q.says("Shoulder press"));

    // Space starts a set, and ends it. The number that is typed then are its repetitions.
    q.hot("Space");
    until(&mut q, "a set is under way", |q| q.says("Tension") && !q.says("Ready"));
    std::thread::sleep(std::time::Duration::from_millis(1200));
    q.hot("Space");
    until(&mut q, "the pause is under way", |_| records(&w, "training.set").len() == before + 1);
    // Every other program can know how much of the pause is left.
    let left = || w.core.world.read().unwrap().said.iter().find_map(|c| c.strip_prefix("training:pause/").and_then(|n| n.parse::<i64>().ok()));
    until(&mut q, "the pause is known everywhere", |_| left().is_some());
    let first = left().unwrap();
    until(&mut q, "it goes on", |_| left().is_some_and(|l| l < first));
    let s = records(&w, "training.set").pop().unwrap();
    assert_eq!((s["v"]["exercise"].as_str(), s["v"]["reps"].as_u64(), s["v"]["weight"].as_f64()), (Some("Bench press"), Some(10), Some(57.5)));
    assert!(s["d"].as_i64().unwrap() > 1_100_000 && s["d"].as_i64().unwrap() < 9_000_000, "{s}");
    q.write("9");
    until(&mut q, "it is said how many it were", |_| records(&w, "training.set").pop().is_some_and(|s| s["v"]["reps"] == 9));
    run(&mut q, "training", "heavier", json!({}));
    until(&mut q, "the weight is right", |_| records(&w, "training.set").pop().is_some_and(|s| s["v"]["weight"] == 60.0 || s["v"]["weight"] == 60));

    // The start of the second set was forgotten: it is guessed.
    std::thread::sleep(std::time::Duration::from_millis(2200));
    run(&mut q, "training", "press-end", json!({}));
    until(&mut q, "there is a guess", |_| records(&w, "training.set").pop().is_some_and(|s| s["v"]["n"] == 2 && s["v"]["guess"] == json!(["t"])));
    until(&mut q, "it says so", |q| q.says("Its start is a guess"));
    q.click("Keep");
    until(&mut q, "it is no guess any more", |_| records(&w, "training.set").pop().is_some_and(|s| s["v"].get("guess").is_none()));

    run(&mut q, "training", "drop-set", json!({}));
    until(&mut q, "the last set is gone", |_| records(&w, "training.set").len() == before + 1);

    run(&mut q, "training", "end", json!({}));
    until(&mut q, "it is over", |q| q.says("Nobody is training"));
    let b = records(&w, "training.battery").pop().unwrap();
    assert_eq!((b["v"]["routine"].as_str(), b["v"]["day"].as_u64()), (Some("Push"), Some(2)));

    // Somebody who trains can close its windows. Afterwards it ends by itself.
    run(&mut q, "training", "start", json!({}));
    until(&mut q, "another one has begun", |_| !w.held("training:battery").is_empty());
    w.away(&mut q);
    for _ in 0..4 {
        w.second(&mut q);
    }
    assert!(q.shell.apps.running.contains_key("training") && !w.held("training:battery").is_empty());
    run(&mut q, "training", "end", json!({}));
    w.ends(&mut q, "training");
    assert!(w.held("training:").is_empty());
}
