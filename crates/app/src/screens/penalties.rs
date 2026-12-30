//! The penalties of the round's screen: the taker of a human club's penalty (`a.gh`), the kick
//! told line by line (`a.gb`), the shoot-out order of a human club (`a.C`) and the shoot-out
//! kick by kick (`a.bg`). The round plays them (`brasfoot_simulation::human::round`); these
//! windows ask its questions and tell what it played, the round's timer stopped meanwhile.

use brasfoot_i18n::{Translator, args};
use brasfoot_model::ids::{ClubId, MatchId, PlayerId};
use brasfoot_model::world::World;
use brasfoot_simulation::human::round::{LiveRound, PenaltyKick, RoundQuestion, Shootout};
use brasfoot_simulation::human::substitutions::match_grid;
use eframe::egui::{self, Color32, RichText, vec2};

use crate::game_files::GameFiles;
use crate::screens::controls::{self, Kind};
use crate::screens::widgets;
use crate::{glyphs, motion, theme};

/// `a.gb`'s timer: a line every two seconds (`gc`, `ge`, `gf`, `gg`).
const KICK_STEP: f64 = 2.0;
/// The line that says how it ended, the last one.
const RESULT_LINE: usize = 3;
/// `a.bg`'s timers: the taker goes to the ball after a second (`bj`), the kick ends a second
/// and a half later (`bk`).
const SHOOTOUT_WAIT: f64 = 1.0;
const SHOOTOUT_KICK: f64 = 1.5;

/// What the windows of the round's penalties are showing.
#[derive(Default)]
pub struct Penalties {
    /// The round's kicks and shoot-outs already told.
    kicks_told: usize,
    shootouts_told: usize,
    telling: Option<Telling>,
    /// The answer being made to the round's question.
    answer: Option<Answer>,
}

enum Telling {
    Kick { kick: PenaltyKick, started: f64 },
    Shootout { shootout: Shootout, started: f64 },
}

enum Answer {
    Taker { question: RoundQuestion, chosen: Option<PlayerId> },
    Order { question: RoundQuestion, order: Vec<PlayerId>, selected: usize },
}

/// What the screen does once a window is closed.
pub enum Done {
    Taker(Option<PlayerId>),
    Order(Vec<PlayerId>),
}

impl Penalties {
    /// A window is open or about to be: the round's timer waits.
    pub fn holds(&self, round: &LiveRound) -> bool {
        self.telling.is_some() || round.question().is_some() || self.kicks_told < round.kicks().len() || self.shootouts_told < round.shootouts().len()
    }

    /// How many of a match's penalties have no result told yet: one asking for its taker, and the
    /// kicks played whose last line is still to come.
    pub fn untold(&self, round: &LiveRound, m: MatchId, now: f64) -> (bool, usize) {
        let asked = matches!(round.question(), Some(RoundQuestion::PenaltyTaker { game_match, .. }) if *game_match == m);
        let telling = matches!(&self.telling, Some(Telling::Kick { kick, started }) if kick.game_match == m && now - started < KICK_STEP * RESULT_LINE as f64);
        let waiting = round.kicks().iter().skip(self.kicks_told).filter(|k| k.game_match == m).count();
        (asked, waiting + usize::from(telling))
    }

    /// Whether a shoot-out is still to be told: the day's round can't be closed before.
    pub fn shootout_to_come(&self, round: &LiveRound) -> bool {
        matches!(self.telling, Some(Telling::Shootout { .. })) || self.shootouts_told < round.shootouts().len()
    }

    /// The kicks played by "Instantâneo" are not told one by one; the shoot-outs still are.
    pub fn skip_kicks(&mut self, round: &LiveRound) {
        self.kicks_told = round.kicks().len();
        if matches!(self.telling, Some(Telling::Kick { .. })) {
            self.telling = None;
        }
    }

