//! Random generators for players, squads, coaches and clubs in the Editor.

use std::collections::BTreeSet;

use brasfoot_datapack::codes;
use brasfoot_datapack::format::{ClubFile, CoachFile, PlayerRow, StadiumFile};
use brasfoot_datapack::legacy::slug;
use brasfoot_model::countries;
use brasfoot_model::names::NameLists;
use brasfoot_model::rng::JavaRandom;
use brasfoot_simulation::player_gen::youth_potential;

use super::graphics::{crest_png, kit_png};

pub struct GeneratedClub {
    pub id: String,
    pub club: ClubFile,
    pub squad: Vec<PlayerRow>,
    pub crest: Vec<u8>,
    pub kit1: Vec<u8>,
    pub kit2: Vec<u8>,
}

const GK_TRAITS: &[&str] = &["reflexes", "positioning", "penalty-saving", "rushing-out"];
const CB_TRAITS: &[&str] = &["marking", "tackling", "heading", "positioning", "stamina"];
const FB_TRAITS: &[&str] = &["crossing", "pace", "stamina", "marking", "tackling", "passing"];
const MF_TRAITS: &[&str] = &["passing", "playmaking", "stamina", "dribbling", "tackling", "crossing"];
const FW_TRAITS: &[&str] = &["finishing", "pace", "dribbling", "heading", "positioning"];

const PALETTES: &[(&str, &str)] = &[
    ("#ffffff", "#1e3a8a"),
    ("#ffffff", "#b91c1c"),
    ("#ffffff", "#047857"),
    ("#111827", "#facc15"),
    ("#ffffff", "#111827"),
    ("#facc15", "#1d4ed8"),
    ("#ffffff", "#6d28d9"),
    ("#111827", "#38bdf8"),
    ("#ffffff", "#ea580c"),
    ("#fef08a", "#15803d"),
    ("#ffffff", "#881337"),
    ("#e2e8f0", "#0f172a"),
];

