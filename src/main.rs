use std::{
    env,
    num::NonZeroU32,
    rc::Rc,
    time::{Duration, Instant},
};

use tao::{
    dpi::LogicalSize,
    event::{ElementState, Event, KeyEvent, StartCause, WindowEvent},
    event_loop::{ControlFlow, EventLoop},
    keyboard::Key,
    window::{Window, WindowBuilder},
};

const RESIZE_REDRAW_INTERVAL: Duration = Duration::from_millis(33);
const AUTO_MAXIMIZE_DELAY: Duration = Duration::from_millis(800);
const AUTO_RESTORE_DELAY: Duration = Duration::from_millis(2_000);
const AUTO_EXIT_DELAY: Duration = Duration::from_millis(800);

#[derive(Clone, Copy)]
enum AutoAction {
    Maximize,
    Restore,
    Exit,
}

#[allow(clippy::single_match)]
fn main() {
    env_logger::init();
    let event_loop = EventLoop::new();

    let window = Rc::new(
        WindowBuilder::new()
            .with_title("Double-click the titlebar")
            .with_inner_size(LogicalSize::new(640.0, 420.0))
            .build(&event_loop)
            .unwrap(),
    );
    let context = softbuffer::Context::new(window.clone()).unwrap();
    let mut surface = softbuffer::Surface::new(&context, window.clone()).unwrap();
    let mut needs_redraw = true;
    let mut limit_resize_redraw = true;
    let mut last_redraw_at = None;
    let mut deferred_redraw_at = None;
    let trace = env::var_os("TAO_TITLEBAR_DEMO_TRACE").is_some();
    let mut auto_action = env::var_os("TAO_TITLEBAR_DEMO_AUTO")
        .map(|_| (Instant::now() + AUTO_MAXIMIZE_DELAY, AutoAction::Maximize));
    let started_at = Instant::now();

    eprintln!("Double-click the native titlebar to trigger the platform titlebar action.");
    eprintln!(
        "Press X to toggle maximized, M to minimize, L to toggle live redraw, or Esc to quit."
    );
    eprintln!("Resize redraw is throttled to about 30 FPS by default to keep CPU cost low.");
    eprintln!("Set TAO_TITLEBAR_DEMO_TRACE=1 to log resize/redraw/present timings.");
    eprintln!("Set TAO_TITLEBAR_DEMO_AUTO=1 to run maximize/restore automatically.");

    #[cfg(target_os = "macos")]
    eprintln!(
        "On macOS, the double-click titlebar action follows the system setting for zoom/minimize."
    );

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;

        match event {
            Event::NewEvents(StartCause::Init | StartCause::ResumeTimeReached { .. }) => {
                let now = Instant::now();

                if let Some(deferred_at) = deferred_redraw_at {
                    if now >= deferred_at {
                        deferred_redraw_at = None;
                    }
                }

                if let Some((action_at, action)) = auto_action {
                    if now >= action_at {
                        match action {
                            AutoAction::Maximize => {
                                if trace {
                                    eprintln!(
                                        "[{:>7.2}ms] auto maximize",
                                        started_at.elapsed().as_secs_f64() * 1000.0
                                    );
                                }
                                window.set_maximized(true);
                                auto_action = Some((now + AUTO_RESTORE_DELAY, AutoAction::Restore));
                            }
                            AutoAction::Restore => {
                                if trace {
                                    eprintln!(
                                        "[{:>7.2}ms] auto restore",
                                        started_at.elapsed().as_secs_f64() * 1000.0
                                    );
                                }
                                window.set_maximized(false);
                                auto_action = Some((now + AUTO_EXIT_DELAY, AutoAction::Exit));
                            }
                            AutoAction::Exit => {
                                *control_flow = ControlFlow::Exit;
                            }
                        }
                    }
                }

                if needs_redraw && deferred_redraw_at.is_none() {
                    window.request_redraw();
                }
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                window_id,
                ..
            } if window_id == window.id() => *control_flow = ControlFlow::Exit,
            Event::WindowEvent {
                event:
                    WindowEvent::KeyboardInput {
                        event:
                            KeyEvent {
                                logical_key,
                                state: ElementState::Released,
                                ..
                            },
                        ..
                    },
                window_id,
                ..
            } if window_id == window.id() => match logical_key {
                Key::Escape => *control_flow = ControlFlow::Exit,
                Key::Character("m") | Key::Character("M") => window.set_minimized(true),
                Key::Character("x") | Key::Character("X") => {
                    window.set_maximized(!window.is_maximized())
                }
                Key::Character("l") | Key::Character("L") => {
                    limit_resize_redraw = !limit_resize_redraw;
                    eprintln!(
                        "Live redraw: {}",
                        if limit_resize_redraw { "off" } else { "on" }
                    );
                    if needs_redraw {
                        window.request_redraw();
                    }
                }
                _ => (),
            },
            Event::WindowEvent {
                event: WindowEvent::Resized(size),
                window_id,
                ..
            } if window_id == window.id() => {
                if trace {
                    eprintln!(
                        "[{:>7.2}ms] resized {}x{}",
                        started_at.elapsed().as_secs_f64() * 1000.0,
                        size.width,
                        size.height
                    );
                }
                needs_redraw = true;
                window.request_redraw();
            }
            Event::RedrawRequested(window_id) if window_id == window.id() => {
                if needs_redraw {
                    let mut should_draw = true;

                    if trace {
                        let size = window.inner_size();
                        eprintln!(
                            "[{:>7.2}ms] redraw requested {}x{}",
                            started_at.elapsed().as_secs_f64() * 1000.0,
                            size.width,
                            size.height
                        );
                    }

                    if limit_resize_redraw {
                        let now = Instant::now();
                        if let Some(next_redraw_at) = last_redraw_at
                            .map(|last_redraw_at| last_redraw_at + RESIZE_REDRAW_INTERVAL)
                        {
                            if now < next_redraw_at {
                                deferred_redraw_at = Some(next_redraw_at);
                                should_draw = false;
                            }
                        }
                    }

                    if should_draw {
                        needs_redraw = false;
                        deferred_redraw_at = None;
                        last_redraw_at = Some(Instant::now());
                        draw_frame(&mut surface, &window, trace, started_at);
                    }
                }
            }
            _ => (),
        }

        let next_wake_at = match (deferred_redraw_at, auto_action.map(|(wake_at, _)| wake_at)) {
            (Some(a), Some(b)) => Some(if a < b { a } else { b }),
            (Some(a), None) | (None, Some(a)) => Some(a),
            (None, None) => None,
        };

        if let Some(next_wake_at) = next_wake_at {
            if !matches!(*control_flow, ControlFlow::ExitWithCode(_)) {
                *control_flow = ControlFlow::WaitUntil(next_wake_at);
            }
        }
    });
}