    /// The windows over the round's: its question when `asks` (the screen that answers it),
    /// else the next kick or shoot-out to tell. What was answered comes back.
    pub fn show(&mut self, ctx: &egui::Context, t: &Translator, files: &GameFiles, world: &World, round: &LiveRound, asks: bool) -> Option<Done> {
        let now = ctx.input(|i| i.time);
        if self.telling.is_none() {
            if let Some(kick) = round.kicks().get(self.kicks_told) {
                self.kicks_told += 1;
                self.telling = Some(Telling::Kick { kick: kick.clone(), started: now });
            } else if let Some(shootout) = round.shootouts().get(self.shootouts_told) {
                self.shootouts_told += 1;
                self.telling = Some(Telling::Shootout { shootout: shootout.clone(), started: now });
            }
        }
        if let Some(telling) = &self.telling {
            let open = match telling {
                Telling::Kick { kick, started } => kick_window(ctx, t, files, world, kick, now - started),
                Telling::Shootout { shootout, started } => shootout_window(ctx, t, files, world, shootout, now - started),
            };
            if !open {
                self.telling = None;
                ctx.request_repaint();
            }
            return None;
        }
        let question = round.question().filter(|_| asks)?;
        if self.answer.as_ref().is_none_or(|a| a.question() != question) {
            self.answer = Some(Answer::new(question));
        }
        let answer = self.answer.as_mut().expect("just made");
        let done = match answer {
            Answer::Taker { question, chosen } => taker_window(ctx, t, files, world, question, chosen).map(Done::Taker),
            Answer::Order { question, order, selected } => order_window(ctx, t, files, world, question, order, selected).map(Done::Order),
        };
        if done.is_some() {
            self.answer = None;
        }
        done
    }
}

impl Answer {
    fn new(question: &RoundQuestion) -> Answer {
        match question {
            // Not in the original: the engine's taker comes chosen, "Bater" takes him at once
            RoundQuestion::PenaltyTaker { taker, .. } => Answer::Taker { question: question.clone(), chosen: *taker },
            RoundQuestion::ShootoutOrder { listed, .. } => Answer::Order { question: question.clone(), order: listed.clone(), selected: 0 },
        }
    }

    fn question(&self) -> &RoundQuestion {
        match self {
            Answer::Taker { question, .. } | Answer::Order { question, .. } => question,
        }
    }
}

fn frame() -> egui::Frame {
    egui::Frame::new().fill(theme::PANEL)
}

/// The club's crest and name, centred.
fn club_title(ui: &mut egui::Ui, files: &GameFiles, world: &World, club: ClubId, size: f32) {
    ui.vertical_centered(|ui| {
        widgets::crest(ui, files, world, club, size);
        ui.add_space(4.0);
        ui.label(RichText::new(world.club(club).name.clone()).font(theme::bold(16.0)));
    });
}

/// The players a side can send: the ones on the pitch now, in `b.B.KZ`'s order (higher
/// position first, the weaker first). Not in the original: it lists everyone who played the
/// match (`I.hp()`), the ones substituted or sent off too.
fn on_pitch(world: &World, m: MatchId, side: usize) -> Vec<PlayerId> {
    let mut list: Vec<PlayerId> = match_grid(world, m, side).places.iter().flatten().copied().collect();
    list.sort_by(|&x, &y| {
        let (px, py) = (world.player(x), world.player(y));
        py.position.cmp(&px.position).then(px.strength.cmp(&py.strength))
    });
    list
}

const COLUMNS: [f32; 5] = [34.0, 0.0, 44.0, 70.0, 90.0];

fn header(ui: &mut egui::Ui, t: &Translator, keys: [&str; 5]) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, 22.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 4.0, theme::HEADER);
    for (i, cell) in cells(rect).into_iter().enumerate() {
        ui.painter().text(cell.center(), egui::Align2::CENTER_CENTER, t.text(keys[i], None), theme::bold(11.0), theme::MUTED);
    }
}

