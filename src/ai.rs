//! Bots, hints and puzzles.
//!
//! Dots and Boxes is won in the endgame: once every move gives something away,
//! boxes come in chains, and whoever is forced to open the first long one
//! usually loses. `Net::solve` plays that phase perfectly.

use crate::game::{Game, Line, Rng, NOBODY};
use bevy::utils::{HashMap, HashSet};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Skill {
    Easy,
    Normal,
    Hard,
}

/// Positions the exact solver may visit before giving up on a move.
const BUDGET: usize = 30_000;
/// Random games the hard bot plays per candidate while the solver can't reach.
const ROLLOUTS: usize = 24;

/// The board as bit sets, which is what makes searching it fast.
struct Net {
    sides: Vec<u128>,
    cells: Vec<Vec<usize>>,
    value: Vec<i32>,
    memo: HashMap<u128, i32>,
}

pub fn choose(game: &Game, skill: Skill, rng: &mut Rng) -> Line {
    let mut net = Net::new(game);
    let drawn = game.mask();
    match skill {
        Skill::Easy => {
            let taking: Vec<_> = net
                .free(drawn)
                .filter(|&l| net.gain(drawn, l) > 0)
                .collect();
            if !taking.is_empty() && rng.below(10) < 7 {
                pick(&taking, rng)
            } else {
                pick(&net.free(drawn).collect::<Vec<_>>(), rng)
            }
        }
        Skill::Normal => net.natural_move(drawn, false, rng),
        Skill::Hard => net.best_move(drawn, rng),
    }
}

/// A half-played board that the first player can win, but not by just grabbing
/// every box on offer. The same level is always the same puzzle.
pub fn puzzle(level: usize) -> Game {
    let mut rng = Rng(level as u64);
    let n = match level {
        0..=4 => 3,
        5..=19 => 4,
        _ => 5,
    };
    loop {
        let mut game = Game::new(n, 0);
        let mut net = Net::new(&game);
        // Even levels start with a chain on offer, odd ones just before the
        // last quiet moves run out.
        let quiet = if level.is_multiple_of(2) {
            0
        } else {
            3 + rng.below(3)
        };
        let mut drawn = 0;
        loop {
            let safe: Vec<_> = net.free(drawn).filter(|&l| net.safe(drawn, l)).collect();
            if safe.len() <= quiet {
                break;
            }
            drawn |= 1 << pick(&safe, &mut rng);
        }
        if quiet == 0 {
            drawn |= 1 << net.natural_move(drawn, false, &mut rng);
        }
        if net.solve(drawn, &mut { BUDGET }).is_none_or(|v| v <= 0) {
            continue;
        }
        if net.greed_wins(drawn, false, 0, &mut { BUDGET }, &mut HashSet::default()) != Some(false)
        {
            continue;
        }
        for line in 0..game.lines.len() {
            if drawn >> line & 1 == 1 {
                game.lines[line] = Some(NOBODY);
            }
        }
        return game;
    }
}

fn pick(lines: &[Line], rng: &mut Rng) -> Line {
    lines[rng.below(lines.len())]
}

fn bits(mut set: u128) -> impl Iterator<Item = usize> {
    std::iter::from_fn(move || {
        let i = (set != 0).then(|| set.trailing_zeros() as usize)?;
        set &= set - 1;
        Some(i)
    })
}

impl Net {
    fn new(game: &Game) -> Self {
        let lines = 0..game.lines.len();
        let sides = |cell| game.sides(cell).iter().map(|&s| 1 << s).sum();
        Net {
            sides: (0..game.value.len()).map(sides).collect(),
            cells: lines.map(|line| game.cells(line).collect()).collect(),
            value: game.value.clone(),
            memo: HashMap::default(),
        }
    }

    fn free(&self, drawn: u128) -> impl Iterator<Item = Line> {
        bits(!drawn & ((1 << self.cells.len()) - 1))
    }

    fn missing(&self, drawn: u128, cell: usize) -> u128 {
        self.sides[cell] & !drawn
    }

    fn count(&self, drawn: u128, cell: usize) -> u32 {
        self.missing(drawn, cell).count_ones()
    }

    /// Points for drawing this line now.
    fn gain(&self, drawn: u128, line: Line) -> i32 {
        let closed = |&&cell: &&usize| self.count(drawn, cell) == 1;
        let cells = self.cells[line].iter();
        cells.filter(closed).map(|&cell| self.value[cell]).sum()
    }

    /// Whether the line can be drawn without offering a box.
    fn safe(&self, drawn: u128, line: Line) -> bool {
        let cells = &self.cells[line];
        cells.iter().all(|&cell| self.count(drawn, cell) > 2)
    }

