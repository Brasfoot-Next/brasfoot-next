//! Imports an original `.s22` and writes it as `.bfn`, printing what it found.
//! Usage: cargo run --release -p brasfoot-persistence --example import_s22 <in.s22> <out.bfn>

use brasfoot_persistence::{import, native};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let started = std::time::Instant::now();
    let mut world = import::import_s22(std::fs::read(&args[1])?)?;
    import::import_mods(std::path::Path::new(&args[1]), &mut world);
    let imported = started.elapsed();
    println!(
        "players {} clubs {} coaches {} stadiums {} matches {} competitions {} stages {} countries {} states {} days {}",
        world.players.len(),
        world.clubs.len(),
        world.coaches.len(),
        world.stadiums.len(),
        world.matches.len(),
        world.competitions.len(),
        world.stages.len(),
        world.countries.len(),
        world.state_leagues.len(),
        world.game.days.len()
    );
    let human_club = world
        .game
        .human_coaches
        .iter()
        .find_map(|&c| world.coach(c).club_id)
        .map(|c| world.club(c).name.clone())
        .or_else(|| world.clubs.iter().find(|c| c.human).map(|c| c.name.clone()))
        .unwrap_or_default();
    let coach = world.game.human_coaches.first().map(|&c| world.coach(c).name.clone()).unwrap_or_default();
    let f = brasfoot_model::clock::Clock::default().fields(world.today_millis());
    let meta = native::SaveMeta {
        format_version: native::FORMAT_VERSION,
        app_version: env!("CARGO_PKG_VERSION").to_owned(),
        club: human_club,
        coach,
        date: format!("{:04}-{:02}-{:02}", f.year, f.month + 1, f.day),
        season: world.season(),
        saved_at: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0),
        imported_from: Some(std::path::Path::new(&args[1]).display().to_string()),
        online: None,
    };
    world.number_players_for_save();
    world.number_competitions_for_save();
    let path = std::path::Path::new(&args[2]);
    native::write_save(path, &meta, &world)?;
    let written = started.elapsed();
    let (_, back): (_, brasfoot_model::world::World) = native::read_save(path)?;
    println!(
        "import {imported:?}, write {:?}, read back {:?}; {} bytes; players equal: {}",
        written - imported,
        started.elapsed() - written,
        std::fs::metadata(path)?.len(),
        back.players.len() == world.players.len()
    );
    Ok(())
}
