//! An online room end to end, without the screens, through the relay: a host opens a room
//! with a career, a player comes in and takes a club, both get ready at each stop, and the
//! days and live rounds go on. At each stop the player's world must be the host's.
//!
//! Usage: `BF_RELAY=<relay url> online_smoke <copy of a .bfn> [stops]`. The career is opened
//! from a copy and never saved over (`XDG_DATA_HOME` should point to a scratch folder).

use std::time::{Duration, Instant};

use brasfoot_i18n::{DEFAULT_LOCALE, Translator};
use brasfoot_next::career::Career;
use brasfoot_next::game_files::GameFiles;
use brasfoot_next::online::net::{self, Connection, RoomRequest};
use brasfoot_next::online::{Happening, Online};
use brasfoot_next::screens::career::CareerScreen;
use brasfoot_online::protocol::Phase;
use brasfoot_online::session::Player;
use brasfoot_online::sync::Snapshot;
use brasfoot_simulation::human::lineup::LineupScreen;
use eframe::egui;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let stops: usize = args.get(2).and_then(|n| n.parse().ok()).unwrap_or(6);
    let files = GameFiles::locate();
    let t = Translator::new(DEFAULT_LOCALE);
    let ctx = egui::Context::default();
    let started = Instant::now();
    let now = || started.elapsed().as_secs_f64();

    // the host's room
    let career = Career::open(std::path::Path::new(&args[1]), &files).expect("open the career");
    let key = |name: &str| format!("{name}-{}", brasfoot_next::online::identity::random_hex(16));
    let (host_key, player_key) = (key("host"), key("player"));
    let pending = net::create_room(&ctx, &RoomRequest { key: host_key.clone(), title: "Teste".into(), version: env!("CARGO_PKG_VERSION").into(), ..Default::default() }).expect("relay");
    let code = wait(|| net::take(&pending)).expect("a room");
    println!("room {code}");
    let conn = Connection::open(&ctx, &code, &host_key, "Anfitrião", "", true).expect("host connection");
    let host_session = brasfoot_next::online::host_session(&career, &host_key, "Anfitrião", "Teste");
    let mut host_online = Online::hosting(conn, host_session, code.clone(), "Teste".into(), false);
    let mut career = career;
    career.me = career.my_coach();
    wait(|| {
        host_online.poll(Some(&mut career), &files, &t, now());
        host_online.conn.is_host().then_some(())
    });
    // as the multiplayer screen does: the career knows its room, so saving numbers a copy
    if let brasfoot_next::online::Side::Host(h) = &host_online.side {
        career.online = Some(host_online.meta(&h.career_id.clone()));
    }
    let mut host = CareerScreen::online(career, host_online);

    // the player comes in
    let conn = Connection::open(&ctx, &code, &player_key, "Convidado", "", false).expect("player connection");
    let mut player_online = Online::joining(conn, Player::new(player_key.clone(), "Convidado".into()), code.clone());
    let player_career = wait(|| {
        brasfoot_next::online::frame(&mut host, &ctx, &t, &files);
        let (happenings, _) = player_online.poll(None, &files, &t, now());
        happenings.into_iter().find_map(|h| if let Happening::Career(c) = h { Some(c) } else { None })
    });
    let mut player = CareerScreen::online(*player_career, player_online);
    println!("player has the career ({:.1}s)", now());

    // he takes a club of the host's league that nobody plays
    {
        let w = &host.career.world;
        println!("season over {}, day {}, pre-season {:?}, humans {:?}, me {:?}", w.game.season_over, w.game.day, w.mods.pre_season, w.game.human_coaches.iter().map(|&c| (w.coach(c).name.clone(), w.coach(c).club_id)).collect::<Vec<_>>(), host.career.me);
    }
    // a club of the host's league that nobody plays (any league club when the host has none)
    let world = &player.career.world;
    let near = host.career.human_club().or_else(|| world.game.clubs.iter().copied().find(|&c| world.club(c).division >= 0));
    let near = near.expect("a club");
    let league = world.club(near).division;
    let club = world.game.clubs.iter().copied().find(|&c| !world.club(c).human && world.club(c).division == league && world.club(c).country == world.club(near).country).expect("a free club");
    let country = world.club(club).country;
    player.online.as_mut().unwrap().take_club(club, "Técnico Convidado", country);
    wait(|| {
        step(&mut host, &mut player, &ctx, &t, &files);
        player.online.as_ref().unwrap().me().and_then(|m| m.coach).and_then(|_| player.career.human_club())
    });
    assert_eq!(player.career.human_club(), Some(club));
    println!("player took {} ({:.1}s)", player.career.world.club(club).name, now());

    for stop in 0..stops {
        // each one picks his line-up when his club plays, and gets ready
        for screen in [&mut host, &mut player] {
            if let Some((club, m)) = screen.career.human_waiting() {
                let mut lineup = LineupScreen::open(&mut screen.career.world, club, m);
                for formation in std::iter::once(4).chain((2..13).filter(|&f| f != 4)) {
                    lineup.pick_formation(&screen.career.world, formation);
                    if lineup.starters() == 11 {
                        break;
                    }
                }
                let _ = lineup.confirm(&mut screen.career.world);
            }
            let online = screen.online.as_mut().unwrap();
            online.touched(f64::MIN);
            online.set_ready(true);
        }
        let day = host.career.world.game.day;
        // the room goes on: the days, or the round, until it stops again
        let mut left_planning = false;
        // the pre-season's end starts the season and stops again at once, with no other phase
        let pre_season = host.career.world.mods.pre_season.is_some();
        wait(|| {
            step(&mut host, &mut player, &ctx, &t, &files);
            let phase = host.online.as_ref().unwrap().phase();
            if phase == Phase::Round {
                play_round(&mut host, now());
            }
            left_planning |= phase != Phase::Planning || (pre_season && host.career.world.mods.pre_season.is_none());
            (left_planning && phase == Phase::Planning && player.online.as_ref().unwrap().phase() == Phase::Planning).then_some(())
        });
        // the player's world catches up with the last changes
        let same = wait_for(|| {
            step(&mut host, &mut player, &ctx, &t, &files);
            (Snapshot::of(&player.career.world).digest() == Snapshot::of(&host.career.world).digest()).then_some(())
        }, Duration::from_secs(20));
        println!(
            "stop {stop}: day {day} -> {}, {} ({:.1}s){}",
            host.career.world.game.day,
            if same.is_some() { "same world" } else { "WORLDS DIFFER" },
            now(),
            if host.career.world.game.season_over { ", season over" } else { "" }
        );
        if let Some((text, _)) = &host.status {
            println!("  host status: {text}");
        }
        if host.career.world.mods.pre_season.is_some() {
            println!("  pre-season");
        }
        if host.career.world.game.day > 280 || host.career.world.game.season_over {
            let w = &host.career.world;
            println!("  humans {:?}", w.game.human_coaches.iter().map(|&c| (w.coach(c).name.clone(), w.coach(c).club_id)).collect::<Vec<_>>());
        }
        if same.is_none() {
            let changes = Snapshot::of(&host.career.world).diff(&player.career.world, None);
            println!("  differences: {} entities, {} part edits", changes.entities.len(), changes.parts.len());
            for e in changes.entities.iter().take(3) {
                println!("  {:?} {}", e.arena, e.index);
                if e.arena == brasfoot_online::sync::Arena::Players {
                    let a = serde_json::to_value(&host.career.world.players[e.index as usize]).unwrap();
                    let b = serde_json::to_value(&player.career.world.players[e.index as usize]).unwrap();
                    for (k, v) in a.as_object().unwrap() {
                        if b.get(k) != Some(v) {
                            println!("    {k}: host {v} / player {}", b.get(k).unwrap_or(&serde_json::Value::Null));
                        }
                    }
                }
            }
            for p in changes.parts.iter().take(5) {
                println!("  {:?} {:?}", p.part, p.path);
            }
            std::process::exit(1);
        }
    }
    take_over(host, player, &player_key, &ctx, &t, &files);
}