    fn across(&self, line: Line, cell: usize) -> Option<usize> {
        self.cells[line].iter().copied().find(|&c| c != cell)
    }

    /// Every move worth considering; the others are never better than these.
    fn moves(&self, drawn: u128) -> Vec<Line> {
        let mut moves = vec![];
        for cell in 0..self.sides.len() {
            let missing = self.missing(drawn, cell);
            if missing.count_ones() != 1 {
                continue;
            }
            let line = missing.trailing_zeros() as Line;
            match self.across(line, cell) {
                // Taking this box may be the wrong idea only when it leads into
                // another one: then both can be left as a gift to pass the turn.
                Some(next) if self.count(drawn, next) == 2 => {
                    let gift = self.missing(drawn, next) & !missing;
                    moves.extend([line, gift.trailing_zeros() as Line]);
                }
                _ => return vec![line],
            }
        }
        if !moves.is_empty() {
            return moves;
        }
        let mut in_chain = 0;
        for chain in self.chains(drawn) {
            in_chain |= chain.lines.iter().fold(0, |set, &l| set | 1 << l);
            moves.extend(self.openings(&chain));
        }
        moves.extend(self.free(drawn | in_chain));
        moves
    }

    /// Distinct ways to open a chain.
    fn openings(&self, chain: &Chain) -> Vec<Line> {
        let worth = |cells: &[usize]| cells.iter().map(|&c| self.value[c]).sum::<i32>();
        let (lines, cells) = (&chain.lines, &chain.cells);
        let (first, last) = (lines[0], lines[lines.len() - 1]);
        let len = cells.len();
        if chain.looped {
            let flat = cells.iter().all(|&c| self.value[c] == self.value[cells[0]]);
            return if flat { vec![first] } else { lines.clone() };
        }
        match len {
            1 => vec![first],
            // Splitting a pair leaves nothing to give back.
            2 => vec![lines[1]],
            // The last two boxes can be given back, so it matters which they are.
            _ if worth(&cells[..2]) != worth(&cells[len - 2..]) => vec![first, last],
            _ => vec![first],
        }
    }

    /// Runs of boxes with two sides left, where taking one offers the next.
    fn chains(&self, drawn: u128) -> Vec<Chain> {
        let mut seen = vec![false; self.sides.len()];
        let mut chains = vec![];
        for start in 0..self.sides.len() {
            if seen[start] || self.count(drawn, start) != 2 {
                continue;
            }
            seen[start] = true;
            let mut ends = bits(self.missing(drawn, start));
            let (head, tail) = (ends.next().unwrap(), ends.next().unwrap());
            let mut chain = Chain {
                lines: vec![head, tail],
                cells: vec![start],
                looped: false,
            };
            for _ in 0..2 {
                // Grow from the tail, then turn around and grow the other way.
                loop {
                    let line = chain.lines[chain.lines.len() - 1];
                    let cell = chain.cells[chain.cells.len() - 1];
                    match self.across(line, cell) {
                        Some(next) if !seen[next] && self.count(drawn, next) == 2 => {
                            seen[next] = true;
                            let out = self.missing(drawn, next) & !(1 << line);
                            chain.cells.push(next);
                            chain.lines.push(out.trailing_zeros() as Line);
                        }
                        _ => break,
                    }
                }
                chain.lines.reverse();
                chain.cells.reverse();
            }
            chain.looped = chain.lines[0] == chain.lines[chain.lines.len() - 1];
            chains.push(chain);
        }
        chains
    }

    /// Points the player in turn ends up ahead by from here on, if both play
    /// perfectly. `None` when it takes more than `budget` positions to tell.
    fn solve(&mut self, drawn: u128, budget: &mut usize) -> Option<i32> {
        if let Some(&known) = self.memo.get(&drawn) {
            return Some(known);
        }
        *budget = budget.checked_sub(1)?;
        let mut best = None;
        for line in self.moves(drawn) {
            best = best.max(Some(self.solve_move(drawn, line, budget)?));
        }
        let best = best.unwrap_or(0);
        self.memo.insert(drawn, best);
        Some(best)
    }

    fn solve_move(&mut self, drawn: u128, line: Line, budget: &mut usize) -> Option<i32> {
        let gain = self.gain(drawn, line);
        let rest = self.solve(drawn | 1 << line, budget)?;
        Some(if gain > 0 { gain + rest } else { -rest })
    }