/// The five cells of a row: the name takes what the others leave.
fn cells(rect: egui::Rect) -> [egui::Rect; 5] {
    let fixed: f32 = COLUMNS.iter().sum();
    let name = (rect.width() - fixed).max(80.0);
    let widths = [COLUMNS[0], name, COLUMNS[2], COLUMNS[3], COLUMNS[4]];
    let mut x = rect.left();
    widths.map(|w| {
        let cell = egui::Rect::from_min_size(egui::pos2(x, rect.top()), vec2(w, rect.height()));
        x += w;
        cell
    })
}

/// A player's row (`b.ax`, `b.aa`): position, name, strength, energy and traits.
fn player_row(ui: &mut egui::Ui, t: &Translator, world: &World, p: PlayerId, selected: bool, index: usize) -> egui::Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(width, 26.0), egui::Sense::click());
    let fill = if selected {
        theme::SELECTION
    } else if response.hovered() {
        theme::HOVER
    } else if index % 2 == 1 {
        theme::ROW_ALT
    } else {
        Color32::TRANSPARENT
    };
    let painter = ui.painter();
    painter.rect_filled(rect, 4.0, fill);
    let x = world.player(p);
    let [position, name, strength, energy, traits] = cells(rect);
    widgets::paint_position_badge(painter, t, position.center(), x.position);
    let shown = widgets::fit_text(painter, &x.name, theme::regular(13.0), name.width() - 8.0);
    painter.text(name.left_center() + vec2(6.0, 0.0), egui::Align2::LEFT_CENTER, shown, theme::regular(13.0), theme::TEXT);
    painter.text(strength.center(), egui::Align2::CENTER_CENTER, x.strength.to_string(), theme::bold(13.0), theme::TEXT);
    widgets::paint_energy_bar(painter, energy, x.fitness);
    let mut codes = Vec::new();
    for id in [x.trait1, x.trait2] {
        if id > 0 {
            codes.push(widgets::trait_short(t, id));
        }
    }
    painter.text(traits.center(), egui::Align2::CENTER_CENTER, codes.join("/"), theme::regular(12.0), theme::MUTED);
    response
}

/// `a.gh`: the club's players; "Bater" sends the chosen one. Closed otherwise, the engine's
/// taker takes it.
fn taker_window(ctx: &egui::Context, t: &Translator, files: &GameFiles, world: &World, question: &RoundQuestion, chosen: &mut Option<PlayerId>) -> Option<Option<PlayerId>> {
    let RoundQuestion::PenaltyTaker { game_match, club, side, taker, .. } = question else { return None };
    let list = on_pitch(world, *game_match, side - 1);
    let mut open = true;
    let mut done = None;
    motion::dialog(ctx, "penalty-taker", &mut open, vec2(480.0, 520.0), frame(), |ui, _| {
        ui.vertical_centered(|ui| {
            ui.label(RichText::new(t.text("penalty-taker-choice-title", None)).font(theme::bold(16.0)).color(theme::STAR));
        });
        ui.add_space(8.0);
        club_title(ui, files, world, *club, 44.0);
        ui.add_space(10.0);
        header(ui, t, ["penalty-taker-choice-column-position", "penalty-taker-choice-column-name", "penalty-taker-choice-column-finishing", "penalty-taker-choice-column-condition", "penalty-taker-choice-column-traits"]);
        let height = (ui.available_height() - 52.0).max(80.0);
        egui::ScrollArea::vertical().max_height(height).auto_shrink([false, false]).show(ui, |ui| {
            for (i, &p) in list.iter().enumerate() {
                let row = player_row(ui, t, world, p, *chosen == Some(p), i);
                if row.clicked() {
                    *chosen = Some(p);
                }
                if row.double_clicked() {
                    done = Some(Some(p));
                }
            }
        });
        ui.add_space(10.0);
        ui.vertical_centered(|ui| {
            let text = format!("{}  {}", glyphs::SOCCER_BALL, t.text("penalty-taker-choice-button-kick", None));
            if controls::button(ui, &text, Kind::Primary, chosen.is_some()).clicked() {
                done = Some(*chosen);
            }
        });
        if ui.input(|i| i.key_pressed(egui::Key::Enter)) && chosen.is_some() {
            done = Some(*chosen);
        }
    });
    if !open && done.is_none() {
        done = Some(*taker);
    }
    done
}

