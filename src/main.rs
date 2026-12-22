use bevy::{
    input::{keyboard::KeyboardInput, touch::Touches, ButtonState},
    prelude::*,
    render::camera::ScalingMode,
    utils::{HashSet, Instant},
    window::PrimaryWindow,
};
use table::{Action, Mode, Table, MODES, RIVALS, SIZES};
use view::{Grid, Page};

mod ai;
mod game;
mod ink;
mod sound;
mod table;
mod view;

/// Where the person is pointing, and the line that would be drawn.
#[derive(Resource, Default)]
struct Aim {
    pointer: Option<Vec2>,
    line: Option<game::Line>,
    /// The arrows chose the line, and keep it until the mouse moves.
    by_keys: bool,
    /// A new board has just come up right where the button was. Until this time,
    /// another click is the second half of a double click.
    quiet_until: f32,
}

fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Dots & Boxes".into(),
                resolution: view::PAGE.into(),
                ..default()
            }),
            ..default()
        }))
        .insert_resource(ClearColor(view::PAPER))
        .init_resource::<Table>()
        .init_resource::<Page>()
        .init_resource::<Aim>()
        .init_resource::<sound::Sounds>()
        .add_systems(Startup, setup)
        .add_systems(
            Update,
            (
                tick, // Before any move, so nobody draws after running out of time.
                point,
                press,
                keys,
                render,
                ink::draw,
                ink::flow,
                sound::play,
            )
                .chain(),
        )
        .run();
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    let mut camera = Camera2dBundle::default();
    camera.projection.scaling_mode = ScalingMode::AutoMin {
        min_width: view::PAGE.x,
        min_height: view::PAGE.y,
    };
    commands.spawn(camera);
    for item in view::paper() {
        ink::spawn(&item, &mut commands, &mut meshes, &mut materials);
    }
}

fn point(
    window: Query<&Window, With<PrimaryWindow>>,
    camera: Query<(&Camera, &GlobalTransform)>,
    touches: Res<Touches>,
    table: Res<Table>,
    mut aim: ResMut<Aim>,
) {
    let (Ok(window), Ok((camera, transform))) = (window.get_single(), camera.get_single()) else {
        return;
    };
    // The newest finger counts, even if it's gone already or others are resting.
    let mut new = touches.iter_just_pressed();
    let finger = new.next().or(touches.iter().next());
    let pointer = finger
        .map(|touch| touch.position())
        .or(window.cursor_position())
        .and_then(|at| camera.viewport_to_world_2d(transform, at));
    if pointer != aim.pointer {
        aim.pointer = pointer;
        aim.by_keys = false;
    }
    // Looked up every time, because the board can change under a still mouse.
    if !aim.by_keys {
        aim.line = pointer.and_then(|at| line_under(&table, at));
    }
}

fn line_under(table: &Table, at: Vec2) -> Option<game::Line> {
    Grid::new(table.game.n).line_at(&table.game, at)
}

fn press(
    mouse: Res<ButtonInput<MouseButton>>,
    touches: Res<Touches>,
    time: Res<Time>,
    page: Res<Page>,
    mut aim: ResMut<Aim>,
    mut table: ResMut<Table>,
) {
    if !mouse.just_pressed(MouseButton::Left) && !touches.any_just_pressed() {
        return;
    }
    let Some(at) = aim.pointer else {
        return;
    };
    let now = time.elapsed_seconds();
    if now < aim.quiet_until {
        return;
    }
    aim.by_keys = false;
    aim.line = None;
    // Only what is under the pointer counts, whatever the arrows had chosen.
    let line = line_under(&table, at).map(Action::Draw);
    let Some(action) = page.button_at(at).or(line) else {
        return;
    };
    table.act(action, time.elapsed().as_nanos() as u64);
    let deals = matches!(action, Action::Start | Action::Restart | Action::Level(_));
    if deals && table.playing {
        aim.quiet_until = now + 0.4;
    }
}

