//! Times the snapshot and the diff of a career: `cargo run --release --example measure -- <copy of a .bfn>`.
use std::time::Instant;

fn main() {
    let path = std::env::args().nth(1).expect("a .bfn");
    let (_, mut world): (_, brasfoot_model::world::World) = brasfoot_persistence::native::read_save(std::path::Path::new(&path)).expect("a save");
    let t = Instant::now();
    let snapshot = brasfoot_online::sync::Snapshot::of(&world);
    println!("snapshot {:?}", t.elapsed());
    world.clubs[0].cash += 1;
    let t = Instant::now();
    let changes = snapshot.diff(&world, None);
    println!("diff {:?}: {} entities, {} part edits", t.elapsed(), changes.entities.len(), changes.parts.len());
    let t = Instant::now();
    let bytes = brasfoot_online::sync::encode(&snapshot.diff(&brasfoot_model::world::World::default(), None));
    println!("everything as changes {} bytes in {:?}", bytes.len(), t.elapsed());
}