/// `a.C`: the order of the club's kickers, "subir" and "descer" moving the selected one;
/// "Jogar" plays the shoot-out. Closed otherwise, the order as listed.
fn order_window(ctx: &egui::Context, t: &Translator, files: &GameFiles, world: &World, question: &RoundQuestion, order: &mut [PlayerId], selected: &mut usize) -> Option<Vec<PlayerId>> {
    let RoundQuestion::ShootoutOrder { club, .. } = question else { return None };
    let mut open = true;
    let mut done = None;
    motion::dialog(ctx, "penalty-order", &mut open, vec2(540.0, 600.0), frame(), |ui, _| {
        ui.vertical_centered(|ui| {
            ui.label(RichText::new(t.text("penalty-order-title", None)).font(theme::bold(16.0)).color(theme::STAR));
        });
        ui.add_space(8.0);
        club_title(ui, files, world, *club, 44.0);
        ui.add_space(10.0);
        let strength = if world.game.individual_skills { "penalty-order-column-finishing" } else { "penalty-order-column-strength" };
        header(ui, t, ["penalty-order-column-position", "penalty-order-column-name", strength, "penalty-order-column-status", "penalty-order-column-traits"]);
        let height = (ui.available_height() - 52.0).max(80.0);
        egui::ScrollArea::vertical().max_height(height).auto_shrink([false, false]).show(ui, |ui| {
            for (i, &p) in order.iter().enumerate() {
                let row = player_row(ui, t, world, p, *selected == i, i);
                if row.clicked() {
                    *selected = i;
                }
            }
        });
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            let up = format!("{}  {}", glyphs::PROMOTED, t.text("penalty-order-button-up", None));
            if controls::button(ui, &up, Kind::Secondary, *selected > 0).clicked() || ui.input(|i| i.key_pressed(egui::Key::ArrowUp)) && *selected > 0 {
                order.swap(*selected, *selected - 1);
                *selected -= 1;
            }
            let down = format!("{}  {}", glyphs::RELEGATED, t.text("penalty-order-button-down", None));
            if controls::button(ui, &down, Kind::Secondary, *selected + 1 < order.len()).clicked() || ui.input(|i| i.key_pressed(egui::Key::ArrowDown)) && *selected + 1 < order.len() {
                order.swap(*selected, *selected + 1);
                *selected += 1;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let play = format!("{}  {}", glyphs::SOCCER_BALL, t.text("penalty-order-button-play", None));
                if controls::button(ui, &play, Kind::Primary, true).clicked() {
                    done = Some(order.to_vec());
                }
            });
        });
    });
    if !open && done.is_none() {
        done = Some(order.to_vec());
    }
    done
}

