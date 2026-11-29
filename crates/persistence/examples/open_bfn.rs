//! Opens `.bfn` saves (read only) and reports their format version and whether they load.
//! Usage: open_bfn <save.bfn>...

fn main() {
    for path in std::env::args().skip(1) {
        let path = std::path::PathBuf::from(path);
        let meta = brasfoot_persistence::native::read_meta(&path).map(|m| m.format_version);
        match brasfoot_persistence::native::read_save::<brasfoot_model::world::World>(&path) {
            Ok((_, world)) => {
                println!("{}: format {:?}, ok, season {}, {} clubs", path.display(), meta.ok(), world.season(), world.clubs.len());
                let m = &world.mods;
                println!(
                    "  mods: awards={}, careers={}, records={}, club_seasons={}, idols={}, gems={}, academy={}, articles={}, cash_months={}, satellites={}, credit_loans={}, assets_clubs={}, super_mundial_editions={}, youth_history={}",
                    m.awards.awards.len(),
                    m.awards.careers.len(),
                    m.awards.records.len(),
                    m.awards.club_seasons.len(),
                    m.awards.idols.len(),
                    m.gems.len(),
                    m.academy.as_ref().map_or(0, Vec::len),
                    m.articles.len(),
                    m.cash_book.months.len(),
                    m.satellites.as_ref().map_or(0, |s| s.links.len()),
                    m.credit.as_ref().map_or(0, |c| c.loans.len()),
                    m.assets.as_ref().map_or(0, |a| a.clubs.len()),
                    m.super_mundial.editions.len(),
                    m.youth_league.history.len(),
                );
                let g = &world.game;
                for (name, c) in [("europa_league", g.europa_league), ("conference_league", g.conference_league), ("copa_sudamericana", g.copa_sudamericana), ("finalissima", g.finalissima)] {
                    if let Some(c) = c {
                        let c = world.competition(c);
                        println!("  {name}: {:?} kind {}", c.class, c.kind);
                    }
                }
            }
            Err(e) => println!("{}: format {:?}, error {e}", path.display(), meta.ok()),
        }
    }
}
