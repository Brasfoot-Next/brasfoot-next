//! Port of `bfmod.Config`: the mod's switches, read from `bfmod.config` in the game folder
//! (`KEY=VALUE` lines, `#` comments).

use std::collections::BTreeMap;

/// `Config.Opcao`: every switch is on unless the file says `0`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Switch {
    News,
    AwardEffects,
    Offers,
    UserWindow,
    AiLoans,
    LoanRequests,
    Youth,
    Sponsorship,
    Investor,
    Fans,
    ModernLook,
    Tactics,
    AutoTactics,
    Staff,
    YouthLeague,
    Assets,
    Stadiums,
    Credit,
    Satellites,
    /// Not in the original mod: the AI plays, spends and earns like a human club.
    SmartAi,
    /// Not in the original mod: in a Super Mundial year no other match is played while it lasts.
    SuperMundialBreak,
    /// Not in the original mod: the Champions League of 2024 on, one table of 36 and a play-off.
    RealChampions,
    /// Not in the original mod: the realistic academy (under-20 limit, yearly trials, academy
    /// staff, the human's plan and the AI's youth market).
    RealisticYouth,
}

impl Switch {
    /// The key in `bfmod.config` (`Opcao.name()`).
    pub fn key(self) -> &'static str {
        match self {
            Switch::News => "JORNAL",
            Switch::AwardEffects => "EFEITOS_PREMIOS",
            Switch::Offers => "PROPOSTAS",
            Switch::UserWindow => "JANELA_USUARIO",
            Switch::AiLoans => "EMPRESTIMOS_IA",
            Switch::LoanRequests => "PEDIDOS_EMPRESTIMO",
            Switch::Youth => "BASE",
            Switch::Sponsorship => "PATROCINIO",
            Switch::Investor => "INVESTIDOR",
            Switch::Fans => "TORCIDA",
            Switch::ModernLook => "VISUAL_MODERNO",
            Switch::Tactics => "TATICAS",
            Switch::AutoTactics => "TATICA_AUTO",
            Switch::Staff => "COMISSAO",
            Switch::YouthLeague => "CAMPEONATO_BASE",
            Switch::Assets => "PATRIMONIO",
            Switch::Stadiums => "ESTADIOS",
            Switch::Credit => "CREDITO",
            Switch::Satellites => "SATELITES",
            Switch::SmartAi => "IA_INTELIGENTE",
            Switch::SuperMundialBreak => "PAUSA_SUPER_MUNDIAL",
            Switch::RealChampions => "CHAMPIONS_REAL",
            Switch::RealisticYouth => "BASE_REALISTA",
        }
    }
}

/// `Config.Mercado`: how busy the mod's transfer windows are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MarketIntensity {
    Off,
    Contained,
    #[default]
    Realistic,
    Busy,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ModConfig {
    values: BTreeMap<String, String>,
}

impl ModConfig {
    /// `Config.carregar()` on the text of `bfmod.config`.
    pub fn parse(text: &str) -> Self {
        let mut values = BTreeMap::new();
        for line in text.lines() {
            if let Some(i) = line.find('=')
                && i > 0
                && !line.starts_with('#')
            {
                values.insert(line[..i].trim().to_owned(), line[i + 1..].trim().to_owned());
            }
        }
        ModConfig { values }
    }

    /// `Config.ligado(Opcao)`
    pub fn on(&self, switch: Switch) -> bool {
        match self.values.get(switch.key()) {
            Some(v) => v == "1",
            // the switches of the original mod default to on; the new ones to the original game
            None => !matches!(switch, Switch::SmartAi | Switch::SuperMundialBreak | Switch::RealChampions | Switch::RealisticYouth),
        }
    }

    /// Turns a switch on unless the file sets it.
    pub fn default_on(&mut self, switch: Switch) {
        self.values.entry(switch.key().to_owned()).or_insert_with(|| "1".to_owned());
    }

    /// Sets a switch, as the file's `KEY=1` or `KEY=0` would.
    pub fn set(&mut self, switch: Switch, on: bool) {
        self.values.insert(switch.key().to_owned(), if on { "1" } else { "0" }.to_owned());
    }

    /// The text of a `bfmod.config` with these values, which [`Self::parse`] reads back.
    pub fn to_text(&self) -> String {
        self.values.iter().map(|(k, v)| format!("{k}={v}\n")).collect()
    }

    /// `Config.mercado()`
    pub fn market(&self) -> MarketIntensity {
        match self.values.get("MERCADO").map(String::as_str) {
            Some("DESLIGADO") => MarketIntensity::Off,
            Some("CONTIDO") => MarketIntensity::Contained,
            Some("AGITADO") => MarketIntensity::Busy,
            _ => MarketIntensity::Realistic,
        }
    }
}