fn keys(
    mut events: EventReader<KeyboardInput>,
    mut held: Local<HashSet<KeyCode>>,
    mut going: Local<bool>,
    time: Res<Time>,
    page: Res<Page>,
    mut aim: ResMut<Aim>,
    mut table: ResMut<Table>,
) {
    // `going` is still as the page on screen shows it, which is what Enter answers
    // to: a game that has only just ended has nothing to say yes to.
    // One by one: after a slow frame several come together, and order matters.
    for event in events.read() {
        let key = event.key_code;
        if event.state == ButtonState::Released {
            held.remove(&key);
            continue;
        }
        if !held.insert(key) {
            continue; // Repeated by the system while it's held down.
        }
        let arrow = match key {
            KeyCode::ArrowLeft => Vec2::NEG_X,
            KeyCode::ArrowRight => Vec2::X,
            KeyCode::ArrowUp => Vec2::Y,
            KeyCode::ArrowDown => Vec2::NEG_Y,
            _ => Vec2::ZERO,
        };
        if table.playing && arrow != Vec2::ZERO {
            aim.line = Grid::new(table.game.n).step(&table.game, aim.line, arrow);
            aim.by_keys = true;
        }
        let action = match key {
            KeyCode::KeyM => Some(Action::Sound),
            KeyCode::Escape if table.playing => Some(Action::Menu),
            KeyCode::KeyU | KeyCode::KeyZ if table.playing => Some(Action::Undo),
            KeyCode::KeyH if *going => Some(Action::Hint),
            KeyCode::KeyR if table.playing => Some(Action::Restart),
            KeyCode::Enter | KeyCode::Space if *going => aim.line.map(Action::Draw),
            KeyCode::Enter | KeyCode::Space => page.main_action(),
            KeyCode::Digit1 if !table.playing => Some(Action::Mode(after(&MODES, table.mode))),
            KeyCode::Digit2 if !table.playing && table.mode == Mode::Puzzles => {
                Some(Action::Level(table.level + 1))
            }
            KeyCode::Digit2 if !table.playing => Some(Action::Rival(after(&RIVALS, table.rival))),
            KeyCode::Digit3 if !table.playing => Some(Action::Size(after(&SIZES, table.size))),
            _ => None,
        };
        let Some(action) = action else {
            continue;
        };
        let drawn = table.game.history.len();
        table.act(action, time.elapsed().as_nanos() as u64);
        match action {
            // Keep the keyboard's place on the board, unless it was too early to
            // draw: then the line is still waiting for the next try.
            Action::Draw(line) if table.game.history.len() > drawn => {
                aim.line = Grid::new(table.game.n).step(&table.game, Some(line), Vec2::X);
                aim.by_keys = true;
            }
            // A place on the old board means nothing on a new one.
            Action::Start | Action::Restart | Action::Level(_) => {
                aim.line = None;
                aim.by_keys = false;
            }
            _ => {}
        }
    }
    *going = table.playing && table.outcome.is_none();
}

/// The choice that follows another, going back to the first after the last.
fn after<T: Copy + PartialEq>(all: &[T], now: T) -> T {
    let next = all.iter().skip_while(|&&one| one != now).nth(1);
    *next.unwrap_or(&all[0])
}

/// Bevy's own times won't do for the clocks: one skips most of a long frame, and
/// the real one can bring it a frame late, when it's already the other's turn.
fn tick(mut last: Local<Option<Instant>>, mut table: ResMut<Table>) {
    let now = Instant::now();
    let before = last.replace(now).unwrap_or(now);
    table.tick((now - before).as_secs_f32());
}

