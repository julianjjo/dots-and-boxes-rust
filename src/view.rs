//! What the page looks like for a given state: a sheet of squared paper, 1280 by
//! 720, with the board on it and the score in the margin.

use crate::{
    ai::Skill,
    game::{Game, Line, NOBODY},
    ink::{circled, letters, pen, scribble, Item, Shape, Stroke},
    table::{Action, Mode, Table, MODES, RIVALS, SIZES},
};
use bevy::prelude::*;

/// Side of the squares printed on the paper. Everything drawn lines up with it.
const SQUARE: f32 = 20.0;
pub const PAGE: Vec2 = Vec2::new(1280.0, 720.0);
/// The red line of the margin.
const MARGIN: f32 = -260.0;
const LEFT: f32 = -600.0;
const BODY: f32 = -220.0;

pub const PAPER: Color = Color::rgb(0.968, 0.98, 0.988);
const RULING: Color = Color::rgb(0.80, 0.875, 0.93);
const RED_RULE: Color = Color::rgb(0.93, 0.62, 0.65);
const PENCIL: Color = Color::rgb(0.17, 0.19, 0.23);
const FAINT: Color = Color::rgb(0.40, 0.44, 0.50);
const MARKER: Color = Color::rgb(1.0, 0.91, 0.36);
/// Blue pen, red pen, and the pencil that starts the puzzles.
const PENS: [Color; 3] = [
    Color::rgb(0.13, 0.25, 0.78),
    Color::rgb(0.82, 0.12, 0.22),
    FAINT,
];
const SHADES: [Color; 2] = [Color::rgb(0.60, 0.68, 0.94), Color::rgb(0.95, 0.62, 0.66)];

#[derive(Clone, Copy)]
pub struct Button {
    pub area: Rect,
    pub action: Action,
}

#[derive(Resource, Default)]
pub struct Page {
    pub items: Vec<Item>,
    pub buttons: Vec<Button>,
}

impl Page {
    pub fn button_at(&self, point: Vec2) -> Option<Action> {
        let button = self.buttons.iter().find(|b| b.area.contains(point))?;
        Some(button.action)
    }

    /// What the Enter key does: the last button is always the main one.
    pub fn main_action(&self) -> Option<Action> {
        self.buttons.last().map(|b| b.action)
    }

    fn ink(&mut self, strokes: Vec<Stroke>, width: f32, color: Color, z: f32) -> &mut Item {
        self.items.push(Item {
            shape: Shape::Ink(strokes, width),
            color,
            z,
            delay: 0.0,
            seconds: 0.0,
        });
        self.items.last_mut().unwrap()
    }

    fn text(&mut self, text: impl Into<String>, x: f32, y: f32, size: f32, color: Color) {
        self.items.push(Item {
            shape: Shape::Text(text.into(), Vec2::new(x, y), size),
            color,
            z: 5.0,
            delay: 0.0,
            seconds: 0.0,
        });
    }

    fn lettering(&mut self, text: &str, at: Vec2, unit: f32, color: Color) -> &mut Item {
        let paths = letters(text, at, unit).into_iter().enumerate();
        let strokes = paths.map(|(i, path)| pen(&path, i as u64)).collect();
        let item = self.ink(strokes, 2.0 + unit * 0.2, color, 4.0);
        item.seconds = 0.12 * text.len() as f32;
        item
    }

    /// A stroke of highlighter, printed under the ruling so it looks see-through.
    fn mark(&mut self, from: Vec2, to: Vec2, width: f32) {
        let stroke = pen(&[from, to], from.x.to_bits() as u64);
        self.ink(vec![stroke], width, MARKER, -1.0).seconds = 0.12;
    }

    /// A box from the game used as a button: four dots and four lines.
    fn main_button(&mut self, area: Rect, label: &str, action: Action, pointer: Option<Vec2>) {
        let (min, max) = (area.min, area.max);
        let corners = [min, Vec2::new(min.x, max.y), max, Vec2::new(max.x, min.y)];
        let [a, b, c, d] = corners;
        self.ink(vec![pen(&[a, b, c, d, a], 5)], 5.0, PENS[0], 3.0)
            .seconds = 0.4;
        self.ink(corners.map(|p| vec![p]).into(), 11.0, PENCIL, 4.0);
        if pointer.is_some_and(|p| area.contains(p)) {
            let shade = scribble(area.inset(-7.0), 13.0, true, 9);
            self.ink(vec![shade], 5.0, SHADES[0], 1.0).seconds = 0.3;
        }
        let size = 26.0;
        let x = area.center().x - width_of(label, size) / 2.0;
        self.text(label, x, area.center().y, size, PENCIL);
        self.buttons.push(Button { area, action });
    }

