//! Exercises are dragged to other days, and changed.

use serde_json::json;
use umodo_try::{World, dot, rest, run, until};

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
    // A picture or a video of it, which is kept with Training.
    let photo = w.home.join("studio/Somebody who pulls.png");
    dot(&photo);
    q.click("Picture or video");
    until(&mut q, "one can be chosen", |q| q.says("Search, or type a path"));
    q.write(&photo.to_string_lossy());
    until(&mut q, "it is the one of the path", |q| q.says("Somebody who pulls.png"));
    q.hot("Enter");
    let has = || w.call("training", "item.all", json!({"kinds": ["exercise"]})).as_array().unwrap().iter().any(|r| r["infos"]["title"] == "New exercise" && r["infos"]["picture"] == "assets/training/pictures/Somebody who pulls.png");
    until(&mut q, "the exercise has it", |q| has() && !q.says("Picture or video"));
    assert!(w.home.join("your-stuff/assets/training/pictures/Somebody who pulls.png").is_file());
    q.click("Exercises");
    rest(&mut q);
    until(&mut q, "it is among the others", |q| q.says("New exercise"));
}