// ponytail: rebuilds the whole description every frame (a few thousand points);
// gate it on changes if it ever shows up in a profile.
fn render(mut aim: ResMut<Aim>, table: Res<Table>, mut page: ResMut<Page>) {
    let taken = |line: &game::Line| !matches!(table.game.lines.get(*line), Some(None));
    if aim.line.as_ref().is_some_and(taken) {
        aim.line = None;
    }
    *page = view::view(&table, aim.pointer, aim.line);
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::{
        input::{
            keyboard::Key,
            mouse::MouseButtonInput,
            touch::{TouchInput, TouchPhase},
            InputPlugin,
        },
        render::{
            camera::{camera_system, ManualTextureViews},
            texture::Image,
        },
        window::{WindowCreated, WindowResized, WindowScaleFactorChanged},
    };
    use std::{thread::sleep, time::Duration};

    /// The game without a screen or sound, with a friend on a 5x5 board.
    struct Player(App);

    impl Player {
        fn new() -> Self {
            let mut app = App::new();
            app.add_plugins(InputPlugin)
                .add_event::<WindowCreated>()
                .add_event::<WindowResized>()
                .add_event::<WindowScaleFactorChanged>()
                .add_event::<AssetEvent<Image>>()
                .init_resource::<Assets<Image>>()
                .init_resource::<ManualTextureViews>()
                .init_resource::<Time>()
                .init_resource::<Table>()
                .init_resource::<Page>()
                .init_resource::<Aim>()
                .add_systems(PreUpdate, camera_system::<OrthographicProjection>)
                .add_systems(Update, (tick, point, press, keys, render).chain());
            let window = Window {
                resolution: view::PAGE.into(),
                ..default()
            };
            let window = app.world.spawn((window, PrimaryWindow)).id();
            app.world.send_event(WindowCreated { window });
            app.world.spawn(Camera2dBundle::default());
            let mut player = Player(app);
            player.table().act(Action::Rival(None), 0);
            player.table().act(Action::Start, 1);
            player.0.update();
            player
        }

        fn table(&mut self) -> Mut<'_, Table> {
            self.0.world.resource_mut()
        }

        fn window(&mut self) -> (Entity, Mut<'_, Window>) {
            let mut windows = self.0.world.query::<(Entity, &mut Window)>();
            windows.single_mut(&mut self.0.world)
        }

        fn drawn(&mut self) -> Vec<game::Line> {
            self.table().game.history.iter().map(|h| h.0).collect()
        }

        fn aim(&self) -> Option<game::Line> {
            self.0.world.resource::<Aim>().line
        }

        /// Presses and releases some keys, all of them before the next frame.
        fn keys(&mut self, keys: &[KeyCode]) {
            let window = self.window().0;
            for &key_code in keys {
                for state in [ButtonState::Pressed, ButtonState::Released] {
                    self.0.world.send_event(KeyboardInput {
                        key_code,
                        logical_key: Key::Space,
                        state,
                        window,
                    });
                }
            }
            self.0.update();
        }

        /// From the page to the window, where y goes down.
        fn on_screen(at: Vec2) -> Vec2 {
            Vec2::new(at.x, -at.y) + view::PAGE / 2.0
        }

        fn mouse_to(&mut self, at: Vec2) {
            let at = Some(Self::on_screen(at));
            self.window().1.set_cursor_position(at);
            self.0.update();
        }

        fn click(&mut self) {
            let window = self.window().0;
            for state in [ButtonState::Pressed, ButtonState::Released] {
                self.0.world.send_event(MouseButtonInput {
                    button: MouseButton::Left,
                    state,
                    window,
                });
            }
            self.0.update();
        }

        fn touch(&mut self, id: u64, at: Vec2, phases: &[TouchPhase]) {
            let window = self.window().0;
            for &phase in phases {
                self.0.world.send_event(TouchInput {
                    phase,
                    position: Self::on_screen(at),
                    window,
                    force: None,
                    id,
                });
            }
            self.0.update();
        }
    }

    /// The middle of the board, slightly to the left: nearest to the left side of
    /// the box in the center.
    const CENTER: Vec2 = Vec2::new(150.0, -20.0);

    fn under(player: &mut Player, at: Vec2) -> game::Line {
        line_under(&player.table(), at).unwrap()
    }

    #[test]
    fn drawing_too_early_keeps_the_line() {
        let mut player = Player::new();
        player.table().act(Action::Rival(Some(ai::Skill::Easy)), 0);
        player.keys(&[KeyCode::ArrowRight, KeyCode::Space]);
        assert_eq!(player.drawn().len(), 1);
        let chosen = player.aim();
        player.keys(&[KeyCode::Space]);
        assert_eq!((player.drawn().len(), player.aim()), (1, chosen));
    }

    #[test]
    fn a_still_mouse_points_at_the_new_board() {
        let mut player = Player::new();
        player.mouse_to(CENTER);
        player.keys(&[KeyCode::Escape, KeyCode::Digit3]);
        player.keys(&[KeyCode::Enter]);
        player.0.update();
        assert_eq!(player.table().game.n, 6);
        let line = under(&mut player, CENTER);
        assert_eq!(player.aim(), Some(line));
        player.click();
        assert_eq!(player.drawn(), [line]);
        player.keys(&[KeyCode::KeyU]);
        assert!(player.drawn().is_empty());
        player.click();
        assert_eq!(player.drawn(), [line], "the same line again after undoing");
    }

    #[test]
    fn clicks_draw_what_is_under_the_mouse() {
        let mut player = Player::new();
        player.mouse_to(Vec2::new(600.0, 300.0));
        player.keys(&[KeyCode::ArrowRight, KeyCode::Space]);
        assert!(player.drawn().len() == 1 && player.aim().is_some());
        player.click();
        assert_eq!(player.drawn().len(), 1, "that was blank paper");

        player.mouse_to(CENTER);
        let line = under(&mut player, CENTER);
        player.keys(&[KeyCode::ArrowUp]);
        assert_ne!(player.aim(), Some(line));
        player.click();
        assert_eq!(player.drawn().last(), Some(&line));
    }

    #[test]
    fn a_double_click_on_play_draws_nothing() {
        let play = |player: &Player| {
            let page = player.0.world.resource::<Page>();
            page.buttons.last().unwrap().area.center()
        };
        let mut player = Player::new();
        player.keys(&[KeyCode::Escape]);
        let at = play(&player);
        player.mouse_to(at);
        player.click();
        assert!(player.table().playing);
        let line = under(&mut player, at); // The board comes up right there.
        player.click();
        player.mouse_to(at + Vec2::X);
        player.click();
        assert!(player.drawn().is_empty());
        let mut time = player.0.world.resource_mut::<Time>();
        time.advance_by(Duration::from_secs(1));
        player.click();
        assert_eq!(player.drawn(), [line], "a click of its own");

        let mut player = Player::new();
        player.keys(&[KeyCode::Escape]);
        for id in 1..3 {
            player.touch(id, at, &[TouchPhase::Started]);
            player.touch(id, at, &[TouchPhase::Ended]);
        }
        assert!(player.table().playing && player.drawn().is_empty());
    }

    #[test]
    fn enter_wakes_a_mouse_that_was_on_a_button() {
        let mut player = Player::new();
        player.keys(&[KeyCode::Escape]);
        let page = player.0.world.resource::<Page>();
        let six = page.buttons.iter().find(|b| b.action == Action::Size(6));
        let at = six.unwrap().area.center();
        player.mouse_to(at);
        player.click();
        player.keys(&[KeyCode::Enter]);
        player.0.update();
        let line = under(&mut player, at);
        assert_eq!(player.aim(), Some(line));
        player.click();
        assert_eq!(player.drawn(), [line]);
    }

    #[test]
    fn keys_in_one_frame_keep_their_order() {
        for arrow in [KeyCode::ArrowRight, KeyCode::ArrowDown, KeyCode::ArrowLeft] {
            for draw in [KeyCode::Space, KeyCode::Enter] {
                let (mut slow, mut fast) = (Player::new(), Player::new());
                for key in [arrow, arrow, draw, arrow, draw] {
                    slow.keys(&[key]);
                }
                fast.keys(&[arrow, arrow, draw, arrow, draw]);
                assert_eq!(slow.drawn().len(), 2);
                assert_eq!(slow.drawn(), fast.drawn());
            }
        }
    }

    #[test]
    fn holding_a_key_counts_once() {
        let mut player = Player::new();
        player.keys(&[KeyCode::ArrowRight]);
        let window = player.window().0;
        for _ in 0..5 {
            player.0.world.send_event(KeyboardInput {
                key_code: KeyCode::Space,
                logical_key: Key::Space,
                state: ButtonState::Pressed,
                window,
            });
            player.0.update();
        }
        assert_eq!(player.drawn().len(), 1);
    }

    #[test]
    fn every_tap_counts_where_it_lands() {
        let mut player = Player::new();
        let line = under(&mut player, CENTER);
        player.touch(1, CENTER, &[TouchPhase::Started, TouchPhase::Ended]);
        assert_eq!(player.drawn(), [line], "over within a frame");

        let elsewhere = CENTER + Vec2::new(120.0, 0.0);
        for id in 2..12 {
            // One finger rests on blank paper while another one plays.
            let mut player = Player::new();
            player.touch(1, Vec2::new(600.0, 300.0), &[TouchPhase::Started]);
            player.touch(id, elsewhere, &[TouchPhase::Started]);
            let line = under(&mut Player::new(), elsewhere);
            assert_eq!(player.drawn(), [line]);
        }
    }

    #[test]
    fn keys_after_play_leave_the_settings_alone() {
        let mut player = Player::new();
        player.keys(&[KeyCode::Escape]);
        player.keys(&[KeyCode::Digit3, KeyCode::Enter, KeyCode::Digit1]);
        let table = player.table();
        assert!(table.playing && table.mode == Mode::Classic);
        assert_eq!((table.size, table.game.n), (6, 6));
    }

    impl Player {
        /// A game against the clock, with the first line drawn.
        fn blitz() -> Self {
            let mut player = Player::new();
            player.table().act(Action::Mode(Mode::Blitz), 0);
            player.table().act(Action::Start, 1);
            player.table().act(Action::Draw(0), 1);
            player.0.update();
            player
        }
    }

    #[test]
    fn the_clock_runs_while_the_game_is_stuck() {
        let mut player = Player::blitz();
        let before = player.table().clocks[1];
        sleep(Duration::from_millis(400));
        player.0.update();
        assert!(player.table().clocks[1] <= before - 0.4);
    }

    #[test]
    fn nobody_draws_after_running_out_of_time() {
        for click in [true, false] {
            let mut player = Player::blitz();
            player.mouse_to(CENTER);
            player.keys(&[KeyCode::ArrowUp]);
            player.table().clocks[1] = 0.005;
            sleep(Duration::from_millis(16));
            if click {
                player.click();
            } else {
                player.keys(&[KeyCode::Space]);
            }
            assert_eq!(player.drawn(), [0]);
            let table = player.table();
            assert!(table.playing && !table.muted);
            let outcome = table.outcome.unwrap();
            assert!(outcome.on_time && outcome.winner == Some(0));
        }
    }
}