    /// Multiple choice, answered by circling.
    fn choices(
        &mut self,
        y: f32,
        label: &str,
        choices: Vec<(String, Action, bool)>,
        pointer: Option<Vec2>,
    ) {
        self.text(label, BODY, y, 24.0, FAINT);
        let mut x = BODY + 130.0;
        for (i, (text, action, chosen)) in choices.into_iter().enumerate() {
            let width = width_of(&text, 28.0);
            let area = Rect::new(x - 20.0, y - 22.0, x + width + 20.0, y + 22.0);
            if chosen {
                let seed = i as u64 + y.to_bits() as u64;
                self.ink(vec![circled(area, seed)], 3.5, PENS[0], 3.0)
                    .seconds = 0.25;
            } else if pointer.is_some_and(|p| area.contains(p)) {
                self.mark(Vec2::new(x, y), Vec2::new(x + width, y), 28.0);
            }
            self.text(text, x, y, 28.0, PENCIL);
            self.buttons.push(Button { area, action });
            x += width + 44.0;
        }
    }
}

/// The font is monospaced: every letter is half as wide as its size.
fn width_of(text: &str, size: f32) -> f32 {
    text.len() as f32 * size * 0.5
}

/// Where the board goes on the page.
#[derive(Clone, Copy)]
pub struct Grid {
    n: usize,
    cell: f32,
    corner: Vec2,
}

impl Grid {
    pub fn new(n: usize) -> Self {
        let cell = SQUARE * [9.0, 7.0, 6.0, 5.0, 4.0][n - SIZES[0]];
        let side = n as f32 * cell;
        let snap = |x: f32| (x / SQUARE).round() * SQUARE;
        Grid {
            n,
            cell,
            corner: Vec2::new(snap(190.0 - side / 2.0), snap(side / 2.0 - 20.0)),
        }
    }

    fn dot(&self, (row, col): (usize, usize)) -> Vec2 {
        self.corner + Vec2::new(col as f32, -(row as f32)) * self.cell
    }

    fn line(&self, game: &Game, line: Line) -> [Vec2; 2] {
        game.ends(line).map(|end| self.dot(end))
    }

    fn area(&self, cell: usize) -> Rect {
        let (row, col) = (cell / self.n, cell % self.n);
        Rect::from_corners(self.dot((row, col)), self.dot((row + 1, col + 1)))
    }

    /// The undrawn line closest to a point. No need to aim: anywhere in a box
    /// picks its nearest side, unless that one is taken.
    pub fn line_at(&self, game: &Game, point: Vec2) -> Option<Line> {
        let distance = |line: Line| {
            let [a, b] = self.line(game, line);
            let along = (point - a).dot(b - a) / (b - a).length_squared();
            point.distance(a.lerp(b, along.clamp(0.0, 1.0)))
        };
        let nearest = (0..game.lines.len()).min_by(|&a, &b| distance(a).total_cmp(&distance(b)))?;
        let near = distance(nearest) < self.cell * 0.5;
        (near && game.lines[nearest].is_none()).then_some(nearest)
    }

    /// The next undrawn line from another one, for playing with the arrow keys.
    /// Left and right read the lines like words, row after row and around, so they
    /// get to every one of them. Up and down go to the closest one that way.
    pub fn step(&self, game: &Game, from: Option<Line>, toward: Vec2) -> Option<Line> {
        let middle = |line: Line| self.line(game, line).iter().sum::<Vec2>() / 2.0;
        let free = (0..game.lines.len()).filter(|&l| game.lines[l].is_none());
        let Some(from) = from else {
            return free.min_by(|&a, &b| {
                let off = |l| middle(l).distance(self.area(self.n * self.n / 2).center());
                off(a).total_cmp(&off(b))
            });
        };
        // Row and column in half boxes, so upright lines have rows of their own.
        let spot = |line: Line| {
            let [(row, col), (end_row, end_col)] = game.ends(line);
            (row + end_row, col + end_col)
        };
        let here = spot(from);
        let next = if toward.x > 0.0 {
            free.min_by_key(|&line| (spot(line) <= here, spot(line)))
        } else if toward.x < 0.0 {
            free.max_by_key(|&line| (spot(line) < here, spot(line)))
        } else {
            let ahead = |line: &Line| match toward.y > 0.0 {
                true => spot(*line).0 < here.0,
                false => spot(*line).0 > here.0,
            };
            free.filter(ahead).min_by_key(|&line| {
                let (row, col) = spot(line);
                let rows = row.abs_diff(here.0);
                // Between two, first the left side of a box and then its top or
                // bottom. Always the same way would drift across the board.
                let astray = (col < here.1) == (here.0 % 2 == 1);
                (rows + col.abs_diff(here.1), rows, astray)
            })
        };
        next.or(Some(from))
    }
}