/// `a.gb`: "<club> tem um penalty", the taker getting ready, the kick and how it ended, a line
/// every two seconds; then it closes. False once over.
fn kick_window(ctx: &egui::Context, t: &Translator, files: &GameFiles, world: &World, kick: &PenaltyKick, elapsed: f64) -> bool {
    let step = (elapsed / KICK_STEP) as usize;
    if step > RESULT_LINE {
        return false;
    }
    ctx.request_repaint_after(std::time::Duration::from_secs_f64((KICK_STEP * (step + 1) as f64 - elapsed).max(0.05)));
    let taker = world.player(kick.taker).name.clone();
    let lines = [
        t.text("penalty-kick-announce", Some(&args([("club", world.club(kick.club).name.clone())]))),
        t.text(&format!("penalty-kick-prepare-{}", kick.preparation + 1), Some(&args([("taker", taker.clone())]))),
        t.text(&format!("penalty-kick-strike-{}", kick.strike + 1), None),
        if kick.scored {
            t.text(&format!("penalty-kick-goal-{}", kick.outcome + 1), Some(&args([("taker", taker.clone())])))
        } else {
            let keeper = kick.keeper.map(|k| world.player(k).name.clone()).unwrap_or_default();
            t.text(&format!("penalty-kick-miss-{}", kick.outcome + 1), Some(&args([("keeper", keeper)])))
        },
    ];
    let mut open = true;
    let mut skip = false;
    motion::dialog(ctx, "penalty-kick", &mut open, vec2(460.0, 250.0), frame(), |ui, _| {
        ui.vertical_centered(|ui| {
            ui.label(RichText::new(t.text("penalty-kick-title", None)).font(theme::bold(13.0)).color(theme::MUTED));
        });
        ui.add_space(6.0);
        club_title(ui, files, world, kick.club, 40.0);
        ui.add_space(14.0);
        let color = if step == RESULT_LINE {
            if kick.scored { theme::GOOD } else { theme::BAD }
        } else {
            theme::TEXT
        };
        let size = if step == RESULT_LINE { 20.0 } else { 17.0 };
        ui.vertical_centered(|ui| {
            ui.add(egui::Label::new(RichText::new(&lines[step]).font(theme::bold(size)).color(color)).wrap());
        });
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Max), |ui| {
            if controls::compact_button(ui, &t.text("penalty-skip", None), Kind::Secondary, true).clicked() {
                skip = true;
            }
        });
    });
    open && !skip
}