    fn best_move(&mut self, drawn: u128, rng: &mut Rng) -> Line {
        let moves = self.moves(drawn);
        let quiet = self.free(drawn).filter(|&l| self.safe(drawn, l)).count();
        if moves.len() == 1 {
            return moves[0];
        }
        // Early on every quiet line is as good as the next.
        if quiet * 2 > self.cells.len() {
            return self.natural_move(drawn, true, rng);
        }
        let mut budget = BUDGET;
        let exact: Option<Vec<i32>> = if quiet > 16 {
            None
        } else {
            let solved = moves.iter();
            solved
                .map(|&line| self.solve_move(drawn, line, &mut budget))
                .collect()
        };
        let worth = exact.unwrap_or_else(|| {
            let average = |&line: &Line| {
                (0..ROLLOUTS)
                    .map(|_| self.rollout(drawn, line, rng))
                    .sum::<i32>()
            };
            moves.iter().map(average).collect()
        });
        let top = worth.iter().max().unwrap();
        let ties = moves.iter().zip(&worth).filter(|(_, w)| *w == top);
        pick(&ties.map(|(&line, _)| line).collect::<Vec<_>>(), rng)
    }

    /// What a decent player would do without calculating: take boxes, avoid
    /// offering any, and when there is no way around it offer the cheapest.
    /// A `crafty` one also gives two boxes back to keep the upper hand.
    fn natural_move(&self, drawn: u128, crafty: bool, rng: &mut Rng) -> Line {
        let taking = self.free(drawn).find(|&l| self.gain(drawn, l) > 0);
        if taking.is_none() {
            let safe: Vec<_> = self.free(drawn).filter(|&l| self.safe(drawn, l)).collect();
            if !safe.is_empty() {
                return pick(&safe, rng);
            }
            let chains = self.chains(drawn);
            return match chains.iter().min_by_key(|c| self.worth(c)) {
                Some(chain) => pick(&self.openings(chain), rng),
                None => self.free(drawn).next().expect("the game is not over"),
            };
        }
        let moves = self.moves(drawn);
        if crafty && moves.len() == 2 {
            let (take, gift) = (moves[0], moves[1]);
            let ends_here = self.cells[gift].iter().all(|&c| {
                let left = self.count(drawn, c);
                left > 2 || self.sides[c] & 1 << take != 0
            });
            let price: i32 = self.cells[take].iter().map(|&c| self.value[c]).sum();
            let next = self.chains(drawn | 1 << take | 1 << gift);
            let cheapest = next.iter().map(|c| self.worth(c)).min().unwrap_or(0);
            let quiet = self.free(drawn).any(|l| self.safe(drawn, l));
            if ends_here && !quiet && cheapest > price {
                return gift;
            }
        }
        moves[0]
    }

    fn worth(&self, chain: &Chain) -> i32 {
        chain.cells.iter().map(|&c| self.value[c]).sum()
    }

    /// Plays the game out after `line` and returns how far ahead its author ends.
    fn rollout(&self, mut drawn: u128, line: Line, rng: &mut Rng) -> i32 {
        let (mut ahead, mut side, mut line) = (0, 1, line);
        loop {
            let gain = self.gain(drawn, line);
            drawn |= 1 << line;
            ahead += side * gain;
            if gain == 0 {
                side = -side;
            }
            if self.free(drawn).next().is_none() {
                return ahead;
            }
            line = self.natural_move(drawn, true, rng);
        }
    }

    /// Whether someone who is `ahead` by some points and takes every box on offer
    /// can win against a perfect `rival`, who may be the one in turn, however
    /// well they choose the other lines. `None` when it takes too long to tell.
    fn greed_wins(
        &mut self,
        drawn: u128,
        rival: bool,
        ahead: i32,
        budget: &mut usize,
        lost: &mut HashSet<(u128, bool, i32)>,
    ) -> Option<bool> {
        let side = if rival { -1 } else { 1 };
        let best = self.solve(drawn, budget)?;
        // Usually not even perfect play would do any more.
        if ahead + side * best <= 0 || lost.contains(&(drawn, rival, ahead)) {
            return Some(false);
        }
        let mut lines: Vec<Line> = self.free(drawn).collect();
        if lines.is_empty() {
            return Some(true);
        }
        if rival {
            // It plays any of its best moves, so all of them have to hold.
            lines = self.moves(drawn);
            let worth: Option<Vec<i32>> = lines
                .iter()
                .map(|&line| self.solve_move(drawn, line, budget))
                .collect();
            let mut worth = worth?.into_iter();
            lines.retain(|_| worth.next() == Some(best));
        } else if let Some(&line) = lines.iter().find(|&&l| self.gain(drawn, l) > 0) {
            lines = vec![line];
        }
        for line in lines {
            let gain = self.gain(drawn, line);
            let turn = if gain > 0 { rival } else { !rival };
            let ahead = ahead + side * gain;
            if self.greed_wins(drawn | 1 << line, turn, ahead, budget, lost)? {
                return Some(true);
            }
        }
        lost.insert((drawn, rival, ahead));
        Some(false)
    }
}