/// The squared paper itself, which never changes.
pub fn paper() -> [Item; 2] {
    let far = 100;
    let reach = far as f32 * SQUARE;
    let ruling = (-far..=far).flat_map(|i| {
        let at = i as f32 * SQUARE;
        [
            vec![Vec2::new(at, -reach), Vec2::new(at, reach)],
            vec![Vec2::new(-reach, at), Vec2::new(reach, at)],
        ]
    });
    let margin = vec![Vec2::new(MARGIN, -reach), Vec2::new(MARGIN, reach)];
    let rule = |strokes, width, color, z| Item {
        shape: Shape::Ink(strokes, width),
        color,
        z,
        delay: 0.0,
        seconds: 0.0,
    };
    [
        rule(ruling.collect(), 1.0, RULING, 0.0),
        rule(vec![margin], 2.0, RED_RULE, 0.1),
    ]
}

pub fn view(table: &Table, pointer: Option<Vec2>, focus: Option<Line>) -> Page {
    let mut page = Page::default();
    if table.playing {
        margin(&mut page, table, pointer);
        board(&mut page, table, focus);
    } else {
        menu(&mut page, table, pointer);
    }
    page
}

fn menu(page: &mut Page, table: &Table, pointer: Option<Vec2>) {
    // The title is written with the two pens, and its O's are boxes someone won.
    let at = |letter: f32| Vec2::new(BODY + letter * 3.0 * SQUARE, 200.0);
    let words = [(0.0, "DOTS", 0), (5.0, "&", NOBODY), (7.0, "BOXES", 1)];
    for (i, (letter, word, player)) in words.into_iter().enumerate() {
        page.lettering(word, at(letter), SQUARE, PENS[player as usize])
            .delay = [0.0, 0.45, 0.6][i];
    }
    for (letter, player, delay) in [(1.0, 0, 1.2), (8.0, 1, 1.5)] {
        let corner = at(letter);
        let area = Rect::from_corners(corner, corner + Vec2::new(2.0, 4.0) * SQUARE);
        let shade = scribble(area.inset(-5.0), 11.0, player == 0, 2);
        let item = page.ink(vec![shade], 4.5, SHADES[player], 1.0);
        (item.delay, item.seconds) = (delay, 0.4);
    }

    let modes = MODES.map(|mode| (format!("{mode:?}"), Action::Mode(mode), table.mode == mode));
    page.choices(100.0, "Mode", modes.into(), pointer);
    let about = match table.mode {
        Mode::Classic => "Close the most boxes.",
        Mode::Treasure => "Some boxes are worth 3 or 5 points. Fight for those.",
        Mode::Blitz => "Each player has a clock. Run out of time and you lose.",
        Mode::Puzzles => "The game is half played and you go first. Find the way to win.",
    };
    page.text(about, BODY + 130.0, 58.0, 20.0, FAINT);

    if table.mode == Mode::Puzzles {
        let level = table.level;
        let steps = vec![
            ("-".into(), Action::Level(level - 1), false),
            (format!("{level}"), Action::Level(level), false),
            ("+".into(), Action::Level(level + 1), false),
        ];
        page.choices(-20.0, "Puzzle", steps, pointer);
        let about = "The rival plays perfectly. Taking every box will not be enough.";
        page.text(about, BODY + 130.0, -62.0, 20.0, FAINT);
    } else {
        let rivals = RIVALS.map(|rival| {
            let name = rival.map_or("Friend".into(), |skill| format!("{skill:?}"));
            (name, Action::Rival(rival), table.rival == rival)
        });
        page.choices(-20.0, "Rival", rivals.into(), pointer);
        let sizes = SIZES.map(|n| (format!("{n}x{n}"), Action::Size(n), table.size == n));
        page.choices(-90.0, "Board", sizes.into(), pointer);
    }

    let keys = if table.mode == Mode::Puzzles {
        "Keys: 1 mode, 2 next puzzle"
    } else {
        "Keys: 1 mode, 2 rival, 3 board"
    };
    page.text(keys, BODY + 190.0, -210.0, 18.0, FAINT);
    page.main_button(
        Rect::new(BODY, -240.0, BODY + 160.0, -180.0),
        "Play",
        Action::Start,
        pointer,
    );

    let notes = [
        (260.0, 28.0, "How to play"),
        (218.0, 20.0, "Take turns joining two dots."),
        (180.0, 20.0, "Whoever draws the last side of"),
        (152.0, 20.0, "a box keeps it, and has to"),
        (124.0, 20.0, "draw again."),
        (56.0, 28.0, "How to win"),
        (14.0, 20.0, "Avoid drawing the third side"),
        (-14.0, 20.0, "of a box: it gives it away."),
        (-52.0, 20.0, "Late in the game boxes fall in"),
        (-80.0, 20.0, "long rows. Leave the last two"),
        (-108.0, 20.0, "of a row, and your rival has"),
        (-136.0, 20.0, "to open the next one."),
    ];
    for (y, size, note) in notes {
        page.text(note, LEFT, y, size, PENCIL);
    }
}