/// `a.bg`: the sides, the score and each kick in turn ("<player> vai pra bola...", then "Gol!!!"
/// or "Perdeu!"), the winner and "continuar". False once closed.
fn shootout_window(ctx: &egui::Context, t: &Translator, files: &GameFiles, world: &World, shootout: &Shootout, elapsed: f64) -> bool {
    let g = world.game_match(shootout.game_match);
    let (Some(h), Some(a)) = (g.home, g.away) else { return false };
    let per_kick = SHOOTOUT_WAIT + SHOOTOUT_KICK;
    let total = shootout.kicks.len();
    // the kicks taken by now, and whether the next one is on its way to the ball
    let skip_id = egui::Id::unique(("penalty-shootout-skip", shootout.game_match));
    let skipped = ctx.data(|d| d.get_temp::<bool>(skip_id)).unwrap_or(false);
    let (taken, walking) = if skipped {
        (total, false)
    } else {
        let k = (elapsed / per_kick) as usize;
        let into = elapsed - k as f64 * per_kick;
        if k >= total { (total, false) } else { (k, into >= SHOOTOUT_WAIT) }
    };
    let over = taken == total;
    if !over {
        let next = if walking { SHOOTOUT_WAIT + SHOOTOUT_KICK } else { SHOOTOUT_WAIT };
        let at = taken as f64 * per_kick + next;
        ctx.request_repaint_after(std::time::Duration::from_secs_f64((at - elapsed).max(0.05)));
    }
    let mut score = [0, 0];
    for kick in &shootout.kicks[..taken] {
        if kick.scored {
            score[kick.side] += 1;
        }
    }
    let name = |p: Option<PlayerId>| p.map(|p| world.player(p).name.clone()).unwrap_or_default();
    let message = if over {
        let winner = if shootout.winner == 0 { h } else { a };
        (t.text("penalty-shootout-message-winner", Some(&args([("team", world.club(winner).name.clone())]))), theme::STAR)
    } else if walking {
        (t.text("penalty-shootout-message-taker", Some(&args([("player", name(shootout.kicks[taken].player))]))), theme::TEXT)
    } else if let Some(last) = taken.checked_sub(1).map(|i| &shootout.kicks[i]) {
        if last.scored { (t.text("penalty-shootout-message-scored", None), theme::GOOD) } else { (t.text("penalty-shootout-message-missed", None), theme::BAD) }
    } else {
        (String::new(), theme::TEXT)
    };
    let mut open = true;
    let mut closed = false;
    motion::dialog(ctx, "penalty-shootout", &mut open, vec2(520.0, 640.0), frame(), |ui, _| {
        let width = ui.available_width();
        ui.columns(3, |cols| {
            for (col, club) in [(0, h), (2, a)] {
                cols[col].vertical_centered(|ui| {
                    widgets::crest(ui, files, world, club, 56.0);
                    ui.add_space(4.0);
                    ui.add(egui::Label::new(RichText::new(world.club(club).name.clone()).font(theme::bold(14.0))).truncate());
                });
            }
            cols[1].vertical_centered(|ui| {
                ui.add_space(14.0);
                ui.label(RichText::new(format!("{}  x  {}", score[0], score[1])).font(theme::bold(34.0)));
            });
        });
        ui.add_space(10.0);
        let (rect, _) = ui.allocate_exact_size(vec2(width, 30.0), egui::Sense::hover());
        if !message.0.is_empty() {
            ui.painter().rect_filled(rect, 6.0, theme::HEADER);
            ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, &message.0, theme::bold(16.0), message.1);
        }
        ui.add_space(10.0);
        let height = (ui.available_height() - 52.0).max(80.0);
        egui::ScrollArea::vertical().max_height(height).auto_shrink([false, false]).stick_to_bottom(true).show(ui, |ui| {
            // b.aq: the home kick on the left, the away one on the right, a ball for the goal
            let shown = if walking { taken + 1 } else { taken };
            for (i, kick) in shootout.kicks[..shown].iter().enumerate() {
                let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), egui::Sense::hover());
                if i % 2 == 1 {
                    ui.painter().rect_filled(rect, 4.0, theme::ROW_ALT);
                }
                let half = rect.width() / 2.0;
                let side_rect = if kick.side == 0 { egui::Rect::from_min_size(rect.min, vec2(half, rect.height())) } else { egui::Rect::from_min_size(rect.min + vec2(half, 0.0), vec2(half, rect.height())) };
                let result = (i < taken).then_some(kick.scored);
                let (icon, icon_color) = match result {
                    Some(true) => (glyphs::SOCCER_BALL, theme::GOOD),
                    Some(false) => (glyphs::SOCCER_BALL, theme::BAD),
                    None => ("", theme::MUTED),
                };
                let painter = ui.painter();
                if kick.side == 0 {
                    painter.text(side_rect.left_center() + vec2(10.0, 0.0), egui::Align2::LEFT_CENTER, icon, theme::icon_font(15.0), icon_color);
                    painter.text(side_rect.left_center() + vec2(34.0, 0.0), egui::Align2::LEFT_CENTER, name(kick.player), theme::regular(13.0), theme::TEXT);
                } else {
                    painter.text(side_rect.right_center() - vec2(10.0, 0.0), egui::Align2::RIGHT_CENTER, icon, theme::icon_font(15.0), icon_color);
                    painter.text(side_rect.right_center() - vec2(34.0, 0.0), egui::Align2::RIGHT_CENTER, name(kick.player), theme::regular(13.0), theme::TEXT);
                }
            }
        });
        ui.add_space(10.0);
        ui.vertical_centered(|ui| {
            if over {
                if controls::button(ui, &t.text("penalty-shootout-button-continue", None), Kind::Primary, true).clicked() {
                    closed = true;
                }
            } else if controls::compact_button(ui, &t.text("penalty-skip", None), Kind::Secondary, true).clicked() {
                ctx.data_mut(|d| d.insert_temp(skip_id, true));
            }
        });
    });
    if !open && !over {
        // Esc or the backdrop: to the end first
        ctx.data_mut(|d| d.insert_temp(skip_id, true));
        return true;
    }
    if closed || !open {
        ctx.data_mut(|d| d.remove::<bool>(skip_id));
        return false;
    }
    true
}
