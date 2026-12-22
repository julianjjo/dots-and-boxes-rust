use bevy::{input::touch::Touches, prelude::*, render::camera::ScalingMode, window::PrimaryWindow};
use table::{Action, Mode, Table, MODES, RIVALS, SIZES};
use view::{Grid, Page};

mod ai;
mod game;
mod ink;
mod sound;
mod table;
mod view;

/// Where the person is pointing, and the line that would be drawn there.
#[derive(Resource, Default)]
struct Aim {
    pointer: Option<Vec2>,
    line: Option<game::Line>,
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
                point,
                press,
                keys,
                tick,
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
    let finger = touches.iter().next().map(|touch| touch.position());
    let pointer = finger
        .or(window.cursor_position())
        .and_then(|at| camera.viewport_to_world_2d(transform, at));
    // A still mouse doesn't take the line away from the arrow keys.
    if pointer != aim.pointer {
        aim.pointer = pointer;
        aim.line = pointer.and_then(|at| Grid::new(table.game.n).line_at(&table.game, at));
    }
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
    let button = aim.pointer.and_then(|at| page.button_at(at));
    if let Some(action) = button.or(aim.line.map(Action::Draw)) {
        table.act(action, time.elapsed().as_nanos() as u64);
        aim.line = None;
    }
}

fn keys(
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    page: Res<Page>,
    mut aim: ResMut<Aim>,
    mut table: ResMut<Table>,
) {
    let mut actions = vec![];
    for key in keys.get_just_pressed() {
        let arrow = match key {
            KeyCode::ArrowLeft => Vec2::NEG_X,
            KeyCode::ArrowRight => Vec2::X,
            KeyCode::ArrowUp => Vec2::Y,
            KeyCode::ArrowDown => Vec2::NEG_Y,
            _ => Vec2::ZERO,
        };
        if table.playing && arrow != Vec2::ZERO {
            aim.line = Grid::new(table.game.n).step(&table.game, aim.line, arrow);
        }
        let going = table.playing && table.outcome.is_none();
        actions.extend(match key {
            KeyCode::KeyM => Some(Action::Sound),
            KeyCode::Escape if table.playing => Some(Action::Menu),
            KeyCode::KeyU | KeyCode::KeyZ if table.playing => Some(Action::Undo),
            KeyCode::KeyH if going => Some(Action::Hint),
            KeyCode::KeyR if table.playing => Some(Action::Restart),
            KeyCode::Enter | KeyCode::Space if going => aim.line.map(Action::Draw),
            KeyCode::Enter | KeyCode::Space => page.main_action(),
            KeyCode::Digit1 if !table.playing => Some(Action::Mode(after(&MODES, table.mode))),
            KeyCode::Digit2 if !table.playing && table.mode == Mode::Puzzles => {
                Some(Action::Level(table.level + 1))
            }
            KeyCode::Digit2 if !table.playing => Some(Action::Rival(after(&RIVALS, table.rival))),
            KeyCode::Digit3 if !table.playing => Some(Action::Size(after(&SIZES, table.size))),
            _ => None,
        });
    }
    for action in actions {
        table.act(action, time.elapsed().as_nanos() as u64);
        // Keep the keyboard's place on the board after drawing.
        if let Action::Draw(line) = action {
            let grid = Grid::new(table.game.n);
            aim.line = grid.step(&table.game, Some(line), Vec2::X);
        }
    }
}

/// The choice that follows another, going back to the first after the last.
fn after<T: Copy + PartialEq>(all: &[T], now: T) -> T {
    let next = all.iter().skip_while(|&&one| one != now).nth(1);
    *next.unwrap_or(&all[0])
}

fn tick(time: Res<Time>, mut table: ResMut<Table>) {
    table.tick(time.delta_seconds());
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