/// The host makes the player co-host and drops; the player takes the room over and plays a
/// stop on his own.
fn take_over(mut host: CareerScreen, mut player: CareerScreen, player_key: &str, ctx: &egui::Context, t: &Translator, files: &GameFiles) {
    host.online.as_mut().unwrap().set_role(player_key, brasfoot_online::protocol::Role::CoHost);
    wait(|| {
        step(&mut host, &mut player, ctx, t, files);
        (player.online.as_ref().unwrap().my_role() == brasfoot_online::protocol::Role::CoHost).then_some(())
    });
    drop(host);
    let started = Instant::now();
    wait(|| {
        brasfoot_next::online::frame(&mut player, ctx, t, files);
        std::thread::sleep(Duration::from_millis(5));
        player.online.as_ref().unwrap().host_away.then_some(())
    });
    println!("host away after {:.1}s", started.elapsed().as_secs_f64());
    player.online.as_mut().unwrap().claim();
    wait(|| {
        brasfoot_next::online::frame(&mut player, ctx, t, files);
        std::thread::sleep(Duration::from_millis(5));
        player.online.as_ref().unwrap().is_host().then_some(())
    });
    println!("player is the host now ({:.1}s)", started.elapsed().as_secs_f64());
    let day = player.career.world.game.day;
    let online = player.online.as_mut().unwrap();
    online.force = true;
    let mut left_planning = false;
    wait(|| {
        brasfoot_next::online::frame(&mut player, ctx, t, files);
        let phase = player.online.as_ref().unwrap().phase();
        if phase == Phase::Round {
            play_round(&mut player, started.elapsed().as_secs_f64());
        }
        left_planning |= phase != Phase::Planning;
        (left_planning && phase == Phase::Planning).then_some(())
    });
    println!("the new host played day {day} -> {}", player.career.world.game.day);
}

fn step(host: &mut CareerScreen, player: &mut CareerScreen, ctx: &egui::Context, t: &Translator, files: &GameFiles) {
    brasfoot_next::online::frame(host, ctx, t, files);
    brasfoot_next::online::frame(player, ctx, t, files);
    std::thread::sleep(Duration::from_millis(5));
}

/// The host's round to its end, a minute at a time, as its screen would play it.
fn play_round(host: &mut CareerScreen, now: f64) {
    let Some(mut state) = host.round_state.take() else { return };
    while state.round.on {
        let asked = host.career.step_live_round(&mut state.round);
        brasfoot_next::online::after_tick(host, &state.round, asked, now);
    }
    host.round_state = None;
    host.round_open = false;
}

fn wait<T>(f: impl FnMut() -> Option<T>) -> T {
    wait_for(f, Duration::from_secs(120)).expect("timed out")
}

fn wait_for<T>(mut f: impl FnMut() -> Option<T>, limit: Duration) -> Option<T> {
    let start = Instant::now();
    while start.elapsed() < limit {
        if let Some(x) = f() {
            return Some(x);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    None
}
