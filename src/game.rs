//! Rules of the game. No Bevy in here, so everything can be tested headless.
//!
//! Lines are numbered: first the horizontal ones (top row to bottom row), then
//! the vertical ones. A 7x7 board has 112 lines, so a position fits in a `u128`.

pub type Line = usize;

/// Owner of the lines a puzzle starts with.
pub const NOBODY: u8 = 2;

#[derive(Clone)]
pub struct Game {
    /// Boxes per side.
    pub n: usize,
    /// Who drew each line.
    pub lines: Vec<Option<u8>>,
    /// Who closed each box.
    pub owner: Vec<Option<u8>>,
    /// Points each box is worth.
    pub value: Vec<i32>,
    pub turn: u8,
    /// Lines drawn so far and who drew them.
    pub history: Vec<(Line, u8)>,
}

impl Game {
    pub fn new(n: usize, starter: u8) -> Self {
        Game {
            n,
            lines: vec![None; 2 * n * (n + 1)],
            owner: vec![None; n * n],
            value: vec![1; n * n],
            turn: starter,
            history: vec![],
        }
    }

    /// The four lines around a box: top, bottom, left, right.
    pub fn sides(&self, cell: usize) -> [Line; 4] {
        let (row, col) = (cell / self.n, cell % self.n);
        let top = row * self.n + col;
        let left = self.n * (self.n + 1) + row * (self.n + 1) + col;
        [top, top + self.n, left, left + 1]
    }

    /// Grid points (row, column) at both ends of a line.
    pub fn ends(&self, line: Line) -> [(usize, usize); 2] {
        let horizontal = self.n * (self.n + 1);
        if line < horizontal {
            let (row, col) = (line / self.n, line % self.n);
            [(row, col), (row, col + 1)]
        } else {
            let i = line - horizontal;
            let (row, col) = (i / (self.n + 1), i % (self.n + 1));
            [(row, col), (row + 1, col)]
        }
    }

    /// The one or two boxes a line belongs to.
    pub fn cells(&self, line: Line) -> impl Iterator<Item = usize> {
        let n = self.n;
        let [(row, col), (end_row, _)] = self.ends(line);
        let (before, after) = if row == end_row {
            (
                row.checked_sub(1).map(|r| r * n + col),
                (row < n).then_some(row * n + col),
            )
        } else {
            (
                col.checked_sub(1).map(|c| row * n + c),
                (col < n).then_some(row * n + col),
            )
        };
        before.into_iter().chain(after)
    }

    /// Draws a line for the player in turn and returns how many boxes it closed.
    /// Closing a box keeps the turn. `None` if the line was already drawn.
    pub fn play(&mut self, line: Line) -> Option<usize> {
        if self.lines.get(line)?.is_some() {
            return None;
        }
        let player = self.turn;
        self.lines[line] = Some(player);
        self.history.push((line, player));
        let mut closed = 0;
        for cell in self.cells(line) {
            if self.sides(cell).iter().all(|&s| self.lines[s].is_some()) {
                self.owner[cell] = Some(player);
                closed += 1;
            }
        }
        if closed == 0 {
            self.turn = 1 - player;
        }
        Some(closed)
    }

    /// Takes back the last line and returns who had drawn it.
    pub fn undo(&mut self) -> Option<u8> {
        let (line, player) = self.history.pop()?;
        self.lines[line] = None;
        for cell in self.cells(line) {
            self.owner[cell] = None;
        }
        self.turn = player;
        Some(player)
    }

    pub fn score(&self, player: u8) -> i32 {
        let owned = |&(owner, _): &(&Option<u8>, &i32)| *owner == Some(player);
        let boxes = self.owner.iter().zip(&self.value);
        boxes.filter(owned).map(|(_, value)| value).sum()
    }

    pub fn over(&self) -> bool {
        self.lines.iter().all(Option::is_some)
    }

    /// Drawn lines as a bit set.
    pub fn mask(&self) -> u128 {
        let drawn = |(i, line): (usize, &Option<u8>)| line.map(|_| 1 << i);
        self.lines.iter().enumerate().filter_map(drawn).sum()
    }

    /// Makes about one box in five worth 3 points, and a few worth 5.
    pub fn hide_treasure(&mut self, rng: &mut Rng) {
        for value in &mut self.value {
            *value = match rng.below(20) {
                0 => 5,
                1..=4 => 3,
                _ => 1,
            };
        }
        // Small boards can roll no treasure at all.
        let jackpot = rng.below(self.value.len());
        self.value[jackpot] = 5;
    }
}

/// SplitMix64: enough randomness for bots, puzzles and pen wobble.
#[derive(Clone, Default)]
pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    /// Between -1 and 1.
    pub fn wobble(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 23) as f32 - 1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_line_touches_the_boxes_it_is_a_side_of() {
        for n in 3..=7 {
            let game = Game::new(n, 0);
            for line in 0..game.lines.len() {
                let expected: Vec<_> = (0..n * n)
                    .filter(|&cell| game.sides(cell).contains(&line))
                    .collect();
                assert_eq!(game.cells(line).collect::<Vec<_>>(), expected);
            }
        }
    }

    #[test]
    fn whoever_closes_the_box_owns_it_and_goes_again() {
        let mut game = Game::new(3, 0);
        let [top, bottom, left, right] = game.sides(4);
        assert_eq!(game.play(top), Some(0));
        assert_eq!(game.turn, 1);
        assert_eq!(game.play(top), None, "a line can only be drawn once");
        assert_eq!(game.turn, 1);
        game.play(bottom);
        game.play(left);
        assert_eq!(game.play(right), Some(1));
        assert_eq!((game.turn, game.score(0), game.score(1)), (1, 0, 1));
    }

    #[test]
    fn undo_gives_back_the_box_and_the_turn() {
        let mut game = Game::new(3, 0);
        for side in game.sides(0) {
            game.play(side);
        }
        assert_eq!(game.score(1), 1);
        assert_eq!(game.undo(), Some(1));
        assert_eq!((game.turn, game.score(1)), (1, 0));
        while game.undo().is_some() {}
        assert_eq!((game.turn, game.mask()), (0, 0));
    }

    #[test]
    fn all_points_are_handed_out_by_the_end() {
        let mut rng = Rng(7);
        let mut game = Game::new(5, 0);
        game.hide_treasure(&mut rng);
        while !game.over() {
            game.play(rng.below(game.lines.len()));
        }
        assert_eq!(
            game.score(0) + game.score(1),
            game.value.iter().sum::<i32>()
        );
    }
}