fn fallback_names(country: &str) -> (&'static [&'static str], &'static [&'static str]) {
    match country {
        "BRA" | "POR" | "ANG" | "MOZ" | "CPV" | "GNB" | "STP" | "TLS" | "MAC" => (
            &[
                "Lucas", "Gabriel", "Mateus", "Rafael", "Bruno", "Felipe", "Gustavo", "Rodrigo",
                "Thiago", "Leonardo", "Vinícius", "Caio", "Igor", "Murilo", "Henrique", "Diego",
                "Eduardo", "André", "Renato", "Daniel", "Fábio", "Marcelo", "Leandro", "Otávio",
            ],
            &[
                "Silva", "Santos", "Oliveira", "Souza", "Pereira", "Ferreira", "Costa", "Rodrigues",
                "Almeida", "Nascimento", "Lima", "Araújo", "Fernandes", "Carvalho", "Gomes", "Martins",
                "Rocha", "Ribeiro", "Alves", "Monteiro", "Mendes", "Barros", "Cardoso", "Teixeira",
            ],
        ),
        "ARG" | "URU" | "PAR" | "CHI" | "COL" | "PER" | "ECU" | "VEN" | "BOL" | "MEX" | "ESP"
        | "CRC" | "HON" | "PAN" | "SLV" | "GUA" | "NCA" | "CUB" | "DOM" | "PUR" => (
            &[
                "Mateo", "Santiago", "Nicolás", "Alejandro", "Diego", "Sebastián", "Martín", "Joaquín",
                "Tomás", "Facundo", "Gonzalo", "Emiliano", "Lautaro", "Ignacio", "Rodrigo", "Carlos",
                "Javier", "Álvaro", "Pablo", "Sergio", "Adrián", "Marcos", "Enzo", "Franco",
            ],
            &[
                "González", "Rodríguez", "Gómez", "Fernández", "López", "Díaz", "Martínez", "Pérez",
                "Sánchez", "Romero", "Sosa", "Torres", "Álvarez", "Ruiz", "Ramírez", "Flores",
                "Acosta", "Benítez", "Medina", "Herrera", "Aguirre", "Molina", "Castro", "Ortega",
            ],
        ),
        "FRA" | "BEL" | "SUI" | "MCO" | "LUX" | "SEN" | "CIV" | "CMR" | "MLI" | "BFA" | "GUI"
        | "GAB" | "CGO" | "COD" | "BEN" | "TOG" | "NIG" | "HAI" => (
            &[
                "Lucas", "Hugo", "Nathan", "Léo", "Gabriel", "Arthur", "Jules", "Maël", "Théo",
                "Antoine", "Kylian", "Maxime", "Alexandre", "Paul", "Rayan", "Moussa", "Ibrahima",
                "Ousmane", "Amadou", "Youssouf", "Romain", "Florian", "Adrien", "Quentin",
            ],
            &[
                "Martin", "Bernard", "Dubois", "Thomas", "Robert", "Richard", "Petit", "Durand",
                "Leroy", "Moreau", "Simon", "Laurent", "Lefebvre", "Michel", "Diallo", "Traoré",
                "Koné", "Camara", "Touré", "Fofana", "Bamba", "Ndiaye", "Sylla", "Keita",
            ],
        ),
        "ITA" | "SMR" | "MLT" => (
            &[
                "Lorenzo", "Alessandro", "Leonardo", "Mattia", "Andrea", "Francesco", "Gabriele",
                "Riccardo", "Tommaso", "Edoardo", "Federico", "Matteo", "Simone", "Davide", "Luca",
                "Marco", "Nicolò", "Filippo", "Giacomo", "Christian",
            ],
            &[
                "Rossi", "Russo", "Ferrari", "Esposito", "Bianchi", "Romano", "Colombo", "Ricci",
                "Marino", "Greco", "Bruno", "Gallo", "Conti", "De Luca", "Mancini", "Costa",
                "Giordano", "Rizzo", "Lombardi", "Moretti",
            ],
        ),
        "GER" | "AUT" | "LIE" => (
            &[
                "Lukas", "Leon", "Maximilian", "Felix", "Paul", "Jonas", "Tim", "Julian", "Niklas",
                "Philipp", "Moritz", "Florian", "Jan", "David", "Simon", "Fabian", "Tobias", "Nico",
            ],
            &[
                "Müller", "Schmidt", "Schneider", "Fischer", "Weber", "Meyer", "Wagner", "Becker",
                "Schulz", "Hoffmann", "Schäfer", "Koch", "Bauer", "Richter", "Klein", "Wolf",
                "Schröder", "Neumann",
            ],
        ),
        "NED" | "SUR" | "CUW" | "ARU" => (
            &[
                "Daan", "Sem", "Lucas", "Milan", "Levi", "Luuk", "Bram", "Finn", "Jesse", "Thijs",
                "Lars", "Ruben", "Sven", "Stijn", "Joris", "Wouter", "Matthijs", "Cody",
            ],
            &[
                "De Jong", "Jansen", "De Vries", "Van den Berg", "Van Dijk", "Bakker", "Janssen",
                "Visser", "Smit", "Meijer", "De Boer", "Mulder", "De Groot", "Bos", "Vos", "Peters",
            ],
        ),
        _ => (
            &[
                "James", "Oliver", "Jack", "Harry", "Charlie", "Thomas", "George", "William",
                "Daniel", "Matthew", "Ryan", "Liam", "Connor", "Callum", "Alex", "Sam", "Ben",
                "Adam", "Marcus", "Jordan", "Ethan", "Noah", "Leo", "Mason",
            ],
            &[
                "Smith", "Jones", "Taylor", "Brown", "Williams", "Wilson", "Johnson", "Davies",
                "Robinson", "Wright", "Thompson", "Evans", "Walker", "White", "Roberts", "Green",
                "Hall", "Wood", "Jackson", "Clarke", "Campbell", "Mitchell", "Carter", "Murphy",
            ],
        ),
    }
}

/// Draws a full name for a player or coach of `country_code` (`BRA`, `FRA`, etc.).
pub fn draw_person_name(country_code: &str, seed: u64, names: Option<&mut NameLists>) -> String {
    let mut rng = JavaRandom::new(seed as i64);
    if let Some(lists) = names
        && let Some(country_id) = codes::country_id(country_code)
        && let Some(info) = countries::country(country_id)
    {
        let first_list = lists.list(country_id, info.code, false).to_vec();
        let last_list = lists.list(country_id, info.code, true).to_vec();
        if !first_list.is_empty() && !last_list.is_empty() {
            let f = &first_list[rng.next_int_bounded(first_list.len() as i32) as usize];
            let l = &last_list[rng.next_int_bounded(last_list.len() as i32) as usize];
            return format!("{f} {l}");
        }
    }
    let (firsts, lasts) = fallback_names(country_code);
    let f = firsts[rng.next_int_bounded(firsts.len() as i32) as usize];
    let l = lasts[rng.next_int_bounded(lasts.len() as i32) as usize];
    format!("{f} {l}")
}