struct Chain {
    /// Lines crossed from one end to the other: one more than boxes. In a loop
    /// the first and the last are the same.
    lines: Vec<Line>,
    cells: Vec<usize>,
    looped: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Plain minimax over every legal move, to check the solver's shortcuts.
    fn brute(net: &Net, drawn: u128, memo: &mut HashMap<u128, i32>) -> i32 {
        if let Some(&known) = memo.get(&drawn) {
            return known;
        }
        let worth = |line: Line| {
            let rest = brute(net, drawn | 1 << line, memo);
            let gain = net.gain(drawn, line);
            if gain > 0 {
                gain + rest
            } else {
                -rest
            }
        };
        let best = net.free(drawn).map(worth).max().unwrap_or(0);
        memo.insert(drawn, best);
        best
    }

    #[test]
    fn solver_agrees_with_brute_force() {
        for seed in 0..120 {
            let mut rng = Rng(seed);
            let mut game = Game::new(3 + seed as usize % 2, 0);
            if seed % 3 > 0 {
                game.hide_treasure(&mut rng);
            }
            // Leave 14 lines to play, some of them after sensible moves only.
            while game.lines.iter().filter(|l| l.is_none()).count() > 14 {
                let line = if seed % 4 > 0 {
                    choose(&game, Skill::Normal, &mut rng)
                } else {
                    rng.below(game.lines.len())
                };
                game.play(line);
            }
            let mut net = Net::new(&game);
            let solved = net.solve(game.mask(), &mut { usize::MAX }).unwrap();
            let expected = brute(&net, game.mask(), &mut HashMap::default());
            assert_eq!(solved, expected, "seed {seed}");
        }
    }

    fn wins(a: Skill, b: Skill, n: usize, treasure: bool, games: usize) -> usize {
        let mut won = 0;
        for i in 0..games {
            let mut rng = Rng(i as u64);
            let mut game = Game::new(n, (i % 2) as u8);
            if treasure {
                game.hide_treasure(&mut rng);
            }
            while !game.over() {
                let skill = if game.turn == 0 { a } else { b };
                let line = choose(&game, skill, &mut rng);
                assert!(game.play(line).is_some());
            }
            won += (game.score(0) > game.score(1)) as usize;
        }
        won
    }

    #[test]
    fn each_bot_beats_the_one_below() {
        for (n, treasure) in [(3, false), (5, false), (5, true)] {
            let easy = wins(Skill::Normal, Skill::Easy, n, treasure, 40);
            let hard = wins(Skill::Hard, Skill::Normal, n, treasure, 40);
            println!("{n}x{n} treasure={treasure}: normal {easy}/40, hard {hard}/40");
            assert!(easy >= 30, "normal beat easy only {easy}/40 on {n}x{n}");
            assert!(hard >= 28, "hard beat normal only {hard}/40 on {n}x{n}");
        }
    }

    #[test]
    fn puzzles_can_be_won_but_not_by_greed() {
        for level in 0..30 {
            let game = puzzle(level);
            assert_eq!(game.mask(), puzzle(level).mask(), "same level, same puzzle");
            assert_eq!((game.score(0), game.score(1), game.turn), (0, 0, 0));
            let mut played = game.clone();
            let mut rng = Rng(level as u64);
            while !played.over() {
                let line = choose(&played, Skill::Hard, &mut rng);
                played.play(line);
            }
            assert!(played.score(0) > played.score(1), "level {level}");
            // Take every box and try all kinds of other lines: never a win.
            for _ in 0..60 {
                let mut played = game.clone();
                while !played.over() {
                    let line = if played.turn == 1 {
                        choose(&played, Skill::Hard, &mut rng)
                    } else if rng.below(2) == 0 {
                        choose(&played, Skill::Normal, &mut rng)
                    } else {
                        let (net, drawn) = (Net::new(&played), played.mask());
                        let free: Vec<_> = net.free(drawn).collect();
                        let take = free.iter().find(|&&l| net.gain(drawn, l) > 0);
                        take.copied().unwrap_or_else(|| pick(&free, &mut rng))
                    };
                    played.play(line);
                }
                assert!(
                    played.score(0) <= played.score(1),
                    "greed won level {level}"
                );
            }
        }
    }
}