fn name(table: &Table, player: u8) -> String {
    match (table.bot(), player) {
        (None, 0) => "Blue".into(),
        (None, _) => "Red".into(),
        (Some(_), 0) => "You".into(),
        (Some(_), _) if table.mode == Mode::Puzzles => "Rival".into(),
        (Some(Skill::Easy), _) => "Easy bot".into(),
        (Some(Skill::Normal), _) => "Normal bot".into(),
        (Some(Skill::Hard), _) => "Hard bot".into(),
    }
}

fn margin(page: &mut Page, table: &Table, pointer: Option<Vec2>) {
    for player in 0..2u8 {
        let i = player as usize;
        let top = 320.0 - 180.0 * i as f32;
        let name = name(table, player);
        if table.outcome.is_none() && table.game.turn == player {
            let end = LEFT + width_of(&name, 28.0);
            page.mark(Vec2::new(LEFT, top), Vec2::new(end, top), 30.0);
        }
        page.text(name, LEFT, top, 28.0, PENS[i]);
        let score = table.game.score(player).to_string();
        page.lettering(&score, Vec2::new(LEFT, top - 120.0), SQUARE, PENS[i])
            .seconds = 0.2;
        if table.outcome.is_some_and(|o| o.winner == Some(player)) {
            let width = (score.len() as f32 * 3.0 - 1.0) * SQUARE;
            let digits = Rect::new(LEFT, top - 120.0, LEFT + width, top - 40.0);
            let around = Rect::from_center_half_size(
                digits.center(),
                digits.half_size() + Vec2::new(32.0, 14.0),
            );
            let item = page.ink(vec![circled(around, 4)], 4.0, PENS[i], 3.0);
            (item.delay, item.seconds) = (1.0, 0.5);
        }
        if table.wins[i] > 0 && table.mode != Mode::Puzzles {
            let wins = match table.wins[i] {
                1 => "1 win".into(),
                n => format!("{n} wins"),
            };
            let x = MARGIN - 30.0 - width_of(&wins, 18.0);
            page.text(wins, x, top, 18.0, FAINT);
        }
        if table.mode == Mode::Blitz {
            let left = table.clocks[i].ceil() as u32;
            let clock = format!("{}:{:02}", left / 60, left % 60);
            let end = MARGIN - 30.0;
            let start = end - width_of(&clock, 40.0);
            if left <= 10 {
                page.mark(
                    Vec2::new(start, top - 80.0),
                    Vec2::new(end, top - 80.0),
                    44.0,
                );
            }
            page.text(clock, start, top - 80.0, 40.0, PENS[i]);
        }
    }

    let mut y = -110.0;
    if let Some(outcome) = table.outcome {
        let solving = table.mode == Mode::Puzzles;
        let title = match (outcome.winner, table.bot()) {
            (Some(0), _) if solving => "SOLVED",
            _ if solving => "NOT YET",
            (None, _) => "A DRAW",
            (Some(0), None) => "BLUE WINS",
            (Some(_), None) => "RED WINS",
            (Some(0), _) => "YOU WIN",
            (Some(_), _) => "BOT WINS",
        };
        let color = outcome.winner.map_or(PENCIL, |w| PENS[w as usize]);
        let item = page.lettering(title, Vec2::new(LEFT, -60.0), 10.0, color);
        (item.delay, item.seconds) = (0.3, 0.7);
        let ahead = (table.game.score(0) - table.game.score(1)).abs();
        let detail = match (outcome.on_time, outcome.winner) {
            (true, _) => "The other clock ran out.".into(),
            (_, Some(1)) if solving => "You had to finish ahead.".into(),
            (_, None) => "Same score for both.".into(),
            _ if ahead == 1 => "By a single point.".into(),
            _ => format!("By {ahead} points."),
        };
        page.text(detail, LEFT, -90.0, 20.0, FAINT);
        y = -230.0;
    } else {
        let yours = table.waiting_for_person();
        let status = match (table.streak, table.bot(), yours) {
            (0, _, false) => "Thinking...".into(),
            (0, None, _) => format!("{}'s turn.", name(table, table.game.turn)),
            (0, Some(_), _) => "Your turn. Draw a line.".into(),
            (n, _, false) => format!("{n} in a row..."),
            (1, ..) => "Box closed. Draw again.".into(),
            (n, ..) => format!("{n} in a row. Draw again."),
        };
        page.text(status, LEFT, -40.0, 22.0, PENCIL);
    }

    let mut entries = vec![];
    if table.can_undo() {
        entries.push(("Undo", "U", Action::Undo));
    }
    if table.outcome.is_none() {
        entries.push(("Hint", "H", Action::Hint));
        entries.push(("Restart", "R", Action::Restart));
    }
    let sound = if table.muted { "Sound off" } else { "Sound on" };
    entries.push((sound, "M", Action::Sound));
    entries.push(("Menu", "Esc", Action::Menu));
    for (label, key, action) in entries {
        let end = LEFT + width_of(label, 24.0);
        let area = Rect::new(LEFT - 10.0, y - 20.0, MARGIN - 20.0, y + 20.0);
        if pointer.is_some_and(|p| area.contains(p)) {
            page.mark(Vec2::new(LEFT, y), Vec2::new(end, y), 26.0);
        }
        page.text(label, LEFT, y, 24.0, PENCIL);
        page.text(key, MARGIN - 80.0, y, 20.0, FAINT);
        page.buttons.push(Button { area, action });
        y -= 40.0;
    }

    if let Some(outcome) = table.outcome {
        let (label, action) = match (table.mode, outcome.winner) {
            (Mode::Puzzles, Some(0)) => ("Next puzzle", Action::Level(table.level + 1)),
            (Mode::Puzzles, _) => ("Try again", Action::Restart),
            _ => ("Rematch", Action::Restart),
        };
        let area = Rect::new(LEFT, -180.0, LEFT + 220.0, -120.0);
        page.main_button(area, label, action, pointer);
    }
}