fn traits_for_position(position: &str) -> &'static [&'static str] {
    match position {
        "GK" => GK_TRAITS,
        "CB" => CB_TRAITS,
        "FB" => FB_TRAITS,
        "MF" => MF_TRAITS,
        _ => FW_TRAITS,
    }
}

/// Generates a single [`PlayerRow`] with traits, age and potential matching the club's level.
#[allow(clippy::too_many_arguments)]
pub fn generate_player(
    country_code: &str,
    position: &str,
    side: &str,
    starter: bool,
    youth: bool,
    level: i32,
    reputation: i32,
    seed: u64,
    names: Option<&mut NameLists>,
) -> PlayerRow {
    let name = draw_person_name(country_code, seed, names);
    let mut rng = JavaRandom::new((seed.wrapping_mul(6364136223846793005).wrapping_add(1)) as i64);
    let age = if youth {
        16 + rng.next_int_bounded(5)
    } else if starter {
        20 + rng.next_int_bounded(13)
    } else {
        18 + rng.next_int_bounded(16)
    };
    let draw = rng.next_int_bounded(100) + 1;
    let potential = youth_potential(level.clamp(1, 25), reputation.clamp(0, 5), draw).clamp(1, 10);
    let pool = traits_for_position(position);
    let idx1 = rng.next_int_bounded(pool.len() as i32) as usize;
    let mut idx2 = rng.next_int_bounded((pool.len() - 1).max(1) as i32) as usize;
    if idx2 >= idx1 && pool.len() > 1 {
        idx2 += 1;
    }
    let star_roll = rng.next_int_bounded(100);
    let star = !youth && starter && star_roll < (level.clamp(1, 25) + reputation.clamp(0, 5) * 3);
    let world_class = star && reputation >= 4 && level >= 18 && rng.next_int_bounded(100) < 25;

    PlayerRow {
        name,
        position: position.to_owned(),
        side: side.to_owned(),
        age,
        country: country_code.to_owned(),
        potential,
        starter,
        star,
        world_class,
        trait1: pool[idx1].to_owned(),
        trait2: pool[idx2.min(pool.len() - 1)].to_owned(),
    }
}

/// Generates a full, balanced squad (22 main players with 11 starters in 4-4-2, or 11 youth players).
pub fn generate_squad(
    country_code: &str,
    level: i32,
    reputation: i32,
    youth: bool,
    seed: u64,
    mut names: Option<&mut NameLists>,
) -> Vec<PlayerRow> {
    // (position, side, starter)
    let slots: &[(&str, &str, bool)] = if youth {
        &[
            ("GK", "R", true),
            ("FB", "R", true),
            ("FB", "L", true),
            ("CB", "R", true),
            ("CB", "L", true),
            ("MF", "R", true),
            ("MF", "L", true),
            ("MF", "R", true),
            ("MF", "L", true),
            ("FW", "R", true),
            ("FW", "L", true),
        ]
    } else {
        &[
            ("GK", "R", true),
            ("GK", "R", false),
            ("GK", "L", false),
            ("FB", "R", true),
            ("FB", "L", true),
            ("FB", "R", false),
            ("FB", "L", false),
            ("CB", "R", true),
            ("CB", "L", true),
            ("CB", "R", false),
            ("CB", "L", false),
            ("MF", "R", true),
            ("MF", "L", true),
            ("MF", "R", true),
            ("MF", "L", true),
            ("MF", "R", false),
            ("MF", "L", false),
            ("FW", "R", true),
            ("FW", "L", true),
            ("FW", "R", false),
            ("FW", "L", false),
            ("FW", "R", false),
        ]
    };

    let mut out = Vec::with_capacity(slots.len());
    let mut rng = JavaRandom::new(seed as i64);
    for (i, &(pos, side, starter)) in slots.iter().enumerate() {
        let player_seed = seed.wrapping_add((i as u64 + 1) * 1_000_003).wrapping_add(rng.next_int_bounded(10_000) as u64);
        out.push(generate_player(
            country_code,
            pos,
            side,
            starter,
            youth,
            level,
            reputation,
            player_seed,
            names.as_deref_mut(),
        ));
    }
    out
}