fn draw_frame(
    surface: &mut softbuffer::Surface<Rc<Window>, Rc<Window>>,
    window: &Window,
    trace: bool,
    started_at: Instant,
) {
    let size = window.inner_size();
    let width = match NonZeroU32::new(size.width) {
        Some(width) => width,
        None => return,
    };
    let height = match NonZeroU32::new(size.height) {
        Some(height) => height,
        None => return,
    };

    let frame_started_at = Instant::now();
    surface.resize(width, height).unwrap();

    let mut buffer = surface.buffer_mut().unwrap();
    draw_color_blocks(&mut buffer, width.get() as usize, height.get() as usize);
    buffer.present().unwrap();

    if trace {
        eprintln!(
            "[{:>7.2}ms] present {}x{} in {:.2}ms",
            started_at.elapsed().as_secs_f64() * 1000.0,
            width,
            height,
            frame_started_at.elapsed().as_secs_f64() * 1000.0
        );
    }
}

fn draw_color_blocks(buffer: &mut [u32], width: usize, height: usize) {
    const PALETTE: [u32; 10] = [
        0x00d72638, 0x001f78b4, 0x0033a02c, 0x00ff7f00, 0x006a3d9a, 0x00b15928, 0x0000a6a6,
        0x00fdbf6f, 0x00a6cee3, 0x00fb9a99,
    ];
    const GRID: u32 = 0x00f8f8f8;

    let block = (width.min(height) / 7).clamp(48, 140);

    for (y, row) in buffer.chunks_exact_mut(width).enumerate().take(height) {
        let block_y = y / block;
        if y % block < 3 {
            row.fill(GRID);
            continue;
        }

        let mut x = 0;
        while x < width {
            let block_x = x / block;
            let next_block = ((block_x + 1) * block).min(width);
            let grid_end = (x + 3).min(next_block);
            let color = PALETTE[(block_x * 3 + block_y * 5) % PALETTE.len()];

            row[x..grid_end].fill(GRID);
            row[grid_end..next_block].fill(color);
            x = next_block;
        }
    }
}