fn board(page: &mut Page, table: &Table, focus: Option<Line>) {
    let game = &table.game;
    let grid = Grid::new(game.n);
    let n = game.n;

    let caption = match table.mode {
        Mode::Classic => "Close the most boxes.".into(),
        Mode::Treasure => "Numbered boxes are worth more.".into(),
        Mode::Blitz => "Closing boxes does not stop your clock.".into(),
        Mode::Puzzles => format!("Puzzle {}. You go first. Finish ahead.", table.level),
    };
    page.text(caption, grid.corner.x, grid.corner.y + 36.0, 20.0, FAINT);

    for cell in 0..n * n {
        let area = grid.area(cell);
        let value = game.value[cell];
        if value > 1 {
            let unit = grid.cell / 14.0;
            let at = area.center() - Vec2::new(1.0, 2.0) * unit;
            let digit = letters(&value.to_string(), at, unit);
            page.ink(digit, unit * 0.45, PENCIL, 2.5);
            page.ink(vec![vec![area.center()]], grid.cell * 0.56, MARKER, -1.0);
        }
        if let Some(player) = game.owner[cell] {
            let gap = 7.0 + grid.cell * 0.05;
            let area = area.inset(-grid.cell * 0.09);
            let shade = scribble(area, gap, player == 0, cell as u64);
            let item = page.ink(vec![shade], gap * 0.42, SHADES[player as usize], 1.0);
            (item.delay, item.seconds) = (0.12, 0.35);
        }
    }

    for (line, drawn) in game.lines.iter().enumerate() {
        if let Some(player) = drawn {
            let stroke = pen(&grid.line(game, line), line as u64);
            page.ink(vec![stroke], 6.0, PENS[*player as usize], 3.0)
                .seconds = 0.16;
        }
    }
    if let Some(line) = table.hint {
        let [a, b] = grid.line(game, line);
        page.mark(a, b, 20.0);
    }
    if let Some(line) = focus.filter(|_| table.waiting_for_person()) {
        let stroke = pen(&grid.line(game, line), line as u64);
        page.ink(vec![stroke], 6.0, SHADES[game.turn as usize], 2.0);
    }

    let dots = (0..=n).flat_map(|row| (0..=n).map(move |col| vec![grid.dot((row, col))]));
    page.ink(dots.collect(), 11.0, PENCIL, 4.0);
    // The ends of the last line stand out, so the bot's move is easy to find.
    if let Some(&(line, player)) = game.history.last() {
        let ends = grid.line(game, line).map(|end| vec![end]);
        page.ink(ends.into(), 17.0, PENS[player as usize], 4.5);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{game::Rng, table::Outcome};

    #[test]
    fn pointing_near_a_line_picks_it() {
        for n in SIZES {
            let mut game = Game::new(n, 0);
            let grid = Grid::new(n);
            for line in 0..game.lines.len() {
                let [a, b] = grid.line(&game, line);
                let point = (a + b) / 2.0 + Vec2::splat(grid.cell * 0.2);
                assert_eq!(grid.line_at(&game, point), Some(line));
                game.play(line);
                assert_eq!(grid.line_at(&game, point), None, "already drawn");
                game.undo();
            }
            assert_eq!(grid.line_at(&game, Vec2::new(LEFT, 0.0)), None);
        }
    }

    #[test]
    fn arrow_keys_reach_every_line() {
        let mut rng = Rng(1);
        for n in SIZES {
            let (mut game, grid) = (Game::new(n, 0), Grid::new(n));
            // From an empty board to a full one: gaps are where lines get lost.
            while !game.over() {
                let free = game.lines.iter().filter(|line| line.is_none()).count();
                let mut line = grid.step(&game, None, Vec2::X).unwrap();
                let mut reached = vec![];
                for _ in 0..free {
                    assert!(game.lines[line].is_none() && !reached.contains(&line));
                    reached.push(line);
                    let next = grid.step(&game, Some(line), Vec2::X).unwrap();
                    assert_eq!(grid.step(&game, Some(next), Vec2::NEG_X), Some(line));
                    line = next;
                }
                game.play(rng.below(game.lines.len()));
            }
        }
    }

    #[test]
    fn up_and_down_go_around_a_box() {
        let (game, grid) = (Game::new(5, 0), Grid::new(5));
        let [top, bottom, left, _] = game.sides(12);
        for (from, toward, to) in [
            (top, Vec2::NEG_Y, left),
            (left, Vec2::NEG_Y, bottom),
            (bottom, Vec2::Y, left),
            (left, Vec2::Y, top),
        ] {
            assert_eq!(grid.step(&game, Some(from), toward), Some(to));
        }
        assert_eq!(grid.step(&game, Some(0), Vec2::Y), Some(0), "nothing above");
    }

    #[test]
    fn everything_fits_on_the_page_without_overlapping() {
        let sheet = Rect::from_center_size(Vec2::ZERO, PAGE);
        let results = [Some(0), Some(1), None].map(|winner| {
            Some(Outcome {
                winner,
                on_time: false,
            })
        });
        for mode in MODES {
            for size in SIZES {
                for playing in [false, true] {
                    for outcome in results.into_iter().chain([None]) {
                        let mut table = Table::default();
                        table.act(Action::Mode(mode), 0);
                        table.act(Action::Size(size), 0);
                        table.act(Action::Rival(RIVALS[size % 4]), 0);
                        if playing {
                            table.act(Action::Start, 1);
                            table.act(Action::Draw(table.game.lines.len() - 1), 1);
                            table.outcome = outcome;
                        }
                        let page = view(&table, None, None);
                        for (i, a) in page.buttons.iter().enumerate() {
                            assert!(sheet.contains(a.area.min) && sheet.contains(a.area.max));
                            for b in &page.buttons[..i] {
                                let shared = a.area.intersect(b.area);
                                assert!(shared.is_empty(), "{:?} {:?}", a.action, b.action);
                            }
                        }
                        for item in &page.items {
                            if let Shape::Text(text, at, size) = &item.shape {
                                let end = at.x + width_of(text, *size);
                                let limit = if at.x < MARGIN { MARGIN } else { sheet.max.x };
                                assert!(end < limit, "too long: {text}");
                            }
                        }
                    }
                }
            }
        }
    }
}
