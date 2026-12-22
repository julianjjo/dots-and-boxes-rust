//! A match between two players: modes, clocks, bot turns and results.

use crate::{
    ai::{self, Skill},
    game::{Game, Line, Rng},
};
use bevy::prelude::Resource;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Classic,
    Treasure,
    Blitz,
    Puzzles,
}

pub const MODES: [Mode; 4] = [Mode::Classic, Mode::Treasure, Mode::Blitz, Mode::Puzzles];
/// `None` is another person on the same computer.
pub const RIVALS: [Option<Skill>; 4] = [
    Some(Skill::Easy),
    Some(Skill::Normal),
    Some(Skill::Hard),
    None,
];
pub const SIZES: [usize; 5] = [3, 4, 5, 6, 7];

/// Seconds the bot waits before a line, and before the next one in a run.
const BOT_PAUSE: f32 = 0.55;
const BOT_RUN: f32 = 0.3;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Action {
    Mode(Mode),
    Rival(Option<Skill>),
    Size(usize),
    Level(usize),
    Start,
    Draw(Line),
    Undo,
    Hint,
    Restart,
    Sound,
    Menu,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sound {
    Click,
    Line,
    /// How many boxes in a row.
    Boxes(usize),
    Tick,
    Win,
    Lose,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Outcome {
    /// `None` is a draw.
    pub winner: Option<u8>,
    pub on_time: bool,
}

#[derive(Resource)]
pub struct Table {
    pub playing: bool,
    pub mode: Mode,
    pub rival: Option<Skill>,
    pub size: usize,
    pub level: usize,
    pub game: Game,
    /// Seconds left for each player, in blitz.
    pub clocks: [f32; 2],
    pub wins: [u32; 2],
    pub outcome: Option<Outcome>,
    /// Boxes closed in a row by the player in turn.
    pub streak: usize,
    pub hint: Option<Line>,
    pub muted: bool,
    /// Sounds waiting to be played.
    pub sounds: Vec<Sound>,
    starter: u8,
    bot_wait: f32,
    rng: Rng,
}

impl Default for Table {
    fn default() -> Self {
        Table {
            playing: false,
            mode: Mode::Classic,
            rival: Some(Skill::Normal),
            size: 5,
            level: 1,
            game: Game::new(5, 0),
            clocks: [0.0; 2],
            wins: [0; 2],
            outcome: None,
            streak: 0,
            hint: None,
            muted: false,
            sounds: vec![],
            starter: 0,
            bot_wait: 0.0,
            rng: Rng::default(),
        }
    }
}

impl Table {
    /// `seed` only has to be hard to predict, like the time of the click.
    pub fn act(&mut self, action: Action, seed: u64) {
        self.rng.0 ^= seed;
        if !matches!(action, Action::Draw(_)) {
            self.sounds.push(Sound::Click);
        }
        match action {
            Action::Mode(mode) => self.mode = mode,
            Action::Rival(rival) => self.rival = rival,
            Action::Size(size) => self.size = size,
            Action::Level(level) => {
                self.level = level.max(1);
                if self.playing {
                    self.deal();
                }
            }
            Action::Start => {
                self.playing = true;
                self.wins = [0; 2];
                self.starter = 0;
                self.deal();
            }
            Action::Draw(line) => {
                if self.waiting_for_person() {
                    self.draw(line);
                }
            }
            Action::Undo => self.undo(),
            Action::Hint => {
                if self.waiting_for_person() {
                    self.hint = Some(ai::choose(&self.game, Skill::Hard, &mut self.rng));
                }
            }
            Action::Restart => {
                if self.outcome.is_some() {
                    self.starter = 1 - self.starter;
                }
                self.deal();
            }
            Action::Sound => self.muted = !self.muted,
            Action::Menu => self.playing = false,
        }
    }

    pub fn tick(&mut self, seconds: f32) {
        if !self.playing || self.outcome.is_some() {
            return;
        }
        let turn = self.game.turn as usize;
        // The clock starts with the first line, not while reading the board.
        if self.mode == Mode::Blitz && !self.game.history.is_empty() {
            let before = self.clocks[turn].ceil();
            self.clocks[turn] = (self.clocks[turn] - seconds).max(0.0);
            if self.clocks[turn] == 0.0 {
                return self.finish(Outcome {
                    winner: Some(1 - self.game.turn),
                    on_time: true,
                });
            }
            if self.clocks[turn].ceil() < before && before <= 10.0 && self.waiting_for_person() {
                self.sounds.push(Sound::Tick);
            }
        }
        if let Some(skill) = self.bot_to_move() {
            self.bot_wait -= seconds;
            if self.bot_wait <= 0.0 {
                let line = ai::choose(&self.game, skill, &mut self.rng);
                self.draw(line);
            }
        }
    }

    /// The bot across the table, if it isn't a person. Puzzles need a perfect one.
    pub fn bot(&self) -> Option<Skill> {
        match self.mode {
            Mode::Puzzles => Some(Skill::Hard),
            _ => self.rival,
        }
    }

    fn bot_to_move(&self) -> Option<Skill> {
        self.bot().filter(|_| self.game.turn == 1)
    }

    pub fn waiting_for_person(&self) -> bool {
        self.playing && self.outcome.is_none() && self.bot_to_move().is_none()
    }

    /// Clocks don't rewind, and finished games are finished unless it's a puzzle.
    pub fn can_undo(&self) -> bool {
        let person = |&(_, player): &(Line, u8)| self.bot().is_none() || player == 0;
        self.mode != Mode::Blitz
            && (self.outcome.is_none() || self.mode == Mode::Puzzles)
            && self.game.history.iter().any(person)
    }

    fn deal(&mut self) {
        self.game = match self.mode {
            Mode::Puzzles => ai::puzzle(self.level),
            _ => Game::new(self.size, self.starter),
        };
        if self.mode == Mode::Treasure {
            self.game.hide_treasure(&mut self.rng);
        }
        self.clocks = [10.0 + 2.0 * (self.size * self.size) as f32; 2];
        self.outcome = None;
        self.streak = 0;
        self.hint = None;
        self.bot_wait = BOT_PAUSE;
    }

    fn draw(&mut self, line: Line) {
        let Some(closed) = self.game.play(line) else {
            return;
        };
        self.hint = None;
        if closed > 0 {
            self.streak += closed;
            self.bot_wait = BOT_RUN;
            self.sounds.push(Sound::Boxes(self.streak));
        } else {
            self.streak = 0;
            self.bot_wait = BOT_PAUSE;
            self.sounds.push(Sound::Line);
        }
        if self.game.over() {
            let ahead = self.game.score(0) - self.game.score(1);
            self.finish(Outcome {
                winner: (ahead != 0).then_some((ahead < 0) as u8),
                on_time: false,
            });
        }
    }

    /// Takes back moves up to and including the last one made by a person.
    fn undo(&mut self) {
        if !self.can_undo() {
            return;
        }
        while let Some(player) = self.game.undo() {
            if self.bot().is_none() || player == 0 {
                break;
            }
        }
        self.outcome = None;
        self.streak = 0;
        self.hint = None;
    }

    fn finish(&mut self, outcome: Outcome) {
        self.outcome = Some(outcome);
        if let Some(winner) = outcome.winner {
            self.wins[winner as usize] += 1;
        }
        let lost = self.bot().is_some() && outcome.winner != Some(0);
        self.sounds
            .push(if lost { Sound::Lose } else { Sound::Win });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(mode: Mode, rival: Option<Skill>) -> Table {
        let mut table = Table {
            mode,
            rival,
            size: 3,
            ..Default::default()
        };
        table.act(Action::Start, 1);
        table
    }

    /// Plays both sides until the end, with a person who follows the hints.
    fn play_out(table: &mut Table) {
        while table.outcome.is_none() {
            if table.waiting_for_person() {
                table.act(Action::Hint, 0);
                table.act(Action::Draw(table.hint.unwrap()), 0);
            }
            table.tick(0.1);
        }
    }

    #[test]
    fn every_mode_reaches_a_result() {
        for mode in MODES {
            for rival in RIVALS {
                let mut table = table(mode, rival);
                play_out(&mut table);
                let on_time = table.outcome.unwrap().on_time;
                assert!(table.game.over() || on_time, "{mode:?} {rival:?}");
            }
        }
    }

    #[test]
    fn following_the_hints_solves_a_puzzle() {
        let mut table = table(Mode::Puzzles, None);
        play_out(&mut table);
        assert_eq!(table.outcome.unwrap().winner, Some(0));
        table.act(Action::Level(2), 0);
        assert_eq!((table.level, table.outcome), (2, None));
    }

    #[test]
    fn a_person_cannot_play_for_the_bot() {
        let mut table = table(Mode::Classic, Some(Skill::Easy));
        table.act(Action::Draw(0), 0);
        table.act(Action::Draw(1), 0);
        assert_eq!(table.game.history.len(), 1);
    }

    #[test]
    fn undo_takes_back_the_bots_reply_too() {
        let mut table = table(Mode::Classic, Some(Skill::Easy));
        assert!(!table.can_undo());
        table.act(Action::Draw(0), 0);
        table.tick(1.0);
        assert_eq!(table.game.history.len(), 2);
        table.act(Action::Undo, 0);
        assert!(table.game.history.is_empty() && table.waiting_for_person());
    }

    #[test]
    fn running_out_of_time_loses() {
        let mut table = table(Mode::Blitz, None);
        table.tick(500.0);
        assert_eq!(table.outcome, None, "the clock waits for the first line");
        table.act(Action::Draw(0), 0);
        table.tick(500.0);
        let expected = Outcome {
            winner: Some(0),
            on_time: true,
        };
        assert_eq!(table.outcome, Some(expected));
        assert_eq!(table.wins, [1, 0]);
    }

    #[test]
    fn the_other_player_starts_the_rematch() {
        let mut table = table(Mode::Classic, None);
        play_out(&mut table);
        table.act(Action::Restart, 0);
        assert_eq!(table.game.turn, 1);
        table.act(Action::Restart, 0);
        assert_eq!(table.game.turn, 1, "restarting midway changes nothing");
    }
}
