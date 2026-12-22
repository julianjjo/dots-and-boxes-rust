
# Dots and Boxes

Dots and Boxes is a digital implementation of the classic pen-and-paper game. Play against three bots or a friend, on a sheet of squared paper. Built with the Bevy engine.

![A game of Treasure against the hard bot](screenshot.png)

## Table of Contents

- [Dots and Boxes](#dots-and-boxes)
  - [Table of Contents](#table-of-contents)
  - [Installation](#installation)
  - [Usage](#usage)
  - [Features](#features)
  - [Code](#code)
  - [Running Tests](#running-tests)
  - [Contributors](#contributors)
  - [License](#license)

## Installation

To set up this project locally, you will need to have Rust and Cargo installed on your machine.

1. Clone the repository:
`git clone https://github.com/yourusername/dots-and-boxes.git`
`cd dots-and-boxes`

2. Build the project:
`cargo build`

## Usage

`cargo run`

Point anywhere near a side of a box and click: the closest line is drawn. Whoever draws the last side of a box keeps it and has to draw again. The most points wins.

| Key | Action |
| --- | --- |
| Arrows, then Space or Enter | Move around the board and draw a line |
| U or Z | Undo your last line (not in Blitz) |
| H | Hint: marks the best line |
| R | Restart, or rematch when the game is over |
| M | Sound on or off |
| Esc | Back to the menu |
| 1, 2, 3 and Enter | Change the mode, rival and board in the menu, and play |

## Features

**Modes**

- Classic: close the most boxes.
- Treasure: some boxes are worth 3 or 5 points, so where you give boxes away matters as much as how many.
- Blitz: each player has a clock. Run out of time and you lose, whatever the score.
- Puzzles: the game is half played and you go first. Every puzzle is checked to be winnable, and to be lost if you just take every box on offer. The rival plays perfectly.

**Rivals**

- Easy takes most of the boxes it sees and otherwise draws anywhere.
- Normal takes every box and avoids giving any away.
- Hard plans ahead, and plays the end of the game perfectly once it is close enough to calculate.
- Friend: two people on the same computer.

Boards go from 3x3 to 7x7. Players take turns starting each rematch.

## Code

| File | What is in it |
| --- | --- |
| `src/game.rs` | The rules, without Bevy |
| `src/ai.rs` | Bots, hints and the puzzle generator |
| `src/table.rs` | A match: modes, clocks, turns and results |
| `src/view.rs` | What the page looks like for a given state |
| `src/ink.rs` | Pen strokes: shapes, lettering and animation |
| `src/sound.rs` | Sounds, synthesized at startup |

The only dependency is [Bevy](https://bevyengine.org) 0.13. There are no asset files.

## Running Tests

`cargo test`

The tests check the hard bot's endgame against brute force, that each bot beats the one below it, and that the puzzles can be solved.

## Contributors

julianjjo

## License

This project is licensed under the MIT License - see the [LICENSE](https://github.com/julianjjo/dots-and-boxes-rust?tab=MIT-1-ov-file) file for details.