/// Generates a new club with a unique id, stadium, coach, 22-player squad, crest and kits.
pub fn generate_club(
    country_code: &str,
    state_code: Option<&str>,
    index: usize,
    existing_ids: &BTreeSet<String>,
    seed: u64,
    mut names: Option<&mut NameLists>,
) -> GeneratedClub {
    let prefixes = match country_code {
        "BRA" | "POR" | "ANG" | "MOZ" | "CPV" => &[
            "Atlético", "Esporte Clube", "Associação", "União", "Real", "Vila", "Estrela",
            "Sporting", "Nacional", " Académico", " Ferroviário", "Independente",
        ][..],
        "ESP" | "ARG" | "URU" | "CHI" | "COL" | "PER" | "MEX" | "ECU" | "PAR" | "BOL" | "VEN" => &[
            "Club Atlético", "Deportivo", "Real", "Unión", "Racing", "Sporting", "Nacional",
            "Defensores", "Estrella", "Juventud", "Independiente", "San Martín",
        ][..],
        "ITA" => &["AC", "US", "AS", "SS", "Sporting", "Virtus", "Real", "Pro", "Atletico", "Unione"][..],
        "GER" | "AUT" | "SUI" => &["FC", "SV", "TSV", "VfB", "SC", "Borussia", "Eintracht", "Union", "Fortuna", " Viktoria"][..],
        "FRA" | "BEL" => &["AS", "Olympique", "RC", "Stade", "FC", "US", "Sporting", "Étoile", "Union", "CS"][..],
        _ => &["FC", "United", "City", "Athletic", "Rovers", "Wanderers", "Sporting", "Dynamo", "Olympic", "Royal"][..],
    };

    let places = &[
        "Central", "Norte", "Sul", "Leste", "Oeste", "Capital", "Metropolitano", "Imperial",
        "Horizonte", "Alvorada", "Litoral", "Serra", "Vale", "Pioneiro", "Vanguarda", "Vitória",
        "Aurora", "Cruzeiro", "Sol", "Mar", " Planalto", "Fronteira", "Liberdade", "Progresso",
    ];

    let prefix = prefixes[index % prefixes.len()].trim();
    let place = places[(index / 2 + index) % places.len()].trim();
    let club_name = if let Some(uf) = state_code {
        format!("{prefix} {place}-{uf}")
    } else {
        format!("{prefix} {place}")
    };

    let country_lower = country_code.to_lowercase();
    let base_slug = slug(&club_name);
    let mut club_id = format!("{country_lower}/{base_slug}");
    let mut n = 2;
    while existing_ids.contains(&club_id) {
        club_id = format!("{country_lower}/{base_slug}-{n}");
        n += 1;
    }

    let palette = PALETTES[(index + seed as usize) % PALETTES.len()];
    let colors = [palette.0.to_owned(), palette.1.to_owned()];
    let level = (14 - (index as i32 / 3)).clamp(4, 18);
    let reputation = (level / 5).clamp(1, 4);
    let capacity = ((level * 2500) / 1000 * 1000).clamp(5000, 65000);
    let stadium_name = match country_code {
        "BRA" | "POR" | "ANG" | "MOZ" => format!("Arena {place}"),
        "ESP" | "ARG" | "URU" | "MEX" | "COL" | "CHI" => format!("Estadio {place}"),
        _ => format!("{place} Stadium"),
    };
    let coach_name = draw_person_name(country_code, seed.wrapping_add(777), names.as_deref_mut());

    let club = ClubFile {
        name: club_name.clone(),
        country: country_code.to_owned(),
        state: if country_code == "BRA" {
            Some(state_code.unwrap_or("SP").to_owned())
        } else {
            None
        },
        level,
        reputation,
        colors: colors.clone(),
        rivals: Vec::new(),
        stadium: StadiumFile { name: stadium_name, capacity },
        coach: CoachFile { name: coach_name, country: country_code.to_owned() },
    };

    let squad = generate_squad(country_code, level, reputation, false, seed.wrapping_add(1000), names);
    let crest = crest_png(&club_name, &colors[0], &colors[1], index);
    let kit1 = kit_png(&colors[0], &colors[1], 0);
    let kit2 = kit_png(&colors[0], &colors[1], 1);

    GeneratedClub { id: club_id, club, squad, crest, kit1, kit2 }
}
