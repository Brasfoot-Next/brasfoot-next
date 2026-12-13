//! Makes a new Brazilian career from a data pack folder, the human at one club, and plays its
//! days as "Simular até" does, printing what is not ported yet. `SAVE_TO=<file.bfn>` saves it at the end.
//! Usage: new_career_days <data pack folder> <club name> <last day dd/mm/yyyy> [plays states 0|1]

use brasfoot_datapack::database::{self, Layer};
use brasfoot_datapack::read;
use brasfoot_datapack::tree::DirTree;
use brasfoot_next::career::Career;
use brasfoot_next::game_files::GameFiles;
use brasfoot_simulation::new_game::NewGame;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (pack, club_name, last) = (&args[1], &args[2], &args[3]);
    let plays_state = args.get(4).is_some_and(|a| a == "1");
    // SEASONS=<n> plays on through the season ends up to the nth season
    let seasons: i32 = std::env::var("SEASONS").ok().and_then(|n| n.parse().ok()).unwrap_or(1);
    let tree = DirTree::new(pack);
    let manifest = read::read_manifest(&tree).expect("manifest");
    let (db, _) = database::compose(&[Layer { manifest: &manifest, tree: &tree }]);
    let (teams, configs, states) = database::to_templates(&db.content);
    let files = GameFiles::locate();
    let mut options = brasfoot_persistence::game_data::read_options(&files.dir.join("options.bcf"));
    options.plays_state = plays_state;
    let mut new_game = NewGame::new(teams, configs);
    new_game.state_configs = states;
    for l in &mut new_game.leagues {
        l.selected = l.country == 29;
    }
    let mut career = Career::create(&new_game, &options, 2027, &files).expect("create");
    let club = career.world.clubs.iter().position(|c| &c.name == club_name).expect("club");
    career.add_human_coach(brasfoot_model::ids::ClubId(club as u32), "João Bobo", 29);
    let w = &career.world;
    println!("state leagues {}, Série D from them {}", w.game.state_leagues.len(), w.game.flag_bc);
    for &sl in &w.game.state_leagues {
        let l = w.state_league(sl);
        let sizes: Vec<usize> = l.divisions.iter().map(|&d| w.stage(w.competition(d).league.expect("table")).clubs.len()).collect();
        println!("  state {} divisions {:?} outside {}", l.state, sizes, l.clubs.len());
    }
    career.start_season().expect("first day");
    loop {
        let f = career.runtime.clock.fields(career.world.today_millis());
        let date = format!("{:02}/{:02}/{}", f.day, f.month + 1, f.year);
        if career.world.game.season_over && career.world.game.season < seasons {
            let w = &career.world;
            for &sl in &w.game.state_leagues {
                let l = w.state_league(sl);
                let sizes: Vec<usize> = l.divisions.iter().map(|&d| w.stage(w.competition(d).league.expect("table")).clubs.len()).collect();
                println!("{date}: season {} over, state {} divisions {:?} outside {}", w.game.season, l.state, sizes, l.clubs.len());
            }
        } else if (career.human_club().is_none() && seasons == 1) || career.world.game.season_over {
            println!("{date}: stop (no club or season over)");
            break;
        }
        let result = if career.human_waiting().is_some() { career.auto_play_human_day() } else { career.advance() };
        if let Err(e) = result {
            println!("{date}: {e:?}");
            break;
        }
        let _ = career.mod_tick();
        let key = |d: &str| d.split('/').rev().map(|n| n.parse::<u32>().unwrap_or(0)).collect::<Vec<_>>();
        if key(&date) >= key(last) {
            println!("{date}: reached");
            break;
        }
    }
    // SAVE_TO=<file.bfn> keeps the career where it stopped, to open with BF_OPEN
    if let Ok(to) = std::env::var("SAVE_TO") {
        career.path = to.into();
        career.save(None).expect("save");
    }
}
