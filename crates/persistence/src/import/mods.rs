//! Import of the mod sidecar files (`sav/<save>.economia`, `.premios`, `.carreiras`, ...) kept
//! alongside an original `.s22` save.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use brasfoot_model::brands;
use brasfoot_model::clock::Clock;
use brasfoot_model::host_cities::SUPER_MUNDIAL_NAME;
use brasfoot_model::labels::CompetitionLabel;
use brasfoot_model::mods::*;
use brasfoot_model::world::World;

/// Reads all available mod sidecar files next to `s22` (`<dir>/<stem>.<ext>`) into `world.mods`.
pub fn import_mods(s22: &Path, world: &mut World) {
    let Some(parent) = s22.parent() else { return };
    let Some(stem) = s22.file_stem().and_then(|s| s.to_str()) else { return };
    let read = |ext: &str| -> Option<String> {
        let path = parent.join(format!("{stem}.{ext}"));
        std::fs::read_to_string(path).ok()
    };

    let clock = Clock::default();
    let today_millis = world.today_millis();
    let current_season = world.season();

    // 1. .economia
    if let Some(text) = read("economia") {
        let rows = lines_of(&text, 2);
        if !rows.is_empty() {
            let mut state = EconomyState {
                clubs: Vec::new(),
                processed: BTreeSet::new(),
                last_season: current_season,
                cleaned: false,
                events: Vec::new(),
                index: Default::default(),
            };
            for l in rows {
                match l[0] {
                    "TEMPORADA" => {
                        if let Ok(v) = l[1].parse() {
                            state.last_season = v;
                        }
                    }
                    "SANEADO" => state.cleaned = true,
                    "CLUBE" if l.len() >= 6 => {
                        let Ok(id) = l[1].parse() else { continue };
                        let fortune = l[2].parse().unwrap_or(0);
                        let has_owner = l[3] == "1";
                        let owner_funding = l[4].parse().unwrap_or(0);
                        let owner_since = l[5].parse().unwrap_or(0);
                        let (brand, sponsorship_kind, sponsorship, sponsorship_until) = if l.len() >= 10 {
                            (
                                find_brand(l[6]),
                                parse_sponsorship_kind(l[7]),
                                l[8].parse().unwrap_or(0),
                                l[9].parse().unwrap_or(0),
                            )
                        } else {
                            (None, SponsorshipKind::None, 0, 0)
                        };
                        let project_until = l.get(10).and_then(|s| s.parse().ok()).unwrap_or(0);
                        let owner_name = l.get(11).and_then(|s| find_owner(s));
                        if let Some(existing) = state.clubs.iter_mut().find(|c| c.id == id) {
                            *existing = EconomyClub {
                                id,
                                fortune,
                                has_owner,
                                owner_funding,
                                owner_since,
                                brand,
                                sponsorship_kind,
                                sponsorship,
                                sponsorship_until,
                                project_until,
                                owner_name,
                            };
                        } else {
                            state.clubs.push(EconomyClub {
                                id,
                                fortune,
                                has_owner,
                                owner_funding,
                                owner_since,
                                brand,
                                sponsorship_kind,
                                sponsorship,
                                sponsorship_until,
                                project_until,
                                owner_name,
                            });
                        }
                    }
                    "TRANSF" => {
                        state.processed.insert(l[1].to_owned());
                    }
                    "EVENTO" if l.len() >= 4 => {
                        if let Ok(year) = l[1].parse() {
                            state.events.push(OwnerEvent {
                                year,
                                club: l[2].to_owned(),
                                arrived: l[3] == "Novo dono",
                            });
                        }
                    }
                    _ => {}
                }
            }
            world.mods.economy = Some(state);
        }
    }

    // 2. .premios (or legacy .boladeouro)
    if let Some(text) = read("premios") {
        for c in text.lines().map(|l| l.split('\t').collect::<Vec<_>>()) {
            if c.len() < 12 {
                continue;
            }
            let Ok(year) = c[0].parse() else { continue };
            let Some(kind) = parse_award_kind(c[1]) else { continue };
            let key = c[2].to_owned();
            let name = c[3].to_owned();
            let club = non_dash(c[4]);
            let country = c[5].parse().unwrap_or(0);
            let position = c[6].parse().unwrap_or(0);
            let age = c[7].parse().unwrap_or(0);
            let rating = c[8].parse().unwrap_or(0.0);
            let goals = c[9].parse().unwrap_or(0);
            let assists = c[10].parse().unwrap_or(0);
            let extra = parse_award_extra(kind, c[11]);
            world.mods.awards.awards.push(Award {
                year,
                kind,
                key,
                name,
                club,
                country,
                position,
                age,
                rating,
                goals,
                assists,
                extra,
            });
        }
    } else if let Some(text) = read("boladeouro") {
        for c in lines_of(&text, 9) {
            let Ok(year) = c[0].parse() else { continue };
            let name = c[1].to_owned();
            world.mods.awards.awards.push(Award {
                year,
                kind: AwardKind::BallonDor,
                key: format!("?|{name}"),
                name,
                club: non_dash(c[2]),
                country: c[3].parse().unwrap_or(0),
                position: c[4].parse().unwrap_or(0),
                age: c[5].parse().unwrap_or(0),
                rating: c[6].parse().unwrap_or(0.0),
                goals: c[7].parse().unwrap_or(0),
                assists: c[8].parse().unwrap_or(0),
                extra: AwardExtra::None,
            });
        }
    }

    // 3. .carreiras
    if let Some(text) = read("carreiras") {
        for c in lines_of(&text, 13) {
            world.mods.awards.careers.push(Career {
                key: c[0].to_owned(),
                name: c[1].to_owned(),
                country: c[2].parse().unwrap_or(0),
                position: c[3].parse().unwrap_or(0),
                games: c[4].parse().unwrap_or(0),
                goals: c[5].parse().unwrap_or(0),
                assists: c[6].parse().unwrap_or(0),
                rating_sum: c[7].parse().unwrap_or(0.0),
                ratings: c[8].parse().unwrap_or(0),
                club: non_dash(c[9]),
                age: c[10].parse().unwrap_or(0),
                last_year: c[11].parse().unwrap_or(0),
                retired: c[12].parse().unwrap_or(0),
            });
        }
    }

    // 4. .recordes
    if let Some(text) = read("recordes") {
        for c in lines_of(&text, 7) {
            let Some(kind) = (match c[0] {
                "GOLS" => Some(RecordKind::Goals),
                "ASSISTENCIAS" => Some(RecordKind::Assists),
                "PARTICIPACOES" => Some(RecordKind::Contributions),
                "NOTA" => Some(RecordKind::Rating),
                _ => None,
            }) else {
                continue;
            };
            world.mods.awards.records.push(RecordMark {
                kind,
                value: c[1].parse().unwrap_or(0.0),
                key: c[2].to_owned(),
                name: c[3].to_owned(),
                club: non_dash(c[4]),
                country: c[5].parse().unwrap_or(0),
                year: c[6].parse().unwrap_or(0),
            });
        }
    }

    // 5. .clubes
    if let Some(text) = read("clubes") {
        for c in text.lines().map(|l| l.split('\t').collect::<Vec<_>>()) {
            if c.len() < 11 {
                continue;
            }
            let Ok(year) = c[0].parse() else { continue };
            let Ok(club) = c[1].parse() else { continue };
            let name = c[2].to_owned();
            let country = c[3].parse().unwrap_or(0);
            let league = (!c[4].is_empty()).then(|| parse_competition_label(c[4]));
            let division = c[5].parse().unwrap_or(0);
            let position = c[6].parse().unwrap_or(0);
            let clubs = c[7].parse().unwrap_or(0);
            let titles = parse_season_titles(c[8]);
            let top_scorer = parse_club_top_scorer(c[9]);
            let coach = (!c[10].is_empty()).then(|| c[10].to_owned());
            world.mods.awards.club_seasons.push(ClubSeason {
                year,
                club,
                name,
                country,
                league,
                division,
                position,
                clubs,
                titles,
                top_scorer,
                coach,
            });
        }
    }

    // 6. .idolos
    if let Some(text) = read("idolos") {
        for c in lines_of(&text, 7) {
            let Ok(club) = c[0].parse() else { continue };
            world.mods.awards.idols.push(Idol {
                club,
                key: c[1].to_owned(),
                name: c[2].to_owned(),
                country: c[3].parse().unwrap_or(0),
                position: c[4].parse().unwrap_or(0),
                games: c[5].parse().unwrap_or(0),
                goals: c[6].parse().unwrap_or(0),
            });
        }
    }

    // 7. .janelas
    if let Some(text) = read("janelas") {
        for l in lines_of(&text, 2) {
            match l[0] {
                "ATUAL" if l.len() >= 6 => {
                    world.mods.windows.current = (!l[1].is_empty()).then(|| l[1].to_owned());
                    world.mods.windows.planned = l[2].parse().unwrap_or(0);
                    world.mods.windows.executed = l[3].parse().unwrap_or(0);
                    world.mods.windows.offers = l[4].parse().unwrap_or(0);
                    world.mods.windows.requests = l[5].parse().unwrap_or(0);
                }
                "PLANO" if l.len() >= 4 => {
                    if let (Ok(club), Ok(signings), Ok(budget)) = (l[1].parse(), l[2].parse(), l[3].parse()) {
                        world.mods.windows.plan.push((club, signings, budget));
                    }
                }
                "NEGOCIO" if l.len() >= 5 => {
                    if let Ok(fee) = l[1].parse() {
                        world.mods.windows.deals.push((fee, l[2].to_owned(), l[3].to_owned(), l[4].to_owned()));
                    }
                }
                "AVISO" => {
                    world.mods.windows.notices.push(l[1].to_owned());
                }
                "PRE" if l.len() >= 4 => {
                    if let (Ok(y), Ok(start), Ok(end)) = (l[1].parse::<i32>(), l[2].parse(), l[3].parse())
                        && y > 0
                    {
                        world.mods.windows.late_preseason = Some((y, start, end));
                    }
                }
                _ => {}
            }
        }
    }

    // 8. .jornal
    if let Some(text) = read("jornal") {
        let rows = lines_of(&text, 2);
        if !rows.is_empty() {
            let mut last_day = today_millis;
            let mut last_season = current_season;
            for l in rows {
                match l[0] {
                    "DATA" => {
                        if let Some((d, m, y)) = parse_dmy(l[1]) {
                            last_day = clock.date_at(today_millis, y, m - 1, d);
                        }
                    }
                    "TEMPORADA" => {
                        if let Ok(s) = l[1].parse() {
                            last_season = s;
                        }
                    }
                    _ => {}
                }
            }
            world.mods.news = Some(NewsState { last_day, last_season });
        }
    }

    // 9. .noticias
    if let Some(text) = read("noticias") {
        for l in lines_of(&text, 7) {
            if l[0] == "N"
                && let Ok(id) = l[1].parse()
            {
                world.mods.articles.push(Article {
                    id,
                    date: l[2].to_owned(),
                    section: l[3].to_owned(),
                    read: l[4] == "1",
                    title: l[5].to_owned(),
                    body: l[6].to_owned(),
                });
            }
        }
    }

    // 10. .mensal
    if let Some(text) = read("mensal") {
        for l in lines_of(&text, 2) {
            if l[0] == "MES"
                && let Ok(m) = l[1].parse()
            {
                world.mods.last_month_paid = Some(m);
            }
        }
    }

    // 11. .joias
    if let Some(text) = read("joias") {
        for c in lines_of(&text, 10) {
            world.mods.gems.push(Gem {
                key: c[0].to_owned(),
                name: c[1].to_owned(),
                country: c[2].parse().unwrap_or(0),
                position: c[3].parse().unwrap_or(0),
                club: non_dash(c[4]),
                year_revealed: c[5].parse().unwrap_or(0),
                age_revealed: c[6].parse().unwrap_or(0),
                initial_strength: c[7].parse().unwrap_or(-1),
                target: c[8].parse().unwrap_or(0),
                debut: c[9].parse().unwrap_or(0),
            });
        }
    }

    // 12. .comissao
    if let Some(text) = read("comissao") {
        for l in lines_of(&text, 2) {
            match l[0] {
                "MES" => {
                    world.mods.staff.candidates_month = l[1].parse().unwrap_or(0);
                }
                "STAFF" if l.len() >= 7 => {
                    if let Some(m) = parse_staff_member(&l) {
                        world.mods.staff.hired.retain(|x| x.role != m.role);
                        world.mods.staff.hired.push(m);
                    }
                }
                "CANDIDATO" if l.len() >= 7 => {
                    if let Some(m) = parse_staff_member(&l) {
                        world.mods.staff.candidates.push(m);
                    }
                }
                _ => {}
            }
        }
        world.mods.staff.hired.sort_by_key(|m| m.role);
    }

    // 13. .base
    if let Some(text) = read("base") {
        let mut kids = Vec::new();
        for c in lines_of(&text, 8) {
            kids.push(AcademyKid {
                key: c[0].to_owned(),
                ceiling: c[1].parse().unwrap_or(50),
                development_age: c[2].parse().unwrap_or(16.0),
                scout_error: c[3].parse().unwrap_or(0.0),
                professional: c[4] == "1",
                notified: c[5] == "1",
                year_joined: c[6].parse().unwrap_or(0),
                last_time: c[7].parse().unwrap_or(0.0),
                progress: Vec::new(),
            });
        }
        if !kids.is_empty() {
            world.mods.academy = Some(kids);
        }
    }

    // 14. .torcida
    if let Some(text) = read("torcida") {
        for l in lines_of(&text, 2) {
            match l[0] {
                "ELENCO" if l.len() >= 3 => {
                    if let Ok(strength) = l[2].parse() {
                        world.mods.fans.squad.push((l[1].to_owned(), strength));
                    }
                }
                "BASE" => {
                    world.mods.fans.academy.push(l[1].to_owned());
                }
                "MOTIVO" if l.len() >= 4 => {
                    let day = parse_dmy(l[1])
                        .map(|(d, m, y)| clock.date_at(today_millis, y, m - 1, d))
                        .unwrap_or(today_millis);
                    let change = l[2].trim_start_matches('+').parse().unwrap_or(0);
                    if let Some(why) = parse_fan_event(l[3]) {
                        world.mods.fans.reasons.push(FanReason { day, change, why });
                    }
                }
                _ => {}
            }
        }
    }

    // 15. .patrocinio
    if let Some(text) = read("patrocinio") {
        for l in lines_of(&text, 2) {
            match l[0] {
                "CONTRATO" if l.len() >= 8 => {
                    if let (Some(brand), Some(kind)) = (find_master_brand(l[1]), parse_master_kind(l[2])) {
                        world.mods.master_sponsor.contract = Some(MasterContract {
                            brand,
                            kind,
                            yearly: l[3].parse().unwrap_or(0),
                            bonus_top4: l[4].parse().unwrap_or(0),
                            bonus_league: l[5].parse().unwrap_or(0),
                            bonus_continental: l[6].parse().unwrap_or(0),
                            years: l[7].parse().unwrap_or(0),
                        });
                    }
                }
                "HIST" => {
                    if let Some(note) = parse_master_note(l[1]) {
                        world.mods.master_sponsor.history.push(note);
                    }
                }
                _ => {}
            }
        }
    }

    // 16. .cotas
    if let Some(text) = read("cotas") {
        for l in lines_of(&text, 2) {
            match l[0] {
                "CLUBE" => {
                    world.mods.sponsor_slots.club = l[1].parse().unwrap_or(-1);
                }
                "ATIVO" if l.len() >= 8 => {
                    if let Some(k) = parse_slot_contract(&l) {
                        world.mods.sponsor_slots.deals.push(k);
                    }
                }
                "OFERTA" if l.len() >= 8 => {
                    if let Some(k) = parse_slot_contract(&l) {
                        world.mods.sponsor_slots.offers.push(k);
                    }
                }
                "BUSCA" if l.len() >= 3 => {
                    if let (Some(slot), Ok(day)) = (parse_sponsor_slot_code(l[1]), l[2].parse()) {
                        world.mods.sponsor_slots.searches.push((slot, day));
                    }
                }
                "HIST" => {
                    if let Some(note) = parse_slot_note(l[1]) {
                        world.mods.sponsor_slots.history.push(note);
                    }
                }
                _ => {}
            }
        }
    }

    // 17. .investidor
    if let Some(text) = read("investidor") {
        let rows = lines_of(&text, 2);
        if !rows.is_empty() {
            for l in rows {
                match l[0] {
                    "SORTEIO" => world.mods.investor.year_drawn = l[1].parse().unwrap_or(0),
                    "PAGO" => world.mods.investor.year_paid = l[1].parse().unwrap_or(0),
                    "AVALIADO" => world.mods.investor.year_judged = l[1].parse().unwrap_or(0),
                    "COBRANCA" if l.len() >= 3 => {
                        world.mods.investor.club = l[1].parse().unwrap_or(-1);
                        world.mods.investor.complaints = l[2].parse().unwrap_or(0);
                    }
                    "OFERTA" if l.len() >= 5 => {
                        if let (Ok(day), Some(investor), Ok(now), Ok(yearly)) =
                            (l[1].parse(), find_owner(l[2]), l[3].parse(), l[4].parse())
                        {
                            world.mods.investor.offer = Some(InvestorOffer { day, investor, now, yearly });
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    // 18. .patrimonio
    if let Some(text) = read("patrimonio") {
        let rows = lines_of(&text, 2);
        if !rows.is_empty() {
            let mut assets = AssetsState { clubs: Vec::new(), last_season: current_season, index: Default::default() };
            for l in rows {
                match l[0] {
                    "TEMPORADA" => {
                        if let Ok(s) = l[1].parse() {
                            assets.last_season = s;
                        }
                    }
                    "CLUBE" if l.len() >= 13 => {
                        let Ok(id) = l[1].parse() else { continue };
                        let entry = ClubAssets {
                            id,
                            arena: l[2].parse().unwrap_or(0),
                            training_centre: l[3].parse().unwrap_or(0),
                            academy: l[4].parse().unwrap_or(0),
                            marketing: l[5].parse().unwrap_or(0),
                            stadium_base_name: l[6].to_owned(),
                            naming_brand: l[7].to_owned(),
                            naming_yearly: l[8].parse().unwrap_or(0),
                            naming_until: l[9].parse().unwrap_or(0),
                            campaign_season: l[10].parse().unwrap_or(0),
                            campaign_kind: l[11].parse().unwrap_or(0),
                            last_trials: l[12].parse().unwrap_or(0),
                        };
                        if let Some(existing) = assets.clubs.iter_mut().find(|c| c.id == id) {
                            *existing = entry;
                        } else {
                            assets.clubs.push(entry);
                        }
                    }
                    _ => {}
                }
            }
            world.mods.assets = Some(assets);
        }
    }

    // 19. .estadios
    if let Some(text) = read("estadios") {
        for l in lines_of(&text, 1) {
            match l[0] {
                "RENOMEADO" if l.len() >= 6 => {
                    if let (Ok(club), Ok(year)) = (l[1].parse(), l[2].parse()) {
                        let entry = StadiumRename {
                            club,
                            year,
                            old: l[3].to_owned(),
                            new: l[4].to_owned(),
                            legend: l[5].to_owned(),
                        };
                        if let Some(existing) = world.mods.stadiums.renamed.iter_mut().find(|r| r.club == club) {
                            *existing = entry;
                        } else {
                            world.mods.stadiums.renamed.push(entry);
                        }
                    }
                }
                "NUNCA" => world.mods.stadiums.never = true,
                "PENDENTE" => world.mods.stadiums.pending = true,
                _ => {}
            }
        }
    }

    // 20. .emprestimos
    if let Some(text) = read("emprestimos") {
        for l in lines_of(&text, 3) {
            if l[0] == "DIA"
                && let (Ok(season_seen), Ok(day_seen)) = (l[1].parse(), l[2].parse())
            {
                world.mods.loans = Some(LoansState { season_seen, day_seen });
            }
        }
    }

    // 21. .satelites
    if let Some(text) = read("satelites") {
        let rows = lines_of(&text, 2);
        if !rows.is_empty() {
            let mut state = SatellitesState { last_season: current_season, ..Default::default() };
            for l in rows {
                match l[0] {
                    "TEMPORADA" => state.last_season = l[1].parse().unwrap_or(current_season),
                    "INICIADO" => state.ai_started = l[1] == "1",
                    "VINCULO" if l.len() >= 9 => {
                        let Ok(satellite) = l[1].parse() else { continue };
                        let Ok(parent) = l[2].parse() else { continue };
                        let policy = match l[4] {
                            "BUSCAR_ACESSO" => SatellitePolicy::Promotion,
                            "GERAR_LUCRO" => SatellitePolicy::Profit,
                            _ => SatellitePolicy::YoungPlayers,
                        };
                        state.put(SatelliteLink {
                            satellite,
                            parent,
                            owned: l[3] == "1",
                            policy,
                            yearly_fee: l[5].parse().unwrap_or(0),
                            until: l[6].parse().unwrap_or(0),
                            since: l[7].parse().unwrap_or(0),
                            price_paid: l[8].parse().unwrap_or(0),
                        });
                    }
                    "TATICA" if l.len() >= 6 => {
                        let Ok(id) = l[1].parse() else { continue };
                        let tactic = SatelliteTactic {
                            mirror: l[2] == "1",
                            style: l[3].parse().unwrap_or(0),
                            marking: l[4].parse().unwrap_or(1),
                            side: l[5].parse().unwrap_or(0),
                        };
                        if let Some((_, existing)) = state.tactics.iter_mut().find(|(k, _)| *k == id) {
                            *existing = tactic;
                        } else {
                            state.tactics.push((id, tactic));
                        }
                    }
                    "PAPEL" if l.len() >= 3 => {
                        let role = match l[2] {
                            "TITULAR_ABSOLUTO" => LoanRole::Starter,
                            "RESERVA" => LoanRole::Reserve,
                            _ => LoanRole::Regular,
                        };
                        let key = l[1].to_owned();
                        if let Some((_, existing)) = state.roles.iter_mut().find(|(k, _)| k == &key) {
                            *existing = role;
                        } else {
                            state.roles.push((key, role));
                        }
                    }
                    "HIST" if l.len() >= 6 => {
                        if let Ok(year) = l[1].parse()
                            && let Some(event) = parse_satellite_event(l[2], l[5])
                        {
                            state.history.push(SatelliteNote {
                                year,
                                parent: non_dash(l[3]),
                                satellite: non_dash(l[4]),
                                event,
                            });
                        }
                    }
                    _ => {}
                }
            }
            world.mods.satellites = Some(state);
        }
    }

    // 22. .credito
    if let Some(text) = read("credito") {
        let rows = lines_of(&text, 2);
        if !rows.is_empty() {
            let mut state = CreditState::default();
            for l in rows {
                match l[0] {
                    "PROXIMO_ID" => state.next_id = l[1].parse().unwrap_or(1),
                    "EMPRESTIMO" if l.len() >= 12 => {
                        let Ok(club) = l[1].parse() else { continue };
                        let loan = BankLoan {
                            club,
                            id: l[2].parse().unwrap_or(0),
                            original: l[3].parse().unwrap_or(0),
                            balance: l[4].parse().unwrap_or(0),
                            instalments: l[5].parse().unwrap_or(0),
                            paid: l[6].parse().unwrap_or(0),
                            instalment: l[7].parse().unwrap_or(0),
                            monthly_rate: l[8].parse().unwrap_or(0.0),
                            months_late: l[9].parse().unwrap_or(0),
                            year: l[10].parse().unwrap_or(0),
                            month: l[11].parse().unwrap_or(0),
                        };
                        if let Some((_, list)) = state.loans.iter_mut().find(|(c, _)| *c == club) {
                            list.push(loan);
                        } else {
                            state.loans.push((club, vec![loan]));
                        }
                    }
                    "PUNICAO" if l.len() >= 6 => {
                        let Ok(club) = l[1].parse() else { continue };
                        let stage = match l[2] {
                            "ADVERTENCIA" => CreditStage::Warning,
                            "TRANSFER_BAN" => CreditStage::TransferBan,
                            "INTERVENCAO" => CreditStage::Intervention,
                            _ => CreditStage::Normal,
                        };
                        let status = CreditStatus {
                            club,
                            stage,
                            points_deducted: l[3].parse().unwrap_or(0),
                            last_deduction_year: l[4].parse().unwrap_or(0),
                            withheld: l[5].parse().unwrap_or(0),
                        };
                        if let Some(existing) = state.statuses.iter_mut().find(|s| s.club == club) {
                            *existing = status;
                        } else {
                            state.statuses.push(status);
                        }
                    }
                    _ => {}
                }
            }
            world.mods.credit = Some(state);
        }
    }

    // 23. .supermundial
    if let Some(text) = read("supermundial") {
        let mut sm = SuperMundialState::default();
        if let Some(ft) = world.game.friendly_tournament
            && world.competition(ft).name == SUPER_MUNDIAL_NAME
        {
            sm.tournament_named = true;
        }
        for l in lines_of(&text, 2) {
            match l[0] {
                "RENOMEADO" => sm.renamed = l[1] == "1",
                "ANO_COEF" => {
                    if let Ok(year) = l[1].parse() {
                        sm.coefficients.entry(year).or_default();
                    }
                }
                "COEF" if l.len() >= 4 => {
                    if let (Ok(year), Ok(club), Ok(val)) = (l[1].parse(), l[2].parse(), l[3].parse()) {
                        sm.coefficients.entry(year).or_default().insert(club, val);
                    }
                }
                "SEDE" if l.len() >= 4 => {
                    if let (Ok(year), Ok(country)) = (l[1].parse(), l[2].parse()) {
                        sm.hosts.insert(year, (country, l[3].to_owned()));
                    }
                }
                "VAGA" if l.len() >= 9 => {
                    if let (Ok(year), Ok(club), Ok(country), Ok(confederation)) =
                        (l[1].parse(), l[2].parse(), l[4].parse(), l[5].parse())
                    {
                        let route = parse_super_mundial_route(l[6], country);
                        let slot = SuperMundialSlot {
                            club,
                            name: l[3].to_owned(),
                            country,
                            confederation,
                            route,
                            coefficient: l[7].parse().unwrap_or(0.0),
                            group: l[8].parse().unwrap_or(-1),
                        };
                        sm.qualified.entry(year).or_default().push(slot);
                    }
                }
                "DIAS" if l.len() >= 3 => {
                    if let Ok(year) = l[1].parse() {
                        let days: Vec<i32> = l[2..].iter().filter_map(|d| d.parse().ok()).collect();
                        sm.days.insert(year, days);
                    }
                }
                "PAGO" if l.len() >= 3 => {
                    if let (Ok(year), Ok(day)) = (l[1].parse(), l[2].parse()) {
                        sm.paid.entry(year).or_default().insert(day);
                    }
                }
                "EDICAO" if l.len() >= 11 => {
                    if let Ok(year) = l[1].parse() {
                        sm.editions.insert(
                            year,
                            SuperMundialEdition {
                                year,
                                host: l[2].parse().unwrap_or(-1),
                                city: l[3].to_owned(),
                                champion: l[4].to_owned(),
                                champion_id: l[5].parse().unwrap_or(-1),
                                runner_up: l[6].to_owned(),
                                runner_up_id: l[7].parse().unwrap_or(-1),
                                best_player: parse_super_mundial_award(l[8]),
                                top_scorer: parse_super_mundial_award(l[9]),
                                goalkeeper: parse_super_mundial_award(l[10]),
                            },
                        );
                    }
                }
                _ => {}
            }
        }
        world.mods.super_mundial = sm;
    }

    // 24. .base_camp and .base_hist
    if let Some(text) = read("base_camp") {
        for l in lines_of(&text, 2) {
            match l[0] {
                "CFG" if l.len() >= 7 => {
                    world.mods.youth_league.season = l[1].parse().unwrap_or(-1);
                    world.mods.youth_league.country = l[2].parse().unwrap_or(-1);
                    world.mods.youth_league.finished = l[3] == "1";
                    world.mods.youth_league.style = l[4].parse().unwrap_or(-1);
                    world.mods.youth_league.marking = l[5].parse().unwrap_or(0);
                    world.mods.youth_league.side = l[6].parse().unwrap_or(0);
                }
                "CLUBE" if l.len() >= 3 => {
                    if let Ok(id) = l[1].parse() {
                        world.mods.youth_league.clubs.push((id, l[2].to_owned()));
                    }
                }
                "TITULAR" => {
                    world.mods.youth_league.priority_starters.push(l[1].to_owned());
                }
                "JOGO" if l.len() >= 14 => {
                    let round = l[1].parse().unwrap_or(1);
                    let day = l[2].parse().unwrap_or(0);
                    let date = parse_dmy(l[3]).unwrap_or((1, 1, 2023));
                    let home = l[4].parse().unwrap_or(-1);
                    let away = l[5].parse().unwrap_or(-1);
                    let home_name = l[6].to_owned();
                    let away_name = l[7].to_owned();
                    let played = l[8] == "1";
                    let home_goals = l[9].parse().unwrap_or(0);
                    let away_goals = l[10].parse().unwrap_or(0);
                    let home_shots = l[11].parse().unwrap_or(0);
                    let away_shots = l[12].parse().unwrap_or(0);
                    let home_possession = l[13].parse().unwrap_or(50);
                    let goals = l
                        .get(14)
                        .filter(|s| !s.is_empty())
                        .map(|s| s.split(";;").filter_map(parse_youth_league_goal).collect())
                        .unwrap_or_default();
                    world.mods.youth_league.matches.push(YouthLeagueMatch {
                        round,
                        day,
                        date,
                        home,
                        away,
                        home_name,
                        away_name,
                        played,
                        home_goals,
                        away_goals,
                        home_shots,
                        away_shots,
                        home_possession,
                        goals,
                    });
                }
                "STAT" if l.len() >= 12 => {
                    world.mods.youth_league.stats.push(YouthLeagueStats {
                        key: l[1].to_owned(),
                        name: l[2].to_owned(),
                        country: l[3].parse().unwrap_or(0),
                        position: l[4].parse().unwrap_or(0),
                        age: l[5].parse().unwrap_or(16),
                        club: l[6].parse().unwrap_or(-1),
                        club_name: l[7].to_owned(),
                        games: l[8].parse().unwrap_or(0),
                        goals: l[9].parse().unwrap_or(0),
                        assists: l[10].parse().unwrap_or(0),
                        rating_sum: l[11].replace(',', ".").parse().unwrap_or(0.0),
                    });
                }
                _ => {}
            }
        }
    }
    if let Some(text) = read("base_hist") {
        let mut hist = Vec::new();
        for l in lines_of(&text, 7) {
            let Ok(year) = l[0].parse() else { continue };
            hist.push(YouthLeagueChampion {
                year,
                country: l[1].parse().unwrap_or(-1),
                champion: l[2].to_owned(),
                runner_up: l[3].to_owned(),
                top_scorer: parse_youth_champion_scorer(l[4]),
                best_player: parse_youth_champion_best(l[5]),
                player_position: l[6].parse().unwrap_or(-1),
            });
        }
        hist.sort_by(|a, b| b.year.cmp(&a.year));
        world.mods.youth_league.history = hist;
    }

    // 25. .olheiros
    if let Some(text) = read("olheiros") {
        for l in lines_of(&text, 3) {
            let key = l[0].to_owned();
            let done = l[1] == "1";
            let since = l[2].parse().unwrap_or(0);
            if let Some(existing) = world.mods.scouting.iter_mut().find(|o| o.key == key) {
                existing.done = done;
                existing.since = since;
            } else {
                world.mods.scouting.push(ScoutObservation { key, done, since });
            }
        }
    }

    // 26. .caixa
    if let Some(text) = read("caixa") {
        let mut months = BTreeMap::new();
        let mut days = BTreeMap::new();
        for l in lines_of(&text, 2) {
            match l[0] {
                "MES" if l.len() >= 16 => {
                    if let (Ok(month), Ok(season), Ok(club), Ok(cash)) =
                        (l[1].parse(), l[2].parse(), l[3].parse(), l[4].parse())
                    {
                        let values: Vec<i64> = l[5..16].iter().map(|v| v.parse().unwrap_or(0)).collect();
                        months.insert(month, CashMonth { month, season, club, cash, values });
                    }
                }
                "DIA" if l.len() >= 3 => {
                    if let (Ok(day), Ok(cash)) = (l[1].parse(), l[2].parse()) {
                        days.insert(day, cash);
                    }
                }
                _ => {}
            }
        }
        world.mods.cash_book = CashBook { months, days, borrowed: Default::default() };
    }
}

fn lines_of(text: &str, min_cols: usize) -> Vec<Vec<&str>> {
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.split('\t').collect::<Vec<&str>>())
        .filter(|c| c.len() >= min_cols)
        .collect()
}

fn non_dash(s: &str) -> Option<String> {
    (!s.is_empty() && s != "-").then(|| s.to_owned())
}

fn find_brand(s: &str) -> Option<(u16, u16)> {
    if s.is_empty() {
        return None;
    }
    for (a, _) in brands::BRAND_FIRST.iter().enumerate() {
        for (b, _) in brands::BRAND_SECOND.iter().enumerate() {
            if brands::brand((a as u16, b as u16)) == s {
                return Some((a as u16, b as u16));
            }
        }
    }
    None
}

fn find_owner(s: &str) -> Option<(u16, u16)> {
    if s.is_empty() {
        return None;
    }
    for (a, _) in brands::OWNER_FIRST.iter().enumerate() {
        for (b, _) in brands::OWNER_SECOND.iter().enumerate() {
            if brands::owner((a as u16, b as u16)) == s {
                return Some((a as u16, b as u16));
            }
        }
    }
    None
}

fn find_master_brand(s: &str) -> Option<u16> {
    brands::MASTER_BRANDS.iter().position(|&b| b == s).map(|i| i as u16)
}

fn find_slot_brand(s: &str) -> Option<(u16, u16)> {
    for (a, _) in brands::BRAND_FIRST.iter().enumerate() {
        for (r, _) in brands::SLOT_LINES.iter().enumerate() {
            if brands::slot_brand((a as u16, r as u16)) == s {
                return Some((a as u16, r as u16));
            }
        }
    }
    None
}

fn find_staff_name(s: &str) -> Option<(u16, u16)> {
    for (a, _) in brands::STAFF_FIRST_NAMES.iter().enumerate() {
        for (b, _) in brands::STAFF_SURNAMES.iter().enumerate() {
            if brands::staff((a as u16, b as u16)) == s {
                return Some((a as u16, b as u16));
            }
        }
    }
    None
}

fn parse_sponsorship_kind(s: &str) -> SponsorshipKind {
    match s {
        "Fixo" => SponsorshipKind::Fixed,
        "Misto" => SponsorshipKind::Mixed,
        "Arriscado" => SponsorshipKind::Risky,
        "Ligado ao dono" => SponsorshipKind::OwnerLinked,
        _ => SponsorshipKind::None,
    }
}

fn parse_award_kind(s: &str) -> Option<AwardKind> {
    match s {
        "BOLA" => Some(AwardKind::BallonDor),
        "CHUTEIRA" => Some(AwardKind::GoldenShoe),
        "LUVA" => Some(AwardKind::GoldenGlove),
        "GOLDEN_BOY" => Some(AwardKind::GoldenBoy),
        "SELECAO" => Some(AwardKind::TeamOfTheYear),
        "TECNICO" => Some(AwardKind::CoachOfTheYear),
        _ => None,
    }
}

fn parse_competition_label(s: &str) -> CompetitionLabel {
    match s {
        "Mundial de Clubes" => CompetitionLabel::ClubWorldCup,
        "Copa Intercontinental" => CompetitionLabel::Intercontinental,
        "Torneio Amistoso" => CompetitionLabel::FriendlyTournament,
        "Super Mundial de Clubes" => CompetitionLabel::SuperMundial,
        other => CompetitionLabel::Saved(other.to_owned()),
    }
}

fn parse_season_title(s: &str) -> Option<SeasonTitle> {
    if let Some(comp) = s.strip_prefix("Campeão ") {
        Some(SeasonTitle { runner_up: false, competition: parse_competition_label(comp) })
    } else {
        s.strip_prefix("Vice ").map(|comp| SeasonTitle { runner_up: true, competition: parse_competition_label(comp) })
    }
}

fn parse_season_titles(s: &str) -> Vec<SeasonTitle> {
    if s.is_empty() {
        return Vec::new();
    }
    s.split(" · ").filter_map(parse_season_title).collect()
}

fn parse_award_extra(kind: AwardKind, extra: &str) -> AwardExtra {
    match kind {
        AwardKind::GoldenShoe => extra
            .replace(',', ".")
            .parse::<f64>()
            .map(AwardExtra::WeightedGoals)
            .unwrap_or(AwardExtra::None),
        AwardKind::TeamOfTheYear => {
            let slot = match extra {
                "Goleiro" => Some(TeamSlot::Goalkeeper),
                "Lateral Direito" => Some(TeamSlot::RightBack),
                "Zagueiro" => Some(TeamSlot::CentreBack),
                "Lateral Esquerdo" => Some(TeamSlot::LeftBack),
                "Meia" => Some(TeamSlot::Midfielder),
                "Atacante" => Some(TeamSlot::Forward),
                _ => None,
            };
            slot.map(AwardExtra::Slot).unwrap_or(AwardExtra::None)
        }
        AwardKind::CoachOfTheYear => {
            let mut campaign = None;
            let mut titles = Vec::new();
            for part in extra.split(" · ").filter(|p| !p.is_empty()) {
                if let Some( title) = parse_season_title(part) {
                    titles.push(title);
                } else if let Some((pos_str, rest)) = part.split_once("º no ")
                    && let Some((league_str, exp_str)) = rest.rsplit_once(" (previsto ")
                    && let Some(exp_num) = exp_str.strip_suffix("º)")
                    && let (Ok(position), Ok(expected)) = (pos_str.parse(), exp_num.parse())
                {
                    campaign = Some(LeagueCampaign {
                        league: parse_competition_label(league_str),
                        position,
                        expected,
                    });
                }
            }
            AwardExtra::Coach(CoachSummary { campaign, titles })
        }
        _ => AwardExtra::None,
    }
}

fn parse_club_top_scorer(s: &str) -> Option<(String, i32)> {
    let s = s.strip_suffix(')')?;
    let (name, goals_str) = s.rsplit_once(" (")?;
    Some((name.to_owned(), goals_str.parse().ok()?))
}

fn parse_dmy(s: &str) -> Option<(i32, i32, i32)> {
    let mut parts = s.split('/');
    let day = parts.next()?.parse().ok()?;
    let month = parts.next()?.parse().ok()?;
    let year = parts.next()?.parse().ok()?;
    Some((day, month, year))
}

fn parse_staff_member(l: &[&str]) -> Option<StaffMember> {
    let role = match l[1] {
        "ANALISTA" => StaffRole::Analyst,
        "AUXILIAR" => StaffRole::Assistant,
        "PREPARADOR" => StaffRole::FitnessCoach,
        _ => return None,
    };
    let name = find_staff_name(l[2])?;
    let level = l[3].parse().ok()?;
    let salary = l[4].parse().ok()?;
    let profile = match l[5] {
        "Acadêmico" => 0,
        "Ex-jogador" => 1,
        "Veio da base" => 2,
        "Estrangeiro" => 3,
        "Ex-seleção" => 4,
        "Especialista em dados" => 5,
        _ => 0,
    };
    let since = l[6].parse().unwrap_or(0);
    Some(StaffMember { role, name, level, salary, profile, since })
}

fn parse_fan_event(s: &str) -> Option<FanEvent> {
    if let Some(rest) = s.strip_prefix("Garoto da base ")
        && let Some(player) = rest.strip_suffix(" sobe ao profissional")
    {
        return Some(FanEvent::AcademyPromotion { player: player.to_owned() });
    }
    if let Some(player) = s.strip_prefix("Chega um craque mundial: ") {
        return Some(FanEvent::WorldStarSigned { player: player.to_owned() });
    }
    if let Some(player) = s.strip_prefix("Contratação de impacto: ") {
        return Some(FanEvent::ImpactSigning { player: player.to_owned() });
    }
    if let Some(rest) = s.strip_prefix("Venda do ídolo ")
        && let Some((player, club)) = rest.rsplit_once(" para o ")
    {
        return Some(FanEvent::IdolSold { player: player.to_owned(), club: club.to_owned() });
    }
    if let Some(rest) = s.strip_prefix("Saída de ")
        && let Some(player) = rest.strip_suffix(", um dos melhores do elenco")
    {
        return Some(FanEvent::TopPlayerLeft { player: player.to_owned() });
    }
    if let Some(inv) = s.strip_prefix("Novo dono: ")
        && let Some(investor) = find_owner(inv)
    {
        return Some(FanEvent::NewOwner { investor });
    }
    if s == "O dono desistiu do clube" {
        return Some(FanEvent::OwnerGaveUp);
    }
    if s == "Conforto e hospitalidade da Arena" {
        return Some(FanEvent::ArenaComfort);
    }
    if let Some(facility) = s.strip_prefix("Inauguração: ")
        && let Some((pillar, level)) = find_pillar_facility(facility)
    {
        return Some(FanEvent::Inauguration { pillar, level });
    }
    if let Some(rest) = s.strip_prefix("Venda de Naming Rights do estádio (")
        && let Some(stadium) = rest.strip_suffix(')')
    {
        return Some(FanEvent::NamingRightsSold { stadium: stadium.to_owned() });
    }
    match s {
        "Campanha Nacional de Sócios e Camisas" => return Some(FanEvent::Campaign { kind: 1 }),
        "Excursão Internacional da marca" => return Some(FanEvent::Campaign { kind: 2 }),
        "Festival Global e Tour Mundial" => return Some(FanEvent::Campaign { kind: 3 }),
        "Título do Campeonato de Base Sub-20" => return Some(FanEvent::YouthLeagueTitle),
        "Vice-campeão do Campeonato de Base Sub-20" => return Some(FanEvent::YouthLeagueRunnerUp),
        _ => {}
    }
    if let Some(stadium) = s.strip_prefix("Estádio rebatizado: ") {
        return Some(FanEvent::StadiumRenamed { stadium: stadium.to_owned() });
    }
    None
}

fn find_pillar_facility(s: &str) -> Option<(Pillar, i32)> {
    const FACILITIES: &[(Pillar, i32, &str)] = &[
        (Pillar::Arena, 1, "Gramado Híbrido e Drenagem"),
        (Pillar::Arena, 2, "Iluminação LED e Acústica de Caldeirão"),
        (Pillar::Arena, 3, "Anel VIP e Hospitalidade Corporativa"),
        (Pillar::Arena, 4, "Cobertura Completa e Esplanada Comercial"),
        (Pillar::Arena, 5, "Mega Arena Padrão Mundial (Teto Retrátil 360°)"),
        (Pillar::TrainingCentre, 1, "Centro de Recuperação e Fisioterapia"),
        (Pillar::TrainingCentre, 2, "Laboratório de Fisiologia e Nutrição"),
        (Pillar::TrainingCentre, 3, "CT Integrado de Alto Rendimento"),
        (Pillar::TrainingCentre, 4, "Complexo Científico e Biomecânico"),
        (Pillar::TrainingCentre, 5, "Cidade Esportiva Padrão Mundial"),
        (Pillar::Academy, 1, "Alojamento e Escola de Base"),
        (Pillar::Academy, 2, "Centro de Formação Regional"),
        (Pillar::Academy, 3, "Academia Nacional de Talentos"),
        (Pillar::Academy, 4, "Centro de Excelência Olímpica Sub-20"),
        (Pillar::Academy, 5, "La Masia / Academia Global de Elite"),
        (Pillar::Marketing, 1, "Loja Oficial e Mídia Digital"),
        (Pillar::Marketing, 2, "Estúdio Próprio e Licenciamento Nacional"),
        (Pillar::Marketing, 3, "Embaixadas Internacionais da Marca"),
        (Pillar::Marketing, 4, "Plataforma Global de Streaming e Franquias"),
        (Pillar::Marketing, 5, "Marca Global Top-10 do Mundo"),
    ];
    FACILITIES.iter().find(|&&(_, _, name)| name == s).map(|&(p, l, _)| (p, l))
}

fn parse_master_kind(s: &str) -> Option<MasterKind> {
    match s {
        "Fixo" => Some(MasterKind::Fixed),
        "Misto" => Some(MasterKind::Mixed),
        "Arriscado" => Some(MasterKind::Risky),
        _ => None,
    }
}

fn parse_mi(s: &str) -> Option<i64> {
    let num = s.trim().strip_suffix(" mi").unwrap_or(s.trim()).replace(',', ".");
    let val: f64 = num.parse().ok()?;
    Some((val * 1_000_000.0).round() as i64)
}

fn parse_master_note(s: &str) -> Option<MasterNote> {
    let (year_str, rest) = s.split_once(": ")?;
    let year: i32 = year_str.parse().ok()?;
    if let Some(rest) = rest.strip_prefix("assinou com ") {
        let (brand_kind, desc) = rest.split_once(") - ")?;
        let (brand_str, kind_str) = brand_kind.rsplit_once(" (")?;
        let brand = find_master_brand(brand_str)?;
        let kind = parse_master_kind(kind_str)?;
        let (main_desc, bonus_desc) = match desc.split_once(" · bônus: ") {
            Some((a, b)) => (a, Some(b)),
            None => (desc, None),
        };
        let (yearly_str, years_part) = main_desc.split_once(" por ano, ")?;
        let yearly = parse_mi(yearly_str)?;
        let years: i32 = years_part.split_whitespace().next()?.parse().ok()?;
        let (mut bonus_top4, mut bonus_league, mut bonus_continental) = (0, 0, 0);
        if let Some(b) = bonus_desc {
            for part in b.split(", ") {
                if let Some(v) = part.strip_prefix("top 4 ") {
                    bonus_top4 = parse_mi(v).unwrap_or(0);
                } else if let Some(v) = part.strip_prefix("liga ") {
                    bonus_league = parse_mi(v).unwrap_or(0);
                } else if let Some(v) = part.strip_prefix("continental ") {
                    bonus_continental = parse_mi(v).unwrap_or(0);
                }
            }
        }
        return Some(MasterNote::Signed {
            year,
            contract: MasterContract {
                brand,
                kind,
                yearly,
                bonus_top4,
                bonus_league,
                bonus_continental,
                years,
            },
        });
    }
    if let Some(rest) = rest.strip_prefix("bônus de ")
        && let Some(rest) = rest.strip_suffix(')')
        && let Some((amount_str, reasons_str)) = rest.split_once(" (")
    {
        let amount = parse_mi(amount_str)?;
        let mut reasons = Vec::new();
        for r in reasons_str.split(", ") {
            if r == "título da liga" {
                reasons.push(MasterBonusReason::LeagueTitle);
            } else if r == "título continental" {
                reasons.push(MasterBonusReason::ContinentalTitle);
            } else if let Some(p) = r.strip_suffix("º lugar")
                && let Ok(place) = p.parse()
            {
                reasons.push(MasterBonusReason::Place(place));
            }
        }
        return Some(MasterNote::Bonus { year, amount, reasons });
    }
    if let Some(rest) = rest.strip_prefix("rescindiu com ")
        && let Some(rest) = rest.strip_suffix(')')
        && let Some((brand_str, fine_str)) = rest.rsplit_once(" (multa de ")
    {
        let brand = find_master_brand(brand_str)?;
        let fine = parse_mi(fine_str)?;
        return Some(MasterNote::Ended { year, brand, fine });
    }
    None
}

fn parse_sponsor_slot_code(s: &str) -> Option<SponsorSlot> {
    match s {
        "MANGA" | "Manga" | "manga" => Some(SponsorSlot::Sleeve),
        "COSTAS" | "Costas" | "costas" => Some(SponsorSlot::Back),
        "CALCAO" | "Calção" | "calção" => Some(SponsorSlot::Shorts),
        "MATERIAL" | "Material esportivo" | "material esportivo" => Some(SponsorSlot::Kit),
        "ESTADIO" | "Nome do estádio" | "nome do estádio" => Some(SponsorSlot::Stadium),
        "PARCEIRO" | "Parceiro oficial" | "parceiro oficial" => Some(SponsorSlot::Partner),
        _ => None,
    }
}

fn parse_slot_kind(s: &str) -> Option<SlotKind> {
    match s {
        "Fixo" => Some(SlotKind::Fixed),
        "Curto" => Some(SlotKind::Short),
        "Com bônus" => Some(SlotKind::WithBonus),
        _ => None,
    }
}

fn parse_slot_contract(l: &[&str]) -> Option<SlotContract> {
    let slot = parse_sponsor_slot_code(l[1])?;
    let brand = find_slot_brand(l[2])?;
    let kind = parse_slot_kind(l[3])?;
    Some(SlotContract {
        slot,
        brand,
        kind,
        yearly: l[4].parse().ok()?,
        bonus: l[5].parse().ok()?,
        years: l[6].parse().ok()?,
        valid_until: l[7].parse().unwrap_or(0),
    })
}

fn parse_slot_note(s: &str) -> Option<SlotNote> {
    let (year_str, rest) = s.split_once(": ")?;
    let year: i32 = year_str.parse().ok()?;
    if let Some(amount_str) = rest.strip_prefix("bônus de título das cotas, ") {
        return Some(SlotNote::TitleBonus { year, amount: parse_mi(amount_str)? });
    }
    if let Some(rest) = rest.strip_prefix("rescindiu ")
        && let Some(rest) = rest.strip_suffix(')')
        && let Some((left, fine_str)) = rest.rsplit_once(" (multa de ")
        && let Some((slot_str, brand_str)) = left.split_once(" com ")
    {
        return Some(SlotNote::Ended {
            year,
            slot: parse_sponsor_slot_code(slot_str)?,
            brand: find_slot_brand(brand_str)?,
            fine: parse_mi(fine_str)?,
        });
    }
    let (left, desc) = rest.split_once(") - ")?;
    let (slot_brand, kind_str) = left.rsplit_once(" (")?;
    let (slot_str, brand_str) = slot_brand.split_once(" com ")?;
    let slot = parse_sponsor_slot_code(slot_str)?;
    let brand = find_slot_brand(brand_str)?;
    let kind = parse_slot_kind(kind_str)?;
    let (main_desc, bonus_desc) = match desc.split_once(" · bônus por título ") {
        Some((a, b)) => (a, Some(b)),
        None => (desc, None),
    };
    let (yearly_str, years_part) = main_desc.split_once(" por ano, ")?;
    let yearly = parse_mi(yearly_str)?;
    let years: i32 = years_part.split_whitespace().next()?.parse().ok()?;
    let bonus = bonus_desc.and_then(parse_mi).unwrap_or(0);
    Some(SlotNote::Signed {
        year,
        contract: SlotContract { slot, brand, kind, yearly, bonus, years, valid_until: 0 },
    })
}

/// Parses a `best.C.c(long)` string ("1 milhão 406 mil", "190 milhões ", "R$ 0") back into `i64`.
fn parse_money_c(s: &str) -> Option<i64> {
    let s = s.trim().trim_start_matches('+').trim();
    if s.starts_with("R$ 0") || s == "0 mil" || s == "0" {
        return Some(0);
    }
    let tokens: Vec<&str> = s.split_whitespace().collect();
    if tokens.is_empty() {
        return None;
    }
    let mut total: i64 = 0;
    let mut i = 0;
    while i < tokens.len() {
        let Ok(n) = tokens[i].parse::<i64>() else {
            i += 1;
            continue;
        };
        if i + 1 < tokens.len() {
            let mult = match tokens[i + 1] {
                "bilhão" | "bilhões" => Some(1_000_000_000),
                "milhão" | "milhões" => Some(1_000_000),
                "mil" => Some(1_000),
                _ => None,
            };
            if let Some(m) = mult {
                total += n * m;
                i += 2;
                continue;
            }
        }
        total += n;
        i += 1;
    }
    Some(total)
}

fn parse_satellite_event(kind: &str, detail: &str) -> Option<SatelliteEvent> {
    match kind {
        "Parceria" => {
            let fee_str = detail.strip_prefix("Contrato de 3 anos (")?.strip_suffix("/ano)")?;
            Some(SatelliteEvent::Partnership { fee: parse_money_c(fee_str)? })
        }
        "Renovação" => {
            let rest = detail.strip_prefix("Parceria renovada até ")?.strip_suffix("/ano)")?;
            let (until_str, fee_str) = rest.split_once(" (")?;
            Some(SatelliteEvent::Renewal { until: until_str.parse().ok()?, fee: parse_money_c(fee_str)? })
        }
        "Rescisão" => {
            if detail == "Fim de contrato" {
                Some(SatelliteEvent::Termination { fine: 0 })
            } else {
                let fine_str = detail.strip_prefix("Multa paga: ")?;
                Some(SatelliteEvent::Termination { fine: parse_money_c(fine_str)? })
            }
        }
        "Aquisição" => {
            let price_str = detail.strip_prefix("Comprado por ")?;
            Some(SatelliteEvent::Acquisition { price: parse_money_c(price_str)? })
        }
        "Venda de Clube" => {
            let price_str = detail.strip_prefix("Vendido por ")?;
            Some(SatelliteEvent::ClubSale { price: parse_money_c(price_str)? })
        }
        "Injeção de Caixa" => {
            let amount_str = detail.strip_prefix('+')?.strip_suffix(" transferidos ao satélite")?;
            Some(SatelliteEvent::CashInjection { amount: parse_money_c(amount_str)? })
        }
        "Retirada de Lucro" => {
            let rest = detail.strip_prefix("Retirado ")?.strip_suffix(" após 15% taxas)")?;
            let (amount_str, net_str) = rest.split_once(" (líquido ")?;
            Some(SatelliteEvent::ProfitWithdrawal {
                amount: parse_money_c(amount_str)?,
                net: parse_money_c(net_str)?,
            })
        }
        "Patrimônio" => {
            let rest = detail.strip_prefix("Modernizou ")?.strip_suffix(')')?;
            let (pillar_str, level_str) = rest.rsplit_once(" (Nível ")?;
            let pillar = match pillar_str {
                "Modernização da Arena" => Pillar::Arena,
                "CT e Departamento Médico" => Pillar::TrainingCentre,
                "Academia de Base" => Pillar::Academy,
                "Marketing Global e Comercial" => Pillar::Marketing,
                _ => return None,
            };
            Some(SatelliteEvent::Assets { pillar, level: level_str.parse().ok()? })
        }
        "Empréstimo" => {
            let (left, role_str) = detail.rsplit_once(") emprestado como ")?;
            let (player, age_str_f) = left.rsplit_once(" (")?;
            let (age_str, strength_str) = age_str_f.split_once("a, F")?;
            let role = match role_str {
                "Titular Absoluto" => LoanRole::Starter,
                "Reserva" => LoanRole::Reserve,
                _ => LoanRole::Regular,
            };
            Some(SatelliteEvent::Loan {
                player: player.to_owned(),
                age: age_str.parse().ok()?,
                strength: strength_str.parse().ok()?,
                role,
            })
        }
        "Retorno" => {
            let player = detail.strip_suffix(" chamado de volta à matriz")?;
            Some(SatelliteEvent::Return { player: player.to_owned() })
        }
        "Transferência p/ Matriz" => {
            let (left, price_str) = detail.rsplit_once(") contratado por ")?;
            let (player, strength_str) = left.rsplit_once(" (F")?;
            let cost = if price_str.starts_with("R$ 0") {
                0
            } else {
                parse_money_c(price_str.strip_suffix(" (-25%)").unwrap_or(price_str))?
            };
            Some(SatelliteEvent::ToParent {
                player: player.to_owned(),
                strength: strength_str.parse().ok()?,
                cost,
            })
        }
        "Cessão Definitiva" => {
            let left = detail.strip_suffix(") cedido em definitivo ao satélite (R$ 0)")?;
            let (player, strength_str) = left.rsplit_once(" (F")?;
            Some(SatelliteEvent::Definitive {
                player: player.to_owned(),
                strength: strength_str.parse().ok()?,
            })
        }
        "Captação de Base" => {
            let rest = detail.strip_prefix("Júnior ")?;
            let (left, right) = rest.rsplit_once("a) levado para ")?;
            let (player, age_str) = left.rsplit_once(" (")?;
            let (to_str, price_str) = right.split_once(" por ")?;
            let professional = to_str == "o profissional";
            let cost = parse_money_c(price_str)?;
            Some(SatelliteEvent::YouthPull {
                player: player.to_owned(),
                age: age_str.parse().ok()?,
                professional,
                cost,
            })
        }
        "Mais-Valia (20%)" => {
            let rest = detail.strip_prefix('+')?;
            let (amount_str, sale_str) = rest.split_once(" pela venda de ")?;
            let (player_str, buyer_str) = sale_str.rsplit_once(" ao ")?;
            Some(SatelliteEvent::SellOn {
                amount: parse_money_c(amount_str)?,
                player: (player_str != "atleta").then(|| player_str.to_owned()),
                buyer: (buyer_str != "exterior").then(|| buyer_str.to_owned()),
            })
        }
        "Aquisição IA" => {
            let rest = detail.strip_prefix("Comprado por ")?.strip_suffix(')')?;
            let (price_str, policy_str) = rest.rsplit_once(" (")?;
            let policy = match policy_str {
                "Buscar acesso e títulos" => SatellitePolicy::Promotion,
                "Gerar lucro para o grupo" => SatellitePolicy::Profit,
                _ => SatellitePolicy::YoungPlayers,
            };
            Some(SatelliteEvent::AiAcquisition { price: parse_money_c(price_str)?, policy })
        }
        "Parceria IA" => {
            let fee_str = detail.strip_prefix("Parceria firmada (")?.strip_suffix("/ano)")?;
            Some(SatelliteEvent::AiPartnership { fee: parse_money_c(fee_str)? })
        }
        "Empréstimo IA" => {
            let left = detail.strip_suffix(" emprestado ao satélite")?;
            if let Some(left_age) = left.strip_suffix("a)")
                && let Some((player, age_str)) = left_age.rsplit_once(" (")
                && let Ok(age) = age_str.parse()
            {
                Some(SatelliteEvent::AiLoan { player: player.to_owned(), age: Some(age) })
            } else {
                Some(SatelliteEvent::AiLoan { player: left.to_owned(), age: None })
            }
        }
        "Promoção à Matriz" => {
            let (left, price_str) = detail.rsplit_once(") puxado pela matriz por ")?;
            let (player, strength_str) = left.rsplit_once(" (F")?;
            Some(SatelliteEvent::AiPromotion {
                player: player.to_owned(),
                strength: strength_str.parse().ok()?,
                cost: parse_money_c(price_str)?,
            })
        }
        "Cessão IA" => {
            let player = detail.strip_suffix(" cedido ao satélite (R$ 0)")?;
            Some(SatelliteEvent::AiCession { player: player.to_owned() })
        }
        "Venda de Atleta" => {
            let (left, right) = detail.rsplit_once(") vendido ao ")?;
            let (player, strength_str) = left.rsplit_once(" (F")?;
            let (buyer, price_str) = right.rsplit_once(" por ")?;
            Some(SatelliteEvent::PlayerSale {
                player: player.to_owned(),
                strength: strength_str.parse().ok()?,
                buyer: buyer.to_owned(),
                price: parse_money_c(price_str)?,
            })
        }
        _ => None,
    }
}

fn parse_super_mundial_route(s: &str, club_country: i32) -> SuperMundialRoute {
    if s == "Ranking" {
        return SuperMundialRoute::Ranking;
    }
    if s == "Vaga remanejada" {
        return SuperMundialRoute::Reallocated;
    }
    if s.starts_with("País-sede (") {
        return SuperMundialRoute::Host { country: club_country };
    }
    if let Some(rest) = s.strip_prefix("Campeão ")
        && let Some((comp, year_str)) = rest.rsplit_once(' ')
        && let Ok(year) = year_str.parse()
    {
        return SuperMundialRoute::Champion {
            competition: parse_competition_label(comp),
            year,
        };
    }
    SuperMundialRoute::Ranking
}

fn parse_super_mundial_award(s: &str) -> Option<SuperMundialAward> {
    if s.is_empty() {
        return None;
    }
    let (player_part, stats_part) = if let Some(stripped) = s.strip_suffix(')')
        && let Some((p, st)) = stripped.rsplit_once(" (")
    {
        (p, Some(st))
    } else {
        (s, None)
    };
    let (name, club) = match player_part.split_once(", ") {
        Some((n, c)) => (n.to_owned(), Some(c.to_owned())),
        None => (player_part.to_owned(), None),
    };
    let (mut goals, mut assists) = (0, 0);
    if let Some(st) = stats_part {
        for part in st.split(", ") {
            if let Some(g) = part.strip_suffix(" gols") {
                goals = g.parse().unwrap_or(0);
            } else if let Some(a) = part.strip_suffix(" assistências") {
                assists = a.parse().unwrap_or(0);
            }
        }
    }
    Some(SuperMundialAward { name, club, goals, assists })
}

fn parse_youth_league_goal(s: &str) -> Option<YouthLeagueGoal> {
    let s = s.trim().strip_suffix(']')?;
    let (left, club) = s.rsplit_once(" [")?;
    let (min_str, mut rest) = left.split_once("' ")?;
    let minute: i32 = min_str.parse().ok()?;
    let mut assist = None;
    if let Some(before_paren) = rest.strip_suffix(')')
        && let Some((before, ass)) = before_paren.rsplit_once(" (Ass: ")
    {
        assist = Some(ass.to_owned());
        rest = before;
    }
    let (scorer_str, kind) = if let Some(b) = rest.strip_suffix(" (contra)") {
        (b, 2)
    } else if let Some(b) = rest.strip_suffix(" (pên.)") {
        (b, 3)
    } else if let Some(b) = rest.strip_suffix(" (falta)") {
        (b, 4)
    } else {
        (rest, 1)
    };
    let scorer = (scorer_str != "Aspirante").then(|| scorer_str.to_owned());
    Some(YouthLeagueGoal {
        minute,
        scorer,
        kind,
        assist,
        club: club.to_owned(),
    })
}

fn parse_youth_champion_scorer(s: &str) -> Option<(String, String, i32)> {
    if s.is_empty() || s == "-" {
        return None;
    }
    let s = s.strip_suffix(" gols)")?;
    let (name, rest) = s.rsplit_once(" (")?;
    let (club, goals_str) = rest.rsplit_once(", ")?;
    Some((name.to_owned(), club.to_owned(), goals_str.parse().ok()?))
}

fn parse_youth_champion_best(s: &str) -> Option<(String, String, f64)> {
    if s.is_empty() || s == "-" {
        return None;
    }
    let s = s.strip_suffix(')')?;
    let (name, rest) = s.rsplit_once(" (")?;
    let (club, avg_str) = rest.rsplit_once(", ")?;
    let avg = avg_str.replace(',', ".").parse().ok()?;
    Some((name.to_owned(), club.to_owned(), avg))
}
