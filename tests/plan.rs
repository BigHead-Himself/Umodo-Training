//! Exercises are dragged to other days, and changed.

use serde_json::json;
use umodo_try::{World, rest, run, until};

#[test]
fn a_plan() {
    let w = World::with("training-plan", vec![umodo_training::app]);
    let mut q = w.window("training", "explore", json!({}));
    q.size(1500.0, 900.0);
    until(&mut q, "the schedule is there", |q| q.says("Plank") && q.says("Deadlift"));

    // Friday gets the plank of Monday, and loses it again.
    let (a, b) = (q.need("Plank").center(), q.need("Deadlift").center());
    q.drag((a.x, a.y), (b.x, b.y));
    until(&mut q, "it is on Friday", |q| q.need("Plank").center().x > b.x - 60.0);
    run(&mut q, "training", "undo", json!({}));
    until(&mut q, "it is on Monday", |q| q.need("Plank").center().x < a.x + 60.0);

    // A new exercise has a name, and is there to be chosen.
    run(&mut q, "training", "new", json!({"kind": "exercise"}));
    until(&mut q, "its editor is there", |q| q.says("The most used one first"));
    q.click("Exercises");
    rest(&mut q);
    until(&mut q, "it is among the others", |q| q.says("New exercise"));
}
